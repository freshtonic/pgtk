//! The input functions of arrays, composite types, ranges and multiranges.
//!
//! Each of them splits the text and gives the parts to the input functions of
//! other types. The functions follow `arrayfuncs.c`, `rowtypes.c`,
//! `rangetypes.c` and `multirangetypes.c` of PostgreSQL 17.

use pgtk_catalog::{Builtin, CompositeDetail};
use pgtk_sql::TargetVersion;

use super::LiteralError;
use super::builtin::{
    Checked, Context, INVALID_TEXT, OUT_OF_RANGE, Refusal, integer, is_space, numeric, skip_space,
};
use super::datetime::{self, DateTimeType, Span};
use crate::types::{TypeRef, Typmod};

/// An error about the text of a whole array, range or record.
fn malformed(kind: &str, text: &str, detail: Option<&str>) -> Refusal {
    let mut error = LiteralError::new(
        INVALID_TEXT,
        format!("malformed {kind} literal: \"{text}\""),
    );
    error.detail = detail.map(str::to_owned);
    error.into()
}

/// The byte at `at`. The end of the text is a zero byte, as in C.
fn byte(text: &str, at: usize) -> u8 {
    text.as_bytes().get(at).copied().unwrap_or(0)
}

/// The text of a part. The scanners only leave out whole ASCII characters.
fn part(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).expect("the part has whole characters")
}

// Arrays.

/// `MAXDIM`.
const MAX_DIMENSIONS: usize = 6;
/// `MaxArraySize`.
const MAX_ARRAY_SIZE: i64 = 0x3FFF_FFFF / 8;

fn array_error(text: &str, detail: &str) -> Refusal {
    malformed("array", text, Some(detail))
}

fn unexpected(text: &str, character: char) -> Refusal {
    array_error(text, &format!("Unexpected \"{character}\" character."))
}

/// `program_limit_exceeded`.
fn limit(message: impl Into<String>) -> Refusal {
    LiteralError::new("54000", message).into()
}

fn too_large() -> Refusal {
    limit(format!(
        "array size exceeds the maximum allowed ({MAX_ARRAY_SIZE})"
    ))
}

fn upper_below_lower() -> Refusal {
    LiteralError::new("2202E", "upper bound cannot be less than lower bound").into()
}

const NO_DIMENSION: &str = "\"[\" must introduce explicitly-specified array dimensions.";
const NO_DIMENSION_VALUE: &str = "Missing array dimension value.";
const NO_BRACKET: &str = "Missing \"]\" after array dimensions.";
const NO_EQUALS: &str = "Missing \"=\" after array dimensions.";
const NO_START: &str = "Array value must start with \"{\" or dimension information.";
const NO_CONTENTS: &str = "Array contents must start with \"{\".";
const OTHER_DIMENSIONS: &str = "Specified array dimensions do not match array contents.";
const UNEVEN: &str = "Multidimensional arrays must have sub-arrays with matching dimensions.";
const END: &str = "Unexpected end of input.";
const JUNK: &str = "Junk after closing right brace.";
const BAD_QUOTES: &str = "Incorrectly quoted array element.";
const EXTRA_ELEMENT: &str = "Unexpected array element.";

/// The lower bound and the length of one dimension.
type Dimension = (i32, i64);

/// The type of the elements, and the character between them.
#[derive(Clone, Copy)]
pub(super) struct Element {
    pub ty: TypeRef,
    pub typmod: Typmod,
    pub delimiter: u8,
}

/// `array_in`.
pub(super) fn array(context: &Context<'_>, element: Element, text: &str) -> Checked {
    if context.version >= TargetVersion::Pg17 {
        ArrayReader {
            context,
            element,
            text,
            at: 0,
        }
        .read()
    } else {
        old_array(context, element, text)
    }
}

/// `ArrayToken`.
enum Token {
    Start,
    End,
    Delimiter,
    /// An element, or `None` for a null.
    Element(Option<String>),
}

/// `array_in` from 17, which reads the text once.
struct ArrayReader<'a> {
    context: &'a Context<'a>,
    element: Element,
    text: &'a str,
    at: usize,
}

