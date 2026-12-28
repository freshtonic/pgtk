//! The input functions of some built-in types.
//!
//! Each function here follows one input function of PostgreSQL, over the text
//! alone. The reference is the source of PostgreSQL 17, and a comment names
//! each version that differs.

use std::cell::Cell;

use pgtk_catalog::{Builtin, Catalog, PseudoType, TypeKind};
use pgtk_sql::TargetVersion;

use super::datetime::{self, DateTimeType};
use super::{DateOrder, Literal, LiteralError, LiteralValidator, LiteralVerdict, container, json};
use crate::types::{TypeRef, Types, Typmod};

/// A Literal Validator for these built-in types, and for every enum:
/// `smallint`, `integer`, `bigint`, `oid`, `numeric`, `real`,
/// `double precision`, `boolean`, `uuid`, `json`, `jsonb`, `date`, `time`,
/// `timestamp` (each with and without a time zone) and `interval`. It also
/// checks arrays, composite types, ranges and multiranges, with the values in
/// them. The character types accept every text.
///
/// It follows the Target Version: PostgreSQL 16 and later accept `'0x10'` and
/// `'1_000'` as an `integer`, and earlier versions reject them. It answers
/// [`NotChecked`](LiteralVerdict::NotChecked) for every other type, and for a
/// text that it isn't sure about, such as a hexadecimal `real`.
///
/// Set [`Settings::date_order`](crate::Settings::date_order) to check dates such
/// as `'31/12/2025'`. The names of time zones come from the files of the server,
/// so a name with punctuation that is not in the time zone database of
/// PostgreSQL 14, such as `'Mars/Olympus'`, is not checked.
/// A server whose administrator added words of their own to
/// `timezone_abbreviations` needs a validator of its own for these words.
///
/// ```
/// use pgtk_analyze::{AnalyzeError, Analyzer, BuiltinLiterals, GRAMMAR_VERSION, Session, Settings};
///
/// let catalog = pgtk_catalog::fixture::pg17();
/// let settings = Settings::new(&catalog, GRAMMAR_VERSION, ["public"])?;
/// let analyzer = Analyzer::new(&catalog, settings).with_literal_validator(&BuiltinLiterals);
///
/// let answer = analyzer.analyze_sql("SELECT 'abc'::int", &[], &Session::new());
/// let Err(AnalyzeError::Diagnostic(diagnostic)) = answer else {
///     panic!("PostgreSQL rejects it");
/// };
/// assert_eq!(diagnostic.message, "invalid input syntax for type integer: \"abc\"");
/// # Ok::<(), pgtk_analyze::TargetVersionError>(())
/// ```
///
/// To check more types, write a validator that calls this one for the rest.
#[derive(Clone, Copy, Debug, Default)]
pub struct BuiltinLiterals;

impl LiteralValidator for BuiltinLiterals {
    fn check(&self, literal: &Literal<'_>) -> LiteralVerdict {
        let check = |date_order| {
            let context = Context {
                catalog: literal.catalog,
                version: literal.target_version,
                date_order,
                read_date_order: Cell::new(false),
            };
            let verdict = match context.check(literal.ty, literal.typmod, Some(literal.text)) {
                Ok(()) => LiteralVerdict::Accepted,
                Err(Refusal::NotSure) => LiteralVerdict::NotChecked,
                Err(Refusal::Error(error)) => LiteralVerdict::Rejected(error),
            };
            (verdict, context.read_date_order.get())
        };
        if let Some(date_order) = literal.date_order {
            return check(date_order).0;
        }
        // The answer has to be the same for each order that it can be.
        let (verdict, read_date_order) = check(DateOrder::Mdy);
        let others = [DateOrder::Dmy, DateOrder::Ymd];
        if !read_date_order || others.into_iter().all(|order| check(order).0 == verdict) {
            verdict
        } else {
            LiteralVerdict::NotChecked
        }
    }
}

/// What the input functions read, apart from the text and its type.
pub(super) struct Context<'c> {
    pub catalog: &'c Catalog,
    pub version: TargetVersion,
    date_order: DateOrder,
    read_date_order: Cell<bool>,
}

