//! Whether two type names are the same type to PostgreSQL's raw parser.
//!
//! gram.y makes a `TypeName` node of each type, and a `gram.y` action compares
//! two of them with `equal()`, which ignores the source position. So two
//! spellings of one `TypeName` are the same type: `int` and `INTEGER`, or
//! `text` and `"text"`. The parser reads no catalog, so `int` (the
//! `pg_catalog.int4` of `SystemTypeName`) and `int4` are two types.

use recursa::Pretty as _;

use crate::ast::ddl::function::{
    FuncArgType, FunctionBuiltinTypeHead, FunctionGenericTypeTail, FunctionIdentifierTypeRest,
    FunctionIdentifierTypeSuffix, FunctionType,
};
use crate::ast::shared::expr::{
    ArraySuffix, CharacterTypeName, DateTimeCastTypeName, Expr, IconstPrecision, IntervalCastType,
    IntervalCastTypeModifier, IntervalQualifier, NumericType, SecondWithPrecision,
    TimeZoneQualifier, TypeArray, TypePrecision, UescapeSuffix,
};
use crate::ident::{DEFAULT_UESCAPE, FoldError, Folded, fold_name, sconst_bytes, string_value};
use crate::tokens::literal::{self, integer_value};

/// Reports whether gram.y makes equal `TypeName` nodes of two types.
///
/// One difference is possible: a type modifier that is neither a constant nor
/// a name, such as `t(a + 1)`, is the same only when its tokens are the same.
/// PostgreSQL refuses each such modifier when it analyzes the statement.
pub(crate) fn same_type(left: &FuncArgType<'_>, right: &FuncArgType<'_>) -> bool {
    TypeName::of(left) == TypeName::of(right)
}

/// The fields of PostgreSQL's `TypeName` (`parsenodes.h`) that gram.y sets.
#[derive(Default, PartialEq)]
struct TypeName {
    names: Vec<String>,
    setof: bool,
    pct_type: bool,
    typmods: Vec<Modifier>,
    /// A bound with no size is `-1`.
    array_bounds: Vec<Option<i64>>,
}

/// The tokens of one type modifier, without the spelling of each.
type Modifier = Vec<Word>;

#[derive(PartialEq)]
enum Word {
    Integer(Option<i64>),
    /// A number that is no `int32`. PostgreSQL keeps its text.
    Float {
        negative: bool,
        text: String,
    },
    String(Vec<u8>),
    Name(String),
    /// A keyword, an operator or punctuation, in upper case.
    Fixed(String),
    /// The text of another token.
    Other(String),
}

impl TypeName {
    /// gram.y `SystemTypeName`.
    fn system(name: &str) -> Self {
        Self {
            names: vec!["pg_catalog".to_owned(), name.to_owned()],
            ..Self::default()
        }
    }

    fn with_typmods(self, typmods: Vec<Modifier>) -> Self {
        Self { typmods, ..self }
    }

    fn with_array(self, array: Option<&TypeArray<'_>>) -> Self {
        Self {
            array_bounds: array.map_or_else(Vec::new, array_bounds),
            ..self
        }
    }

    /// gram.y `func_type`.
    fn of(arg: &FuncArgType<'_>) -> Self {
        let name = match &arg.value {
            FunctionType::Builtin(builtin) => {
                Self::builtin(&builtin.head).with_array(builtin.array.as_ref())
            }
            #[cfg(feature = "since-pg17")]
            FunctionType::Json(json) => Self::system("json").with_array(json.array.as_ref()),
            FunctionType::Identifier(identifier) => {
                let first = name_text(identifier.first.folded(), identifier.first.text());
                match &identifier.rest {
                    FunctionIdentifierTypeRest::Plain(tail) => Self::generic(vec![first], tail),
                    FunctionIdentifierTypeRest::Qualified(qualified) => {
                        let names = std::iter::once(first)
                            .chain(
                                (qualified.parts.iter())
                                    .map(|part| name_text(part.name.folded(), part.name.text())),
                            )
                            .collect();
                        match &qualified.suffix {
                            FunctionIdentifierTypeSuffix::Pct(_) => Self {
                                names,
                                pct_type: true,
                                ..Self::default()
                            },
                            FunctionIdentifierTypeSuffix::Cast(tail) => Self::generic(names, tail),
                        }
                    }
                }
            }
        };
        Self {
            setof: arg.setof,
            ..name
        }
    }

    /// gram.y `GenericType`.
    fn generic(names: Vec<String>, tail: &FunctionGenericTypeTail<'_>) -> Self {
        Self {
            names,
            ..Self::default()
        }
        .with_typmods(modifiers(tail.precision.as_ref()))
        .with_array(tail.array.as_ref())
    }