impl ArrayReader<'_> {
    fn peek(&self) -> u8 {
        byte(self.text, self.at)
    }

    fn skip_space(&mut self) {
        while is_space(self.peek()) {
            self.at += 1;
        }
    }

    fn error<T>(&self, detail: &str) -> Checked<T> {
        Err(array_error(self.text, detail))
    }

    fn read(mut self) -> Checked {
        let dimensions = self.dimensions()?;
        if dimensions.is_empty() {
            if self.peek() != b'{' {
                return self.error(NO_START);
            }
        } else {
            if self.peek() != b'=' {
                return self.error(NO_EQUALS);
            }
            self.at += 1;
            self.skip_space();
            if self.peek() != b'{' {
                return self.error(NO_CONTENTS);
            }
        }
        self.contents(&dimensions)?;
        self.skip_space();
        if self.at < self.text.len() {
            return self.error(JUNK);
        }
        Ok(())
    }

    /// `ReadArrayDimensions`.
    fn dimensions(&mut self) -> Checked<Vec<Dimension>> {
        let mut dimensions = Vec::new();
        loop {
            self.skip_space();
            if self.peek() != b'[' {
                return Ok(dimensions);
            }
            self.at += 1;
            if dimensions.len() >= MAX_DIMENSIONS {
                return Err(too_many_dimensions());
            }
            let Some(first) = self.dimension_int()? else {
                return self.error(NO_DIMENSION);
            };
            let (lower, upper) = if self.peek() == b':' {
                self.at += 1;
                let Some(upper) = self.dimension_int()? else {
                    return self.error(NO_DIMENSION_VALUE);
                };
                (first, upper)
            } else {
                (1, first)
            };
            if self.peek() != b']' {
                return self.error(NO_BRACKET);
            }
            self.at += 1;
            if upper < lower {
                return Err(upper_below_lower());
            }
            if upper == i32::MAX {
                return Err(limit(format!("array upper bound is too large: {upper}")));
            }
            let length = i64::from(upper) - i64::from(lower) + 1;
            if length > i64::from(i32::MAX) {
                return Err(too_large());
            }
            dimensions.push((lower, length));
        }
    }

    /// `ReadDimensionInt`. It is `None` when nothing was read.
    fn dimension_int(&mut self) -> Checked<Option<i32>> {
        let rest = &self.text[self.at..];
        let digits = rest.strip_prefix(['+', '-']).unwrap_or(rest);
        let count = digits.bytes().take_while(u8::is_ascii_digit).count();
        if count == 0 {
            return Ok(None);
        }
        let number = &rest[..rest.len() - digits.len() + count];
        self.at += number.len();
        match number.parse() {
            Ok(number) => Ok(Some(number)),
            Err(_) => Err(limit("array bound is out of integer range")),
        }
    }

    /// `ReadArrayStr`.
    fn contents(&mut self, given: &[Dimension]) -> Checked {
        let mismatch = if given.is_empty() {
            UNEVEN
        } else {
            OTHER_DIMENSIONS
        };
        let mut depth = given.len();
        let mut lengths = [None; MAX_DIMENSIONS];
        for (length, (_, given)) in lengths.iter_mut().zip(given) {
            *length = Some(*given);
        }
        let mut frozen = !given.is_empty();
        let mut expect_delimiter = false;
        // The number of elements of each open level.
        let mut open = Vec::<i64>::new();
        loop {
            match self.token()? {
                Token::Start => {
                    if expect_delimiter {
                        return Err(unexpected(self.text, '{'));
                    }
                    if open.len() >= MAX_DIMENSIONS {
                        return Err(too_many_dimensions());
                    }
                    open.push(0);
                    if open.len() > depth {
                        if frozen {
                            return self.error(mismatch);
                        }
                        depth = open.len();
                    }
                }
                Token::End => {
                    let count = open.pop().expect("a level is open");
                    if count > 0 && !expect_delimiter {
                        return Err(unexpected(self.text, '}'));
                    }
                    if let Some(outer) = open.last_mut() {
                        *outer += 1;
                    }
                    if *lengths[open.len()].get_or_insert(count) != count {
                        return self.error(mismatch);
                    }
                    if open.is_empty() {
                        return Ok(());
                    }
                    expect_delimiter = true;
                }
                Token::Delimiter => {
                    if !expect_delimiter {
                        return Err(unexpected(self.text, self.element.delimiter.into()));
                    }
                    expect_delimiter = false;
                }
                Token::Element(element) => {
                    if expect_delimiter {
                        return self.error(EXTRA_ELEMENT);
                    }
                    self.context
                        .check(self.element.ty, self.element.typmod, element.as_deref())?;
                    frozen = true;
                    if open.len() != depth {
                        return self.error(mismatch);
                    }
                    *open.last_mut().expect("a level is open") += 1;
                    expect_delimiter = true;
                }
            }
        }
    }

    /// `ReadArrayToken`.
    fn token(&mut self) -> Checked<Token> {
        self.skip_space();
        let first = self.peek();
        if first == b'"' {
            return self.quoted();
        }
        let token = match first {
            0 => return self.error(END),
            b'{' => Token::Start,
            b'}' => Token::End,
            _ if first == self.element.delimiter => Token::Delimiter,
            _ => return self.unquoted(),
        };
        self.at += 1;
        Ok(token)
    }

    fn quoted(&mut self) -> Checked<Token> {
        let mut element = Vec::new();
        loop {
            self.at += 1;
            match self.peek() {
                0 => return self.error(END),
                b'\\' => {
                    self.at += 1;
                    if self.peek() == 0 {
                        return self.error(END);
                    }
                    element.push(self.peek());
                }
                b'"' => break,
                other => element.push(other),
            }
        }
        self.at += 1;
        self.skip_space();
        match self.peek() {
            0 => self.error(END),
            b'{' | b'}' => Ok(Token::Element(Some(part(element)))),
            next if next == self.element.delimiter => Ok(Token::Element(Some(part(element)))),
            _ => self.error(BAD_QUOTES),
        }
    }

    fn unquoted(&mut self) -> Checked<Token> {
        let mut element = Vec::new();
        // White space at the end is not part of the element.
        let mut length = 0;
        let mut has_escapes = false;
        loop {
            match self.peek() {
                0 => return self.error(END),
                b'{' => return Err(unexpected(self.text, '{')),
                b'"' => return self.error(BAD_QUOTES),
                b'\\' => {
                    self.at += 1;
                    if self.peek() == 0 {
                        return self.error(END);
                    }
                    element.push(self.peek());
                    length = element.len();
                    has_escapes = true;
                }
                next if next == b'}' || next == self.element.delimiter => {
                    element.truncate(length);
                    let is_null = !has_escapes && element.eq_ignore_ascii_case(b"null");
                    return Ok(Token::Element((!is_null).then(|| part(element))));
                }
                next => {
                    element.push(next);
                    if !is_space(next) {
                        length = element.len();
                    }
                }
            }
            self.at += 1;
        }
    }
}