impl Context<'_> {
    pub(super) fn date_order(&self) -> DateOrder {
        self.read_date_order.set(true);
        self.date_order
    }

    /// The input function of a type, over a text or a null.
    pub(super) fn check(&self, ty: TypeRef, typmod: Typmod, text: Option<&str>) -> Checked {
        let catalog = self.catalog;
        if let TypeKind::Domain(domain) = &catalog[ty].kind {
            self.check(domain.base, domain.typmod.0, text)?;
            return if domain.not_null || domain.check_constraints > 0 {
                Err(Refusal::NotSure)
            } else {
                Ok(())
            };
        }
        // The other input functions don't get a null.
        let Some(text) = text else {
            return Ok(());
        };
        match &catalog[ty].kind {
            TypeKind::Enum { labels } => {
                if labels.iter().any(|label| label.as_str() == text) {
                    return Ok(());
                }
                Err(LiteralError::new(
                    INVALID_TEXT,
                    format!(
                        "invalid input value for enum {}: \"{text}\"",
                        Types::new(catalog).format(ty)
                    ),
                )
                .into())
            }
            TypeKind::Array { element } if !self.is_vector(ty) => {
                let element = container::Element {
                    ty: *element,
                    typmod,
                    delimiter: self.delimiter(*element)?,
                };
                container::array(self, element, text)
            }
            TypeKind::Composite(composite) => container::record(self, composite, text),
            TypeKind::Range(range) => container::range(self, ty, range.subtype, text),
            TypeKind::Multirange { range } => match &catalog[*range].kind {
                TypeKind::Range(detail) => {
                    container::multirange(self, *range, detail.subtype, text)
                }
                _ => Err(Refusal::NotSure),
            },
            TypeKind::Pseudo(PseudoType::Cstring | PseudoType::Unknown) => Ok(()),
            TypeKind::Pseudo(PseudoType::Record) => Err(LiteralError::new(
                "0A000",
                "input of anonymous composite types is not implemented",
            )
            .into()),
            TypeKind::Base => self.base(ty, typmod, text),
            _ => Err(Refusal::NotSure),
        }
    }

    /// `int2vector` and `oidvector` are arrays with an input function of their
    /// own.
    fn is_vector(&self, ty: TypeRef) -> bool {
        [Builtin::Int2vector, Builtin::Oidvector]
            .into_iter()
            .any(|vector| ty == self.catalog.builtin(vector))
    }

    /// `typdelim`: the character between the elements of an array.
    fn delimiter(&self, element: TypeRef) -> Checked<u8> {
        /// `FirstNormalObjectId`.
        const FIRST_USER_OID: u32 = 16384;

        let element = Types::new(self.catalog).base_type(element);
        let ty = &self.catalog[element];
        if element == self.catalog.builtin(Builtin::Box) {
            Ok(b';')
        } else if matches!(ty.kind, TypeKind::Base) && ty.oid.0 >= FIRST_USER_OID {
            // The Catalog does not have it.
            Err(Refusal::NotSure)
        } else {
            Ok(b',')
        }
    }

    fn base(&self, ty: TypeRef, typmod: Typmod, text: &str) -> Checked {
        let version = self.version;
        let is = |builtin| ty == self.catalog.builtin(builtin);
        if let Some((_, ty)) = DATE_TIME_TYPES.iter().find(|(ty, _)| is(*ty)) {
            // Its typmod only rounds the value.
            return datetime::date_time(text, *ty, self.date_order(), version).map(drop);
        }
        if is(Builtin::Interval) {
            return datetime::interval(text, typmod, version);
        }
        if is(Builtin::Varchar) {
            return characters(text, "character varying", typmod);
        }
        if is(Builtin::Bpchar) {
            return characters(text, "character", typmod);
        }
        if is(Builtin::Int4) {
            integer(text, "integer", 31, version)?;
        } else if is(Builtin::Int8) {
            integer(text, "bigint", 63, version)?;
        } else if is(Builtin::Int2) {
            integer(text, "smallint", 15, version)?;
        } else if is(Builtin::Oid) {
            oid(text, version)?;
        } else if is(Builtin::Numeric) {
            numeric(text, version)?;
        } else if is(Builtin::Float8) {
            float(text, FloatKind::Double, version)?;
        } else if is(Builtin::Float4) {
            float(text, FloatKind::Real, version)?;
        } else if is(Builtin::Bool) {
            boolean(text)?;
        } else if is(Builtin::Uuid) {
            uuid(text)?;
        } else if is(Builtin::Json) {
            json::check(text, false, self.catalog, version)?;
        } else if is(Builtin::Jsonb) {
            json::check(text, true, self.catalog, version)?;
        } else if !TEXT_TYPES.into_iter().any(is) {
            return Err(Refusal::NotSure);
        }
        // The precision of a `numeric` can refuse the value.
        if typmod == -1 {
            Ok(())
        } else {
            Err(Refusal::NotSure)
        }
    }
}