    /// gram.y `SimpleTypename`, but for `GenericType` and `JsonType`.
    fn builtin(head: &FunctionBuiltinTypeHead<'_>) -> Self {
        match head {
            FunctionBuiltinTypeHead::Numeric(numeric) => Self::numeric(numeric),
            FunctionBuiltinTypeHead::Bit(bit) => {
                let name = Self::system(if bit.varying { "varbit" } else { "bit" });
                match &bit.modifiers {
                    // `bit` is `bit(1)`, and `bit varying` has no limit.
                    None if !bit.varying => name.with_typmods(vec![integer(1)]),
                    modifiers_of_bit => name.with_typmods(modifiers(modifiers_of_bit.as_ref())),
                }
            }
            FunctionBuiltinTypeHead::Character(character) => {
                let varying = match character.name {
                    CharacterTypeName::NationalCharacterVarying
                    | CharacterTypeName::NationalCharVarying
                    | CharacterTypeName::CharacterVarying
                    | CharacterTypeName::CharVarying
                    | CharacterTypeName::NcharVarying
                    | CharacterTypeName::Varchar => true,
                    CharacterTypeName::NationalCharacter
                    | CharacterTypeName::NationalChar
                    | CharacterTypeName::Character
                    | CharacterTypeName::Char
                    | CharacterTypeName::Nchar => false,
                };
                let name = Self::system(if varying { "varchar" } else { "bpchar" });
                match &character.length {
                    // `char` is `char(1)`, and `varchar` has no limit.
                    None if !varying => name.with_typmods(vec![integer(1)]),
                    length => name.with_typmods(precision(length.as_ref())),
                }
            }
            FunctionBuiltinTypeHead::DateTime(datetime) => {
                let with_zone = match &datetime.tz {
                    Some(TimeZoneQualifier::With) => true,
                    Some(TimeZoneQualifier::Without) | None => false,
                };
                Self::system(match (&datetime.base, with_zone) {
                    (DateTimeCastTypeName::Timestamp, false) => "timestamp",
                    (DateTimeCastTypeName::Timestamp, true) => "timestamptz",
                    (DateTimeCastTypeName::Time, false) => "time",
                    (DateTimeCastTypeName::Time, true) => "timetz",
                })
                .with_typmods(precision(datetime.precision.as_ref()))
            }
            FunctionBuiltinTypeHead::Interval(interval) => {
                Self::system("interval").with_typmods(interval_typmods(interval))
            }
        }
    }

    /// gram.y `Numeric`.
    fn numeric(numeric: &NumericType<'_>) -> Self {
        Self::system(match numeric {
            NumericType::Int | NumericType::Integer => "int4",
            NumericType::Smallint => "int2",
            NumericType::Bigint => "int8",
            NumericType::Real => "float4",
            // `opt_float`: 24 bits or fewer are a `float4`.
            NumericType::Float(float) => match &float.precision {
                Some(bits) if integer_value(bits.value.text()).is_some_and(|bits| bits <= 24) => {
                    "float4"
                }
                _ => "float8",
            },
            NumericType::DoublePrecision => "float8",
            NumericType::Boolean => "bool",
            NumericType::Decimal(decimal) => {
                return Self::system("numeric").with_typmods(modifiers(decimal.modifiers.as_ref()));
            }
        })
    }
}

/// The folded name of an identifier. The parse refuses a name that does not
/// fold.
fn name_text(folded: Result<Folded<'_>, FoldError>, text: &str) -> String {
    folded.map_or_else(|_| text.to_owned(), |folded| folded.name.into_owned())
}

/// gram.y `opt_array_bounds` and the `ARRAY` forms of `Typename`.
fn array_bounds(array: &TypeArray<'_>) -> Vec<Option<i64>> {
    const NO_SIZE: Option<i64> = Some(-1);
    match array {
        TypeArray::Bounds(bounds) => bounds
            .iter()
            .map(|bound| match bound {
                ArraySuffix::Sized(bound) => integer_value(bound.bounds.text()),
                ArraySuffix::Empty(_) => NO_SIZE,
            })
            .collect(),
        TypeArray::Keyword(keyword) => vec![match &keyword.bound {
            Some(bound) => integer_value(bound.bounds.text()),
            None => NO_SIZE,
        }],
    }
}

fn integer(value: i64) -> Modifier {
    vec![Word::Integer(Some(value))]
}

fn iconst(value: &literal::IntegerLit<'_>) -> Modifier {
    vec![Word::Integer(integer_value(value.text()))]
}

fn precision(precision: Option<&IconstPrecision<'_>>) -> Vec<Modifier> {
    precision
        .iter()
        .map(|precision| iconst(&precision.value))
        .collect()
}