fn too_many_dimensions() -> Refusal {
    limit(format!(
        "number of array dimensions exceeds the maximum allowed ({MAX_DIMENSIONS})"
    ))
}

/// The message before 17.
fn old_too_many_dimensions() -> Refusal {
    limit(format!(
        "number of array dimensions ({}) exceeds the maximum allowed ({MAX_DIMENSIONS})",
        MAX_DIMENSIONS + 1
    ))
}

/// `array_in` before 17. It reads the structure of the whole text first, and
/// the elements after that.
fn old_array(context: &Context<'_>, element: Element, text: &str) -> Checked {
    let (given, at) = old_dimensions(text)?;
    let mut contents = &text[at..];
    if given.is_empty() {
        if !contents.starts_with('{') {
            return Err(array_error(text, NO_START));
        }
    } else {
        let Some(rest) = contents.strip_prefix('=') else {
            return Err(array_error(text, NO_EQUALS));
        };
        contents = &rest[rest.len() - skip_space(rest.as_bytes()).len()..];
        if !contents.starts_with('{') {
            return Err(array_error(text, NO_CONTENTS));
        }
    }
    let lengths = count_elements(contents, element.delimiter)?;
    if !given.is_empty() && !given.iter().map(|(_, length)| length).eq(&lengths) {
        return Err(array_error(text, OTHER_DIMENSIONS));
    }
    // `ArrayGetNItemsSafe`.
    let mut count = 1_i64;
    for length in &lengths {
        count *= length;
        if count > i64::from(i32::MAX) {
            return Err(too_large());
        }
    }
    if count > MAX_ARRAY_SIZE {
        return Err(too_large());
    }
    // `ArrayCheckBoundsSafe`.
    for (lower, length) in &given {
        if i64::from(*lower) + length > i64::from(i32::MAX) {
            return Err(limit(format!("array lower bound is too large: {lower}")));
        }
    }
    if lengths.is_empty() || count == 0 {
        return Ok(());
    }
    old_elements(context, element, text, contents, &lengths, count)
}