/// These accept every text. `name` and `"char"` keep the start of it.
const TEXT_TYPES: [Builtin; 3] = [Builtin::Text, Builtin::Name, Builtin::Char];

/// `varcharin` and `bpcharin`: only spaces can be cut off.
fn characters(text: &str, ty: &str, typmod: Typmod) -> Checked {
    /// `VARHDRSZ`.
    const HEADER: Typmod = 4;

    let Ok(limit) = usize::try_from(typmod - HEADER) else {
        return Ok(());
    };
    if text.chars().skip(limit).all(|c| c == ' ') {
        return Ok(());
    }
    Err(LiteralError::new("22001", format!("value too long for type {ty}({limit})")).into())
}

const DATE_TIME_TYPES: [(Builtin, DateTimeType); 5] = [
    (Builtin::Date, DateTimeType::Date),
    (Builtin::Time, DateTimeType::Time),
    (Builtin::Timetz, DateTimeType::TimeTz),
    (Builtin::Timestamp, DateTimeType::Timestamp),
    (Builtin::Timestamptz, DateTimeType::TimestampTz),
];

/// `invalid_text_representation`.
pub(super) const INVALID_TEXT: &str = "22P02";
/// `numeric_value_out_of_range`.
pub(super) const OUT_OF_RANGE: &str = "22003";

/// Why a text is not accepted.
pub(super) enum Refusal {
    /// The error of the input function.
    Error(LiteralError),
    /// This module does not know what the input function says.
    NotSure,
}

impl From<LiteralError> for Refusal {
    fn from(error: LiteralError) -> Self {
        Self::Error(error)
    }
}

pub(super) type Checked<T = ()> = Result<T, Refusal>;

fn invalid(ty: &str, text: &str) -> Refusal {
    LiteralError::new(
        INVALID_TEXT,
        format!("invalid input syntax for type {ty}: \"{text}\""),
    )
    .into()
}

fn out_of_range(ty: &str, text: &str) -> Refusal {
    LiteralError::new(
        OUT_OF_RANGE,
        format!("value \"{text}\" is out of range for type {ty}"),
    )
    .into()
}

/// C's `isspace` for ASCII. It is true for no byte of a longer character.
pub(super) fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

pub(super) fn skip_space(mut bytes: &[u8]) -> &[u8] {
    while let [first, rest @ ..] = bytes
        && is_space(*first)
    {
        bytes = rest;
    }
    bytes
}

/// The text after an optional sign, and whether the sign is a minus.
fn sign(bytes: &[u8]) -> (bool, &[u8]) {
    match bytes {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, bytes),
    }
}

/// The value of a digit, when it is one of `radix`.
fn digit(byte: Option<&u8>, radix: u32) -> Option<u32> {
    char::from(*byte?).to_digit(radix)
}

/// The radix that a prefix such as `0x` gives, with the text after it.
fn radix(bytes: &[u8]) -> Option<(u32, &[u8])> {
    let [b'0', letter, rest @ ..] = bytes else {
        return None;
    };
    let radix = match letter {
        b'x' | b'X' => 16,
        b'o' | b'O' => 8,
        b'b' | b'B' => 2,
        _ => return None,
    };
    Some((radix, rest))
}