/// gram.y `ConstInterval opt_interval` and `ConstInterval '(' Iconst ')'`: a
/// mask of the fields, and the precision of the seconds.
fn interval_typmods(interval: &IntervalCastType<'_>) -> Vec<Modifier> {
    // `INTERVAL_MASK` (`timestamp.h`) of the field numbers of `datetime.h`.
    const MONTH: i64 = 1 << 1;
    const YEAR: i64 = 1 << 2;
    const DAY: i64 = 1 << 3;
    const HOUR: i64 = 1 << 10;
    const MINUTE: i64 = 1 << 11;
    const SECOND: i64 = 1 << 12;
    const FULL_RANGE: i64 = 0x7FFF;

    let seconds = |mask: i64, second: &SecondWithPrecision<'_>| {
        let mut typmods = vec![integer(mask | SECOND)];
        typmods.extend(precision(second.precision.as_ref()));
        typmods
    };
    let qualifier = match &interval.modifier {
        None => return Vec::new(),
        Some(IntervalCastTypeModifier::Precision(precision)) => {
            return vec![integer(FULL_RANGE), iconst(&precision.value)];
        }
        Some(IntervalCastTypeModifier::Qualifier(qualifier)) => qualifier,
    };
    vec![integer(match qualifier {
        IntervalQualifier::Year => YEAR,
        IntervalQualifier::Month => MONTH,
        IntervalQualifier::Day => DAY,
        IntervalQualifier::Hour => HOUR,
        IntervalQualifier::Minute => MINUTE,
        IntervalQualifier::YearToMonth => YEAR | MONTH,
        IntervalQualifier::DayToHour => DAY | HOUR,
        IntervalQualifier::DayToMinute => DAY | HOUR | MINUTE,
        IntervalQualifier::HourToMinute => HOUR | MINUTE,
        IntervalQualifier::Second(second) => return seconds(0, second),
        IntervalQualifier::DayToSecond(second) => return seconds(DAY | HOUR | MINUTE, second),
        IntervalQualifier::HourToSecond(second) => return seconds(HOUR | MINUTE, second),
        IntervalQualifier::MinuteToSecond(second) => return seconds(MINUTE, second),
    })]
}

/// gram.y `opt_type_modifiers`.
fn modifiers(list: Option<&TypePrecision<'_>>) -> Vec<Modifier> {
    list.iter()
        .flat_map(|list| list.args.iter())
        .map(modifier)
        .collect()
}

fn modifier(expr: &Expr<'_>) -> Modifier {
    if let Some(number) = number(expr) {
        return vec![number];
    }
    match expr {
        // `'(' a_expr ')'` keeps no node of its own.
        Expr::Parenthesized(parens) if parens.indirection.is_none() => modifier(&parens.expr),
        Expr::ColumnRef(column) if column.indirection.is_none() => {
            vec![Word::Name(name_text(
                column.name.folded(),
                column.name.text(),
            ))]
        }
        Expr::UnicodeStringLit(string) => {
            match unicode_string(string.lit.text(), string.uescape.as_ref()) {
                Some(value) => vec![Word::String(value.into_bytes())],
                None => words(expr),
            }
        }
        _ => words(expr),
    }
}

/// The number constant that gram.y makes of an expression. `doNegate` folds a
/// minus sign into the constant after it.
fn number(expr: &Expr<'_>) -> Option<Word> {
    match expr {
        Expr::IntegerLit(value) => Some(Word::Integer(integer_value(value.text()))),
        Expr::NumericLit(value) => Some(Word::Float {
            negative: false,
            text: value.text().to_owned(),
        }),
        Expr::Parenthesized(parens) if parens.indirection.is_none() => number(&parens.expr),
        Expr::Neg(operand) => match number(operand)? {
            Word::Integer(value) => Some(Word::Integer(value.map(|value| -value))),
            Word::Float { negative, text } => Some(Word::Float {
                negative: !negative,
                text,
            }),
            _ => None,
        },
        _ => None,
    }
}

/// The value of a `U&'...'` string.
fn unicode_string(raw: &str, uescape: Option<&UescapeSuffix<'_>>) -> Option<String> {
    match uescape {
        None => string_value(raw, DEFAULT_UESCAPE),
        Some(uescape) => {
            let escape = String::from_utf8(sconst_bytes(uescape.escape_char.text())?).ok()?;
            string_value(raw, &escape)
        }
    }
}

/// The tokens of an expression. Equal tokens make equal parse trees.
fn words(expr: &Expr<'_>) -> Modifier {
    let text = expr.render();
    crate::lex(&text)
        .tokens()
        .map(|token| word(token.kind(), token.text()))
        .collect()
}

fn word(kind: crate::TokenKind, text: &str) -> Word {
    if kind.static_text().is_some() {
        return Word::Fixed(text.to_ascii_uppercase());
    }
    if let Some(value) = sconst_bytes(text) {
        return Word::String(value);
    }
    let other = || Word::Other(text.to_owned());
    match text.as_bytes() {
        // A `UESCAPE` clause can follow, so the value is not known here.
        [b'u' | b'U', b'&', ..] => other(),
        // scan.l keeps the kind of a bit string as a lower-case letter.
        [first @ (b'b' | b'B' | b'x' | b'X'), b'\'', ..] => Word::Other(format!(
            "{}{}",
            char::from(first.to_ascii_lowercase()),
            &text[1..]
        )),
        [b'0'..=b'9', ..] => match integer_value(text) {
            // A larger integer is an `FCONST`, which keeps its text.
            Some(value) if value <= i64::from(i32::MAX) => Word::Integer(Some(value)),
            _ => other(),
        },
        [b'"' | b'_' | b'a'..=b'z' | b'A'..=b'Z' | 0x80.., ..] => match fold_name(text) {
            Some(name) => Word::Name(name.into_owned()),
            None => other(),
        },
        _ => other(),
    }
}