/// The dimensions before the elements, and where they end.
fn old_dimensions(text: &str) -> Checked<(Vec<Dimension>, usize)> {
    let skip_number = |mut at: usize| {
        while matches!(byte(text, at), b'0'..=b'9' | b'-' | b'+') {
            at += 1;
        }
        at
    };
    let mut dimensions = Vec::new();
    let mut at = 0;
    loop {
        while is_space(byte(text, at)) {
            at += 1;
        }
        if byte(text, at) != b'[' {
            return Ok((dimensions, at));
        }
        at += 1;
        if dimensions.len() >= MAX_DIMENSIONS {
            return Err(old_too_many_dimensions());
        }
        let mut end = skip_number(at);
        if end == at {
            return Err(array_error(text, NO_DIMENSION));
        }
        let mut lower = 1;
        if byte(text, end) == b':' {
            lower = atoi(&text[at..end]);
            at = end + 1;
            end = skip_number(at);
            if end == at {
                return Err(array_error(text, NO_DIMENSION_VALUE));
            }
        }
        if byte(text, end) != b']' {
            return Err(array_error(text, NO_BRACKET));
        }
        let upper = atoi(&text[at..end]);
        at = end + 1;
        if upper < lower {
            return Err(upper_below_lower());
        }
        // It wraps around, and a negative length matches no array.
        let length = upper.wrapping_sub(lower).wrapping_add(1);
        dimensions.push((lower, length.into()));
    }
}

/// C's `atoi`: `strtol`, of which the low 32 bits stay.
#[expect(clippy::cast_possible_truncation, reason = "as in C")]
fn atoi(text: &str) -> i32 {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let mut value = 0_i64;
    for digit in digits.bytes().take_while(u8::is_ascii_digit) {
        let digit = i64::from(digit - b'0');
        value = value.saturating_mul(10);
        value = if text.starts_with('-') {
            value.saturating_sub(digit)
        } else {
            value.saturating_add(digit)
        };
    }
    value as i32
}

/// `ArrayParseState`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    NoLevel,
    LevelStarted,
    ElementStarted,
    QuotedElementStarted,
    QuotedElementCompleted,
    ElementDelimited,
    LevelCompleted,
    LevelDelimited,
}