/// `pg_strtoint16`, `pg_strtoint32` and `pg_strtoint64`: a signed integer
/// with `bits` bits without the sign. From 16 it can have a radix prefix and
/// `_` between its digits.
pub(super) fn integer(text: &str, ty: &str, bits: u32, version: TargetVersion) -> Checked<i128> {
    // The limit is the largest negative value. The positive one is one less.
    let limit = 1_u128 << bits;
    let modern = version >= TargetVersion::Pg16;
    let (negative, digits) = sign(skip_space(text.as_bytes()));
    let (radix, mut rest) = match radix(digits) {
        Some(prefixed) if modern => prefixed,
        _ => (10, digits),
    };
    let start = rest.len();
    let mut value = 0_u128;
    loop {
        if let Some(next) = digit(rest.first(), radix) {
            // From 16 the check is on the value before the digit, so a value
            // just above the limit passes here and fails at the end.
            if modern && value > limit / u128::from(radix) {
                return Err(out_of_range(ty, text));
            }
            value = value * u128::from(radix) + u128::from(next);
            if !modern && value > limit {
                return Err(out_of_range(ty, text));
            }
            rest = &rest[1..];
        } else if modern && rest.first() == Some(&b'_') {
            let first = radix == 10 && rest.len() == start;
            if first || digit(rest.get(1), radix).is_none() {
                return Err(invalid(ty, text));
            }
            rest = &rest[1..];
        } else {
            break;
        }
    }
    if rest.len() == start || !skip_space(rest).is_empty() {
        return Err(invalid(ty, text));
    }
    if value > limit || (value == limit && !negative) {
        return Err(out_of_range(ty, text));
    }
    let value = value.cast_signed();
    Ok(if negative { -value } else { value })
}

/// `oidin`: C's `strtoul`, and a range check that also admits a value that
/// is negative as a 32-bit integer. From 16 `strtoul` chooses the radix from
/// the text, so a leading `0` means octal.
fn oid(text: &str, version: TargetVersion) -> Checked {
    let (negative, digits) = sign(skip_space(text.as_bytes()));
    let (radix, mut rest) = match digits {
        _ if version < TargetVersion::Pg16 => (10, digits),
        // Whether C reads this one depends on the C library.
        [b'0', b'b' | b'B', b'0' | b'1', ..] => return Err(Refusal::NotSure),
        [b'0', b'x' | b'X', rest @ ..] if digit(rest.first(), 16).is_some() => (16, rest),
        [b'0', ..] => (8, digits),
        _ => (10, digits),
    };
    let start = rest.len();
    let mut value = Some(0_u64);
    while let Some(next) = digit(rest.first(), radix) {
        value = value
            .and_then(|value| value.checked_mul(u64::from(radix)))
            .and_then(|value| value.checked_add(u64::from(next)));
        rest = &rest[1..];
    }
    if rest.len() == start {
        return Err(invalid("oid", text));
    }
    let Some(value) = value else {
        return Err(out_of_range("oid", text));
    };
    if !skip_space(rest).is_empty() {
        return Err(invalid("oid", text));
    }
    let value = if negative {
        value.wrapping_neg()
    } else {
        value
    };
    // Unsigned or signed extension of the low 32 bits.
    if u32::try_from(value).is_err() && i32::try_from(value.cast_signed()).is_err() {
        return Err(out_of_range("oid", text));
    }
    Ok(())
}

/// The text after `word`, compared without case.
fn strip_word<'t>(bytes: &'t [u8], word: &str) -> Option<&'t [u8]> {
    let head = bytes.get(..word.len())?;
    head.eq_ignore_ascii_case(word.as_bytes())
        .then(|| &bytes[word.len()..])
}