/// `ArrayCount`: the length of each dimension, or none for an empty array. Its
/// errors show the text from the first brace on.
fn count_elements(text: &str, delimiter: u8) -> Checked<Vec<i64>> {
    let mut state = State::NoLevel;
    let mut level = 0;
    let mut depth = 1;
    let mut counts = [0_i64; MAX_DIMENSIONS];
    let mut elements = [1_i64; MAX_DIMENSIONS];
    let mut last_elements = [0_i64; MAX_DIMENSIONS];
    let mut in_quotes = false;
    let mut is_empty = true;
    let mut at = 0;
    let error = |detail| Err(array_error(text, detail));
    loop {
        if matches!(state, State::ElementStarted | State::QuotedElementStarted) {
            is_empty = false;
        }
        let next = byte(text, at);
        match next {
            0 => return error(END),
            b'\\' => {
                match state {
                    State::LevelStarted | State::ElementStarted | State::ElementDelimited => {
                        state = State::ElementStarted;
                    }
                    State::QuotedElementStarted => {}
                    _ => return Err(unexpected(text, '\\')),
                }
                at += 1;
                if byte(text, at) == 0 {
                    return error(END);
                }
            }
            b'"' => {
                if !matches!(
                    state,
                    State::LevelStarted | State::QuotedElementStarted | State::ElementDelimited
                ) {
                    return error(EXTRA_ELEMENT);
                }
                in_quotes = !in_quotes;
                state = if in_quotes {
                    State::QuotedElementStarted
                } else {
                    State::QuotedElementCompleted
                };
            }
            _ if in_quotes => {}
            b'{' => {
                if !matches!(
                    state,
                    State::NoLevel | State::LevelStarted | State::LevelDelimited
                ) {
                    return Err(unexpected(text, '{'));
                }
                state = State::LevelStarted;
                if level >= MAX_DIMENSIONS {
                    return Err(old_too_many_dimensions());
                }
                counts[level] = 0;
                level += 1;
                depth = depth.max(level);
            }
            b'}' => {
                let is_end = matches!(
                    state,
                    State::ElementStarted | State::QuotedElementCompleted | State::LevelCompleted
                );
                if !is_end && !(level == 1 && state == State::LevelStarted) {
                    return Err(unexpected(text, '}'));
                }
                state = State::LevelCompleted;
                level -= 1;
                if last_elements[level] != 0 && elements[level] != last_elements[level] {
                    return error(UNEVEN);
                }
                last_elements[level] = elements[level];
                elements[level] = 1;
                if level == 0 {
                    counts[depth - 1] += 1;
                    break;
                }
                counts[level - 1] += 1;
            }
            _ if next == delimiter => {
                state = match state {
                    State::ElementStarted | State::QuotedElementCompleted => {
                        State::ElementDelimited
                    }
                    State::LevelCompleted => State::LevelDelimited,
                    _ => return Err(unexpected(text, delimiter.into())),
                };
                elements[level - 1] += 1;
                counts[depth - 1] += 1;
            }
            _ if is_space(next) => {}
            _ => {
                if !matches!(
                    state,
                    State::LevelStarted | State::ElementStarted | State::ElementDelimited
                ) {
                    return error(EXTRA_ELEMENT);
                }
                state = State::ElementStarted;
            }
        }
        at += 1;
    }
    if !skip_space(&text.as_bytes()[at + 1..]).is_empty() {
        return error(JUNK);
    }
    Ok(if is_empty {
        Vec::new()
    } else {
        counts[..depth].to_vec()
    })
}

/// `ReadArrayStr` before 17. `text` is the whole text, for the errors. They
/// have no DETAIL, because [`count_elements`] should have found each error.
fn old_elements(
    context: &Context<'_>,
    element: Element,
    text: &str,
    contents: &str,
    lengths: &[i64],
    count: i64,
) -> Checked {
    let error = || Err(malformed("array", text, None));
    let depth = lengths.len();
    let mut index = [0_i64; MAX_DIMENSIONS];
    // `ArrayGetOffset0`, with the products of `mda_get_prod`.
    let offset = |index: &[i64]| {
        let mut product = 1_i64;
        let mut offset = 0_i64;
        for (index, length) in index[..depth].iter().zip(lengths).rev() {
            offset = offset.saturating_add(index.saturating_mul(product));
            product = product.saturating_mul(*length);
        }
        offset
    };
    let mut level = 0;
    let mut at = 0;
    let mut at_end = false;
    while !at_end {
        let mut value = Vec::new();
        let mut length = 0;
        let mut leading_space = true;
        let mut has_quoting = false;
        let mut in_quotes = false;
        let mut position = None;
        loop {
            let next = byte(contents, at);
            at += 1;
            match next {
                0 => return error(),
                b'\\' => {
                    if byte(contents, at) == 0 {
                        return error();
                    }
                    value.push(byte(contents, at));
                    at += 1;
                    leading_space = false;
                    length = value.len();
                    has_quoting = true;
                }
                b'"' => {
                    in_quotes = !in_quotes;
                    if in_quotes {
                        leading_space = false;
                    } else {
                        length = value.len();
                    }
                    has_quoting = true;
                }
                _ if in_quotes => value.push(next),
                b'{' => {
                    if level >= depth {
                        return error();
                    }
                    index[level] = 0;
                    level += 1;
                }
                b'}' => {
                    if level == 0 {
                        return error();
                    }
                    position.get_or_insert_with(|| offset(&index));
                    level -= 1;
                    index[level] = 0;
                    if level == 0 {
                        at_end = true;
                        break;
                    }
                    index[level - 1] += 1;
                }
                _ if next == element.delimiter => {
                    position.get_or_insert_with(|| offset(&index));
                    index[depth - 1] += 1;
                    break;
                }
                _ if is_space(next) => {
                    if !leading_space {
                        value.push(next);
                    }
                }
                _ => {
                    value.push(next);
                    leading_space = false;
                    length = value.len();
                }
            }
        }
        if !position.is_some_and(|position| (0..count).contains(&position)) {
            return error();
        }
        value.truncate(length);
        let is_null = !has_quoting && value.eq_ignore_ascii_case(b"null");
        let value = (!is_null).then(|| part(value));
        context.check(element.ty, element.typmod, value.as_deref())?;
    }
    Ok(())
}

// Composite types.

/// A part of a record or a range, up to a character that is not quoted and
/// for which `ends` is true. It is `None` when it is empty, and an error at the
/// end of the text.
fn quoted_part(
    text: &str,
    at: &mut usize,
    ends: impl Fn(u8) -> bool,
) -> Result<Option<String>, ()> {
    let mut value = Vec::new();
    let mut in_quotes = false;
    let start = *at;
    loop {
        let next = byte(text, *at);
        if !in_quotes && ends(next) {
            return Ok((*at > start).then(|| part(value)));
        }
        *at += 1;
        match next {
            0 => return Err(()),
            b'\\' => {
                if byte(text, *at) == 0 {
                    return Err(());
                }
                value.push(byte(text, *at));
                *at += 1;
            }
            b'"' if in_quotes && byte(text, *at) == b'"' => {
                value.push(b'"');
                *at += 1;
            }
            b'"' => in_quotes = !in_quotes,
            _ => value.push(next),
        }
    }
}

/// `record_in`.
pub(super) fn record(context: &Context<'_>, composite: &CompositeDetail, text: &str) -> Checked {
    let error = |detail| Err(malformed("record", text, Some(detail)));
    let mut at = text.len() - skip_space(text.as_bytes()).len();
    if byte(text, at) != b'(' {
        return error("Missing left parenthesis.");
    }
    at += 1;
    for (index, field) in composite.fields.iter().enumerate() {
        if index > 0 {
            if byte(text, at) != b',' {
                return error("Too few columns.");
            }
            at += 1;
        }
        let Ok(value) = quoted_part(text, &mut at, |byte| matches!(byte, b',' | b')')) else {
            return error(END);
        };
        context.check(field.ty, field.typmod.0, value.as_deref())?;
    }
    if byte(text, at) != b')' {
        return error("Too many columns.");
    }
    if !skip_space(&text.as_bytes()[at + 1..]).is_empty() {
        return error("Junk after right parenthesis.");
    }
    Ok(())
}

// Ranges.

/// The value of a bound, as far as it is known.
#[derive(Clone, Copy)]
enum Bound {
    /// Between two whole numbers: the value, or a number of days or of
    /// microseconds.
    Span(Span),
    /// The nearest `f64`, and whether other values can have the same one.
    Number(f64, bool),
}

impl Bound {
    /// Whether a value is above another one, when that is certain.
    fn is_above(self, other: Self) -> Option<bool> {
        match (self, other) {
            (Self::Span(value), Self::Span(other)) => {
                if value.first > other.last {
                    Some(true)
                } else if value.last <= other.first {
                    Some(false)
                } else {
                    None
                }
            }
            (Self::Number(value, rounded), Self::Number(other, other_rounded)) => {
                let is_known = value != other || !(rounded || other_rounded);
                is_known.then_some(value > other)
            }
            _ => None,
        }
    }
}