/// `numeric_in` without a typmod.
pub(super) fn numeric(text: &str, version: TargetVersion) -> Checked {
    let bytes = skip_space(text.as_bytes());
    let (_, digits) = sign(bytes);
    let special = strip_word(bytes, "NaN")
        .or_else(|| strip_word(digits, "Infinity"))
        .or_else(|| strip_word(digits, "inf"));
    if let Some(rest) = special {
        return if skip_space(rest).is_empty() {
            Ok(())
        } else {
            Err(invalid("numeric", text))
        };
    }
    if version >= TargetVersion::Pg16
        && let Some((radix, mut rest)) = radix(digits)
    {
        // The value has to have more digits than this to be out of range.
        if rest.len() > 100_000 {
            return Err(Refusal::NotSure);
        }
        let start = rest.len();
        while !rest.is_empty() {
            if rest[0] == b'_' && digit(rest.get(1), radix).is_none() {
                return Err(invalid("numeric", text));
            }
            if rest[0] != b'_' && digit(rest.first(), radix).is_none() {
                break;
            }
            rest = &rest[1..];
        }
        if rest.len() == start || !skip_space(rest).is_empty() {
            return Err(invalid("numeric", text));
        }
        return Ok(());
    }
    decimal(text, digits, version)
}

/// `set_var_from_str`, and the range check of `make_result`.
fn decimal(text: &str, digits: &[u8], version: TargetVersion) -> Checked {
    /// The digits of one stored digit.
    const DEC_DIGITS: i64 = 4;
    const DSCALE_MAX: i64 = 0x3FFF;
    /// `INT_MAX / 2`.
    const EXPONENT_MAX: i64 = 0x3FFF_FFFF;

    let modern = version >= TargetVersion::Pg16;
    let error = || invalid("numeric", text);
    let overflow = || {
        Refusal::from(LiteralError::new(
            OUT_OF_RANGE,
            "value overflows numeric format",
        ))
    };
    let is_digit = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_digit);

    let mut rest = digits;
    let mut has_point = false;
    if rest.first() == Some(&b'.') {
        has_point = true;
        rest = &rest[1..];
    }
    if !is_digit(rest.first()) {
        return Err(error());
    }
    // The power of ten of the first digit that is not zero.
    let mut first = None;
    let mut before_point = 0_i64;
    let mut scale = 0_i64;
    while let Some(byte) = rest.first() {
        match byte {
            b'0'..=b'9' => {
                if has_point {
                    scale += 1;
                } else {
                    before_point += 1;
                }
                if *byte != b'0' && first.is_none() {
                    first = Some((before_point, scale));
                }
            }
            b'.' if has_point => return Err(error()),
            b'.' => {
                has_point = true;
                if modern && rest.get(1) == Some(&b'_') {
                    return Err(error());
                }
            }
            b'_' if modern => {
                if !is_digit(rest.get(1)) {
                    return Err(error());
                }
            }
            _ => break,
        }
        rest = &rest[1..];
    }
    let mut exponent = 0_i64;
    if let Some(b'e' | b'E') = rest.first() {
        rest = &rest[1..];
        if !modern {
            // Before 16 it is C's `strtol`, which skips white space first.
            rest = skip_space(rest);
        }
        let (negative, after) = sign(rest);
        rest = after;
        if !is_digit(rest.first()) {
            return Err(error());
        }
        while let Some(byte) = rest.first() {
            match byte {
                b'0'..=b'9' => {
                    exponent = (exponent * 10 + i64::from(byte - b'0')).min(EXPONENT_MAX + 1);
                    if modern && exponent > EXPONENT_MAX {
                        return Err(overflow());
                    }
                }
                b'_' if modern => {
                    if !is_digit(rest.get(1)) {
                        return Err(error());
                    }
                }
                _ => break,
            }
            rest = &rest[1..];
        }
        if exponent >= EXPONENT_MAX && !modern {
            return Err(overflow());
        }
        if negative {
            exponent = -exponent;
        }
    }
    if !skip_space(rest).is_empty() {
        return Err(error());
    }
    let weight = first.map_or(0, |(before, after)| {
        let power = if after == 0 {
            before_point - before
        } else {
            -after
        };
        (power + exponent).div_euclid(DEC_DIGITS)
    });
    if i16::try_from(weight).is_err() || (scale - exponent).max(0) > DSCALE_MAX {
        return Err(overflow());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FloatKind {
    Real,
    Double,
}

/// `float4in` and `float8in`: C's `strtof` and `strtod`.
fn float(text: &str, kind: FloatKind, version: TargetVersion) -> Checked {
    let ty = match kind {
        FloatKind::Real => "real",
        FloatKind::Double => "double precision",
    };
    let bytes = skip_space(text.as_bytes());
    let (_, digits) = sign(bytes);
    let special = strip_word(digits, "infinity")
        .or_else(|| strip_word(digits, "inf"))
        .or_else(|| strip_word(digits, "nan"));
    if let Some(rest) = special {
        // C also reads `nan(chars)`.
        if rest.first() == Some(&b'(') {
            return Err(Refusal::NotSure);
        }
        return if skip_space(rest).is_empty() {
            Ok(())
        } else {
            Err(invalid(ty, text))
        };
    }
    if let [
        b'0',
        b'x' | b'X',
        b'.' | b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F',
        ..,
    ] = digits
    {
        return Err(Refusal::NotSure);
    }

    let count = |from: usize| {
        digits[from..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    let whole = count(0);
    let mut end = whole;
    let mut fraction = 0;
    if digits.get(end) == Some(&b'.') {
        fraction = count(end + 1);
        end += 1 + fraction;
    }
    if whole + fraction == 0 {
        return Err(invalid(ty, text));
    }
    let mantissa = &digits[..end];
    if let Some(b'e' | b'E') = digits.get(end) {
        let signed = usize::from(matches!(digits.get(end + 1), Some(b'+' | b'-')));
        let exponent = count(end + 1 + signed);
        if exponent > 0 {
            end += 1 + signed + exponent;
        }
    }
    let number = std::str::from_utf8(&digits[..end]).expect("the number is ASCII");
    let (is_infinite, is_zero) = match kind {
        FloatKind::Real => {
            let value = number.parse::<f32>().map_err(|_| Refusal::NotSure)?;
            (value.is_infinite(), value == 0.0)
        }
        FloatKind::Double => {
            let value = number.parse::<f64>().map_err(|_| Refusal::NotSure)?;
            (value.is_infinite(), value == 0.0)
        }
    };
    let has_value = mantissa.iter().any(|byte| matches!(byte, b'1'..=b'9'));
    if is_infinite || (is_zero && has_value) {
        // Before 16, `real` gives the whole text.
        let shown = if kind == FloatKind::Real && version < TargetVersion::Pg16 {
            text
        } else {
            let start = text.len() - bytes.len();
            &text[start..start + (bytes.len() - digits.len()) + end]
        };
        return Err(LiteralError::new(
            OUT_OF_RANGE,
            format!("\"{shown}\" is out of range for type {ty}"),
        )
        .into());
    }
    if !skip_space(&digits[end..]).is_empty() {
        return Err(invalid(ty, text));
    }
    Ok(())
}

/// `boolin`: a prefix of a word that no other word starts with.
fn boolean(text: &str) -> Checked {
    let trimmed = text.trim_matches(|c: char| u8::try_from(c).is_ok_and(is_space));
    let word = trimmed.to_ascii_lowercase();
    let known = match word.as_str() {
        "" | "o" => false,
        "1" | "0" => true,
        word => ["true", "false", "yes", "no", "on", "off"]
            .iter()
            .any(|full| full.starts_with(word)),
    };
    if known {
        Ok(())
    } else {
        Err(invalid("boolean", text))
    }
}

/// `string_to_uuid`: 16 bytes in hexadecimal, with an optional hyphen after
/// each second one, all in optional braces.
fn uuid(text: &str) -> Checked {
    let error = || invalid("uuid", text);
    let bytes = text.as_bytes();
    let (braces, mut rest) = match bytes {
        [b'{', rest @ ..] => (true, rest),
        _ => (false, bytes),
    };
    for index in 0..16 {
        if digit(rest.first(), 16).is_none() || digit(rest.get(1), 16).is_none() {
            return Err(error());
        }
        rest = &rest[2..];
        if index % 2 == 1 && index < 15 && rest.first() == Some(&b'-') {
            rest = &rest[1..];
        }
    }
    let end: &[u8] = if braces { b"}" } else { b"" };
    if rest == end { Ok(()) } else { Err(error()) }
}