/// The range types of PostgreSQL itself. For any other one, the operator class
/// can have an order of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RangeKind {
    Int4,
    Int8,
    Numeric,
    Date,
    Timestamp,
    TimestampTz,
}

const RANGES: [(Builtin, RangeKind); 6] = [
    (Builtin::Int4range, RangeKind::Int4),
    (Builtin::Int8range, RangeKind::Int8),
    (Builtin::Numrange, RangeKind::Numeric),
    (Builtin::Daterange, RangeKind::Date),
    (Builtin::Tsrange, RangeKind::Timestamp),
    (Builtin::Tstzrange, RangeKind::TimestampTz),
];

impl RangeKind {
    /// The input function of the bounds.
    fn bound(self, context: &Context<'_>, text: &str) -> Checked<Bound> {
        let version = context.version;
        let date_time = |ty| datetime::date_time(text, ty, context.date_order(), version);
        let span = match self {
            Self::Int4 => integer(text, "integer", 31, version)?.into(),
            Self::Int8 => integer(text, "bigint", 63, version)?.into(),
            Self::Date => date_time(DateTimeType::Date)?,
            Self::Timestamp => date_time(DateTimeType::Timestamp)?,
            Self::TimestampTz => date_time(DateTimeType::TimestampTz)?,
            Self::Numeric => {
                numeric(text, version)?;
                return number(text);
            }
        };
        Ok(Bound::Span(span))
    }

    /// The largest value, after which the canonical form has no next one, with
    /// the error.
    fn last(self) -> Option<(i128, &'static str, &'static str)> {
        match self {
            Self::Int4 => Some((i32::MAX.into(), OUT_OF_RANGE, "integer out of range")),
            Self::Int8 => Some((i64::MAX.into(), OUT_OF_RANGE, "bigint out of range")),
            Self::Date => Some((datetime::LAST_DATE, "22008", "date out of range")),
            _ => None,
        }
    }
}

/// The value of a `numeric` that `numeric_in` accepts.
fn number(text: &str) -> Checked<Bound> {
    let text = text.trim_matches(|c: char| u8::try_from(c).is_ok_and(is_space));
    // A NaN is above each other value.
    if text.eq_ignore_ascii_case("nan") {
        return Err(Refusal::NotSure);
    }
    let value = text.parse::<f64>().map_err(|_| Refusal::NotSure)?;
    let digits = text.bytes().filter(u8::is_ascii_digit).count();
    let is_limit = !(1e-300..1e300).contains(&value.abs());
    Ok(Bound::Number(
        value,
        digits > 15 || (is_limit && digits > 0),
    ))
}

/// `range_in`.
pub(super) fn range(context: &Context<'_>, ty: TypeRef, subtype: TypeRef, text: &str) -> Checked {
    let error = |detail| Err(malformed("range", text, Some(detail)));
    let mut at = text.len() - skip_space(text.as_bytes()).len();
    if starts_with_empty(&text.as_bytes()[at..]) {
        if !skip_space(&text.as_bytes()[at + EMPTY.len()..]).is_empty() {
            return error("Junk after \"empty\" key word.");
        }
        return Ok(());
    }
    let lower_inclusive = byte(text, at) == b'[';
    if !lower_inclusive && byte(text, at) != b'(' {
        return error("Missing left parenthesis or bracket.");
    }
    at += 1;
    let ends = |byte| matches!(byte, b',' | b')' | b']');
    let Ok(lower) = quoted_part(text, &mut at, ends) else {
        return error(END);
    };
    if byte(text, at) != b',' {
        return error("Missing comma after lower bound.");
    }
    at += 1;
    let Ok(upper) = quoted_part(text, &mut at, ends) else {
        return error(END);
    };
    let upper_inclusive = byte(text, at) == b']';
    if byte(text, at) == b',' {
        return error("Too many commas.");
    }
    if !skip_space(&text.as_bytes()[at + 1..]).is_empty() {
        return error("Junk after right parenthesis or bracket.");
    }

    let found = context.catalog.as_builtin(ty);
    let is = |builtin| found == Some(builtin);
    let Some((_, kind)) = RANGES.iter().find(|(range, _)| is(*range)) else {
        for bound in [lower, upper].into_iter().flatten() {
            context.check(subtype, -1, Some(&bound))?;
        }
        return Err(Refusal::NotSure);
    };
    let read = |bound: Option<String>| bound.map(|text| kind.bound(context, &text)).transpose();
    let lower = read(lower)?;
    let upper = read(upper)?;
    if let (Some(lower), Some(upper)) = (lower, upper) {
        if lower.is_above(upper).ok_or(Refusal::NotSure)? {
            return Err(LiteralError::new(
                "22000",
                "range lower bound must be less than or equal to range upper bound",
            )
            .into());
        }
        let is_equal = matches!(
            (lower, upper),
            (Bound::Span(lower), Bound::Span(upper)) if lower.first == upper.last
        );
        // An empty range has no canonical form.
        if is_equal && !(lower_inclusive && upper_inclusive) {
            return Ok(());
        }
    }
    // The canonical form of a range of whole numbers is `[)`.
    let Some((last, sqlstate, message)) = kind.last() else {
        return Ok(());
    };
    let moves = [(lower, !lower_inclusive), (upper, upper_inclusive)];
    for (bound, moves) in moves {
        if let Some(Bound::Span(span)) = bound
            && moves
            && (span.first..=span.last).contains(&last)
        {
            if span.first < span.last || context.version < TargetVersion::Pg16 {
                return Err(Refusal::NotSure);
            }
            return Err(LiteralError::new(sqlstate, message).into());
        }
    }
    Ok(())
}

const EMPTY: &str = "empty";

fn starts_with_empty(bytes: &[u8]) -> bool {
    bytes
        .get(..EMPTY.len())
        .is_some_and(|word| word.eq_ignore_ascii_case(EMPTY.as_bytes()))
}

/// `multirange_in`.
pub(super) fn multirange(
    context: &Context<'_>,
    range_type: TypeRef,
    subtype: TypeRef,
    text: &str,
) -> Checked {
    #[derive(Clone, Copy)]
    enum State {
        BeforeRange,
        InRange,
        Escaped,
        Quoted,
        QuotedEscaped,
        AfterRange,
    }

    let error = |detail| Err(malformed("multirange", text, Some(detail)));
    let mut at = text.len() - skip_space(text.as_bytes()).len();
    if byte(text, at) != b'{' {
        return error("Missing left brace.");
    }
    let mut state = State::BeforeRange;
    let mut has_ranges = false;
    let mut start = 0;
    loop {
        at += 1;
        let next = byte(text, at);
        if next == 0 {
            return error(END);
        }
        // Also after a backslash.
        if is_space(next) {
            continue;
        }
        state = match (state, next) {
            (State::BeforeRange, b'[' | b'(') => {
                start = at;
                State::InRange
            }
            (State::BeforeRange, b'}') if !has_ranges => break,
            (State::BeforeRange, _) if starts_with_empty(&text.as_bytes()[at..]) => {
                has_ranges = true;
                at += EMPTY.len() - 1;
                State::AfterRange
            }
            (State::BeforeRange, _) => return error("Expected range start."),
            (State::InRange, b']' | b')') => {
                has_ranges = true;
                range(context, range_type, subtype, &text[start..=at])?;
                State::AfterRange
            }
            (State::InRange, b'"') => State::Quoted,
            (State::InRange, b'\\') => State::Escaped,
            (State::InRange | State::Escaped, _) => State::InRange,
            (State::Quoted, b'"') if byte(text, at + 1) == b'"' => {
                at += 1;
                State::Quoted
            }
            (State::Quoted, b'"') => State::InRange,
            (State::Quoted, b'\\') => State::QuotedEscaped,
            (State::Quoted | State::QuotedEscaped, _) => State::Quoted,
            (State::AfterRange, b',') => State::BeforeRange,
            (State::AfterRange, b'}') => break,
            (State::AfterRange, _) => return error("Expected comma or end of multirange."),
        };
    }
    if !skip_space(&text.as_bytes()[at + 1..]).is_empty() {
        return error(JUNK);
    }
    Ok(())
}
