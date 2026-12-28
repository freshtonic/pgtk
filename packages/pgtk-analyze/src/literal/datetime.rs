//! The input functions of `date`, `time`, `timestamp` and `interval`.
//!
//! The functions follow `datetime.c` of PostgreSQL 17 step by step, and keep
//! its names in their comments. A comment names each version that differs.
//!
//! Three things of a session change what a text means, and Analysis does not
//! always know them. The order of the fields comes from the caller. The time zone and `IntervalStyle` only matter for
//! a value at the limit of its type, so such a value is not checked.

use pgtk_sql::TargetVersion;

use super::builtin::{Checked, Refusal, is_space, skip_space};
use super::zones::{self, ZoneName};
use super::{DateOrder, LiteralError};
use crate::types::Typmod;

/// `DateTimeParseError`: why a text is not a date or a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    BadFormat,
    FieldOverflow,
    /// A month or a day out of range, which gets a hint about `DateStyle`.
    MonthDayOverflow,
    ZoneOverflow,
    /// The fields are good, and the value is not in the range of the type.
    ValueOverflow,
    /// It depends on something that this module does not know.
    NotSure,
}

type Decoded<T = ()> = Result<T, Fault>;

/// The types that are not `interval`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DateTimeType {
    Date,
    Time,
    TimeTz,
    Timestamp,
    TimestampTz,
}

impl DateTimeType {
    fn name(self) -> &'static str {
        match self {
            Self::Date => "date",
            Self::Time => "time",
            Self::TimeTz => "time with time zone",
            Self::Timestamp => "timestamp",
            Self::TimestampTz => "timestamp with time zone",
        }
    }
}

/// The first and the last value that a date or a time can be. They are days, or
/// microseconds. The unknown part is the time zone or the current time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Span {
    pub first: i128,
    pub last: i128,
}

impl From<i128> for Span {
    fn from(value: i128) -> Self {
        Self {
            first: value,
            last: value,
        }
    }
}

impl Span {
    /// Any value that is not infinite.
    const UNKNOWN: Self = Self {
        first: i128::MIN + 1,
        last: i128::MAX - 1,
    };

    fn infinity(is_negative: bool) -> Self {
        if is_negative { i128::MIN } else { i128::MAX }.into()
    }
}

/// The last date that is not infinite, as a Julian day.
pub(super) const LAST_DATE: i128 = 2_147_483_493;

/// `date_in`, `time_in`, `timetz_in`, `timestamp_in` and `timestamptz_in`.
pub(super) fn date_time(
    text: &str,
    ty: DateTimeType,
    order: DateOrder,
    version: TargetVersion,
) -> Checked<Span> {
    let decoder = Decoder::new(order, version);
    let result = match ty {
        DateTimeType::Date => decoder.date(text),
        DateTimeType::Time | DateTimeType::TimeTz => decoder.time(text).map(|()| Span::UNKNOWN),
        DateTimeType::Timestamp => decoder.timestamp(text, false),
        DateTimeType::TimestampTz => decoder.timestamp(text, true),
    };
    result.map_err(|fault| match fault {
        Fault::ValueOverflow => {
            let ty = match ty {
                DateTimeType::Date => "date",
                _ => "timestamp",
            };
            overflow(format!("{ty} out of range: \"{text}\""))
        }
        _ => error(fault, text, ty.name(), version),
    })
}

/// `interval_in`.
pub(super) fn interval(text: &str, typmod: Typmod, version: TargetVersion) -> Checked {
    let check = |sql_standard| interval_in(text, typmod, sql_standard, version);
    let mut result = check(false);
    if check(true) != result {
        result = Err(Fault::NotSure);
    }
    result.map_err(|fault| match fault {
        Fault::ValueOverflow => overflow("interval out of range".to_owned()),
        Fault::FieldOverflow => LiteralError::new(
            "22015",
            format!("interval field value out of range: \"{text}\""),
        )
        .into(),
        _ => error(fault, text, "interval", version),
    })
}

fn overflow(message: String) -> Refusal {
    LiteralError::new("22008", message).into()
}

/// `DateTimeParseError`.
fn error(fault: Fault, text: &str, ty: &str, version: TargetVersion) -> Refusal {
    let out_of_range = format!("date/time field value out of range: \"{text}\"");
    match fault {
        Fault::BadFormat => LiteralError::new(
            "22007",
            format!("invalid input syntax for type {ty}: \"{text}\""),
        )
        .into(),
        Fault::FieldOverflow => overflow(out_of_range),
        Fault::MonthDayOverflow => {
            let setting = if version >= TargetVersion::Pg18 {
                "DateStyle"
            } else {
                "datestyle"
            };
            let mut error = LiteralError::new("22008", out_of_range);
            error.hint = Some(format!(
                "Perhaps you need a different \"{setting}\" setting."
            ));
            error.into()
        }
        Fault::ZoneOverflow => LiteralError::new(
            "22009",
            format!("time zone displacement out of range: \"{text}\""),
        )
        .into(),
        Fault::ValueOverflow | Fault::NotSure => Refusal::NotSure,
    }
}

// The bits of a field mask: `DTK_M` of each field type.
const RESERVED: u32 = 1;
const MONTH: u32 = 1 << 1;
const YEAR: u32 = 1 << 2;
const DAY: u32 = 1 << 3;
const ZONE: u32 = 1 << 5;
const DST_ZONE: u32 = 1 << 6;
const AM_PM: u32 = 1 << 9;
const HOUR: u32 = 1 << 10;
const MINUTE: u32 = 1 << 11;
const SECOND: u32 = 1 << 12;
const MILLISECOND: u32 = 1 << 13;
const MICROSECOND: u32 = 1 << 14;
const DAY_OF_YEAR: u32 = 1 << 15;
const DAY_OF_WEEK: u32 = 1 << 16;
const ERA: u32 = 1 << 18;
const WEEK: u32 = 1 << 24;
const DECADE: u32 = 1 << 25;
const CENTURY: u32 = 1 << 26;
const MILLENNIUM: u32 = 1 << 27;
const DST_MODIFIER: u32 = 1 << 28;
const ALL_SECONDS: u32 = SECOND | MILLISECOND | MICROSECOND;
const DATE: u32 = YEAR | MONTH | DAY;
const TIME: u32 = HOUR | MINUTE | ALL_SECONDS;

/// 1970-01-01, as a Julian day.
const EPOCH: i32 = 2_440_588;
/// 2000-01-01, as a Julian day.
const J2000: i32 = 2_451_545;
const SECONDS_PER_DAY: i64 = 86_400;
const MICROS_PER_SECOND: i64 = 1_000_000;
const MICROS_PER_MINUTE: i64 = 60 * MICROS_PER_SECOND;
const MICROS_PER_HOUR: i64 = 60 * MICROS_PER_MINUTE;
const MICROS_PER_DAY: i64 = SECONDS_PER_DAY * MICROS_PER_SECOND;

/// The kind of a field of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FieldKind {
    Number,
    /// Letters only.
    Word,
    /// A sign and letters.
    Special,
    Date,
    Time,
    /// A sign and digits.
    Zone,
}

#[derive(Clone, Debug)]
struct Field {
    kind: FieldKind,
    /// The text in lower case. It is ASCII.
    text: String,
}

/// `ParseDateTime`: split the text into fields. `size` is the size of the
/// buffer that PostgreSQL copies the fields to.
fn split(text: &str, size: usize) -> Decoded<Vec<Field>> {
    const MAX_FIELDS: usize = 25;

    /// The fields with the text that is left, and the space in the buffer.
    struct Splitter<'t> {
        rest: &'t [u8],
        used: usize,
        size: usize,
        field: String,
    }
    impl Splitter<'_> {
        fn next(&self) -> u8 {
            self.rest.first().copied().unwrap_or(0)
        }
        fn take(&mut self) -> Decoded {
            if self.used + 1 >= self.size {
                return Err(Fault::BadFormat);
            }
            self.used += 1;
            self.field
                .push(char::from(self.next().to_ascii_lowercase()));
            self.rest = &self.rest[1..];
            Ok(())
        }
        fn take_while(&mut self, accept: impl Fn(u8) -> bool) -> Decoded {
            while accept(self.next()) {
                self.take()?;
            }
            Ok(())
        }
    }

    let digit = |byte: u8| byte.is_ascii_digit();
    let letter = |byte: u8| byte.is_ascii_alphabetic();
    let mut fields = Vec::new();
    let mut from = Splitter {
        rest: text.as_bytes(),
        used: 0,
        size,
        field: String::new(),
    };
    while !from.rest.is_empty() {
        let first = from.next();
        if is_space(first) {
            from.rest = &from.rest[1..];
            continue;
        }
        if fields.len() >= MAX_FIELDS {
            return Err(Fault::BadFormat);
        }
        let kind = if digit(first) {
            from.take_while(digit)?;
            match from.next() {
                b':' => {
                    from.take_while(|byte| digit(byte) || byte == b':' || byte == b'.')?;
                    FieldKind::Time
                }
                delimiter @ (b'-' | b'/' | b'.') => {
                    from.take()?;
                    if digit(from.next()) {
                        from.take_while(digit)?;
                        if from.next() == delimiter {
                            from.take_while(|byte| digit(byte) || byte == delimiter)?;
                            FieldKind::Date
                        } else if delimiter == b'.' {
                            FieldKind::Number
                        } else {
                            FieldKind::Date
                        }
                    } else {
                        from.take_while(|byte| byte.is_ascii_alphanumeric() || byte == delimiter)?;
                        FieldKind::Date
                    }
                }
                _ => FieldKind::Number,
            }
        } else if first == b'.' {
            from.take()?;
            from.take_while(digit)?;
            FieldKind::Number
        } else if letter(first) {
            from.take_while(letter)?;
            let is_date = match from.next() {
                b'-' | b'/' | b'.' => true,
                b'+' | b'0'..=b'9' => date_word(&from.field, TargetVersion::Pg19).is_none(),
                _ => false,
            };
            if is_date {
                from.take()?;
                from.take_while(|byte| byte.is_ascii_alphanumeric() || b"+-/_.:".contains(&byte))?;
                FieldKind::Date
            } else {
                FieldKind::Word
            }
        } else if first == b'+' || first == b'-' {
            from.take()?;
            from.rest = skip_space(from.rest);
            if digit(from.next()) {
                from.take_while(|byte| digit(byte) || b":.-".contains(&byte))?;
                FieldKind::Zone
            } else if letter(from.next()) {
                from.take_while(letter)?;
                FieldKind::Special
            } else {
                return Err(Fault::BadFormat);
            }
        } else if first.is_ascii_punctuation() {
            from.rest = &from.rest[1..];
            continue;
        } else {
            return Err(Fault::BadFormat);
        };
        // The end of the field in the buffer.
        from.used += 1;
        fields.push(Field {
            kind,
            text: std::mem::take(&mut from.field),
        });
    }
    Ok(fields)
}

/// A reserved word of a date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reserved {
    AllBalls,
    Epoch,
    /// `infinity`.
    Late,
    /// `-infinity`.
    Early,
    Now,
    /// `yesterday`, `today` and `tomorrow`.
    SomeDay,
}

/// The label of the next field, such as `j` for a Julian day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Label {
    Year,
    Month,
    Day,
    Hour,
    Minute,
    Second,
    Julian,
    Time,
    /// A label that is good for no field.
    Other,
}

/// What a word of a date means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DateWord {
    Reserved(Reserved),
    Era {
        bc: bool,
    },
    AmPm {
        pm: bool,
    },
    Month(i32),
    DayOfWeek,
    DstModifier,
    Ignored,
    Label(Label),
    /// `t`, before a time.
    IsoTime,
}

/// `DecodeSpecial`: look a word up in `datetktbl`. No word there has more than
/// 9 letters, and PostgreSQL compares 10.
fn date_word(word: &str, version: TargetVersion) -> Option<DateWord> {
    use DateWord as W;
    Some(match word {
        "+infinity" if version < TargetVersion::Pg16 => return None,
        "infinity" | "+infinity" => W::Reserved(Reserved::Late),
        "-infinity" => W::Reserved(Reserved::Early),
        "allballs" => W::Reserved(Reserved::AllBalls),
        "epoch" => W::Reserved(Reserved::Epoch),
        "now" => W::Reserved(Reserved::Now),
        "today" | "tomorrow" | "yesterday" => W::Reserved(Reserved::SomeDay),
        "ad" => W::Era { bc: false },
        "bc" => W::Era { bc: true },
        "am" => W::AmPm { pm: false },
        "pm" => W::AmPm { pm: true },
        "at" | "on" => W::Ignored,
        "jan" | "january" => W::Month(1),
        "feb" | "february" => W::Month(2),
        "mar" | "march" => W::Month(3),
        "apr" | "april" => W::Month(4),
        "may" => W::Month(5),
        "jun" | "june" => W::Month(6),
        "jul" | "july" => W::Month(7),
        "aug" | "august" => W::Month(8),
        "sep" | "sept" | "september" => W::Month(9),
        "oct" | "october" => W::Month(10),
        "nov" | "november" => W::Month(11),
        "dec" | "december" => W::Month(12),
        "sun" | "sunday" | "mon" | "monday" | "tue" | "tues" | "tuesday" | "wed" | "wednesday"
        | "weds" | "thu" | "thur" | "thurs" | "thursday" | "fri" | "friday" | "sat"
        | "saturday" => W::DayOfWeek,
        "dst" => W::DstModifier,
        "y" => W::Label(Label::Year),
        "m" => W::Label(Label::Month),
        "d" => W::Label(Label::Day),
        "h" => W::Label(Label::Hour),
        "mm" => W::Label(Label::Minute),
        "s" => W::Label(Label::Second),
        "j" | "jd" | "julian" => W::Label(Label::Julian),
        "dow" | "doy" | "isodow" | "isoyear" => W::Label(Label::Other),
        "t" => W::IsoTime,
        _ => return None,
    })
}

/// C's `strtol`: the number at the start, and the text after it. `None` stands
/// for a number that is out of range. Without a digit it is 0, and nothing is
/// taken.
fn strtol(text: &str) -> (Option<i64>, &str) {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let end = digits
        .bytes()
        .position(|byte| !byte.is_ascii_digit())
        .unwrap_or(digits.len());
    if end == 0 {
        return (Some(0), text);
    }
    let number = &text[..text.len() - digits.len() + end];
    (number.parse().ok(), &digits[end..])
}

/// `strtoint`: `strtol` in the range of an `int`.
fn strtoint(text: &str) -> (Option<i32>, &str) {
    let (value, rest) = strtol(text);
    (value.and_then(|value| i32::try_from(value).ok()), rest)
}

/// C's `atoi`, which keeps the low bits of a `long`.
#[expect(clippy::cast_possible_truncation, reason = "C does the same")]
fn atoi(text: &str) -> i32 {
    let limit = if text.starts_with('-') {
        i64::MIN
    } else {
        i64::MAX
    };
    strtol(text).0.unwrap_or(limit) as i32
}

/// C's `strtod` over `.` and the text after it.
fn strtod_fraction(text: &str) -> Decoded<(f64, &str)> {
    let digits = text[1..].bytes().take_while(u8::is_ascii_digit).count();
    let (number, rest) = text.split_at(1 + digits);
    if digits == 0 {
        return Ok((0.0, text));
    }
    if let Some(exponent) = rest.strip_prefix('e')
        && exponent
            .strip_prefix(['+', '-'])
            .unwrap_or(exponent)
            .starts_with(|c: char| c.is_ascii_digit())
    {
        return Err(Fault::NotSure);
    }
    let value = number.parse().map_err(|_| Fault::NotSure)?;
    Ok((value, rest))
}

/// `ParseFraction`: the point and the digits at the end of a number.
fn fraction(text: &str, version: TargetVersion) -> Decoded<f64> {
    if text == "." && version >= TargetVersion::Pg15 {
        return Ok(0.0);
    }
    // Before 18 `strtod` also reads an exponent here.
    if version >= TargetVersion::Pg18 && !text[1..].bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Fault::BadFormat);
    }
    let (value, rest) = strtod_fraction(text)?;
    if rest.is_empty() {
        Ok(value)
    } else {
        Err(Fault::BadFormat)
    }
}

/// The microseconds of a fraction of a second.
#[expect(clippy::cast_possible_truncation, reason = "the fraction is below 1")]
fn micros(fraction: f64) -> i64 {
    (fraction * 1_000_000.0).round_ties_even() as i64
}

fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// `date2j`: the Julian day of a date. It overflows as C does.
fn julian_day(year: i32, month: i32, day: i32) -> i32 {
    let (year, month) = if month > 2 {
        (year.wrapping_add(4800), month + 1)
    } else {
        (year.wrapping_add(4799), month + 13)
    };
    let century = year / 100;
    year.wrapping_mul(365)
        .wrapping_sub(32_167)
        .wrapping_add(year / 4 - century + century / 4)
        .wrapping_add(7834 * month / 256)
        .wrapping_add(day)
}

/// `j2date`: the year, month and day of a Julian day.
fn date_of(julian_day: i32) -> (i32, i32, i32) {
    let mut julian = julian_day.cast_unsigned().wrapping_add(32_044);
    let mut quad = julian / 146_097;
    let extra = julian
        .wrapping_sub(quad.wrapping_mul(146_097))
        .wrapping_mul(4)
        .wrapping_add(3);
    julian = julian
        .wrapping_add(60)
        .wrapping_add(quad.wrapping_mul(3))
        .wrapping_add(extra / 146_097);
    quad = julian / 1461;
    julian -= quad * 1461;
    let mut year = (julian * 4 / 1461).cast_signed();
    julian = if year != 0 {
        (julian + 305) % 365
    } else {
        (julian + 306) % 366
    } + 123;
    year += (quad * 4).cast_signed();
    let month_index = julian * 2141 / 65_536;
    let day = julian - 7834 * month_index / 256;
    let month = (month_index + 10) % 12 + 1;
    (year - 4800, month.cast_signed(), day.cast_signed())
}

/// `time_overflows`.
fn time_overflows(hour: i32, minute: i32, second: i32, micros: i64) -> bool {
    !(0..=24).contains(&hour)
        || !(0..60).contains(&minute)
        || !(0..=60).contains(&second)
        || !(0..=MICROS_PER_SECOND).contains(&micros)
        || time_of_day(hour, minute, second, micros) > MICROS_PER_DAY
}

fn time_of_day(hour: i32, minute: i32, second: i32, micros: i64) -> i64 {
    ((i64::from(hour) * 60 + i64::from(minute)) * 60 + i64::from(second)) * MICROS_PER_SECOND
        + micros
}

/// `DecodeTimezone`: the seconds east of UTC.
fn zone_offset(text: &str) -> Decoded<i32> {
    let Some(digits) = text.strip_prefix(['+', '-']) else {
        return Err(Fault::BadFormat);
    };
    let number = |text| match strtoint(text) {
        (Some(value), rest) => Ok((value, rest)),
        (None, _) => Err(Fault::ZoneOverflow),
    };
    let (mut hour, mut rest) = number(digits)?;
    let mut minute = 0;
    let mut second = 0;
    if let Some(after) = rest.strip_prefix(':') {
        (minute, rest) = number(after)?;
        if let Some(after) = rest.strip_prefix(':') {
            (second, rest) = number(after)?;
        }
    } else if rest.is_empty() && text.len() > 3 {
        minute = hour % 100;
        hour /= 100;
    }
    if !(0..=15).contains(&hour) || !(0..60).contains(&minute) || !(0..60).contains(&second) {
        return Err(Fault::ZoneOverflow);
    }
    if !rest.is_empty() {
        return Err(Fault::BadFormat);
    }
    let offset = (hour * 60 + minute) * 60 + second;
    Ok(if text.starts_with('-') {
        -offset
    } else {
        offset
    })
}

/// What the text says about the time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    /// Nothing, so it is the time zone of the session.
    Session,
    /// The seconds east of UTC.
    Offset(i32),
    /// An abbreviation, whose offset this module does not know.
    Abbreviation,
    /// The name of a zone.
    Named,
}

/// What the text is, apart from the fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    Fields,
    Epoch,
    Late,
    Early,
}

/// The state of `DecodeDateTime` and `DecodeTimeOnly`.
struct Decoder {
    order: DateOrder,
    version: TargetVersion,
    year: i32,
    month: i32,
    day: i32,
    day_of_year: i32,
    hour: i32,
    minute: i32,
    second: i32,
    micros: i64,
    /// The fields that the text gave.
    mask: u32,
    label: Option<Label>,
    text_month: bool,
    julian: bool,
    /// The year has one or two digits.
    short_year: bool,
    bc: bool,
    pm: Option<bool>,
    zone: Zone,
    /// The date or the time is the current one.
    current: bool,
    value: Value,
}

impl Decoder {
    fn new(order: DateOrder, version: TargetVersion) -> Self {
        Self {
            order,
            version,
            year: 0,
            month: 0,
            day: 0,
            day_of_year: 0,
            hour: 0,
            minute: 0,
            second: 0,
            micros: 0,
            mask: 0,
            label: None,
            text_month: false,
            julian: false,
            short_year: false,
            bc: false,
            pm: None,
            zone: Zone::Session,
            current: false,
            value: Value::Fields,
        }
    }

    /// Before 16 a label such as `y` or `h` works before any number.
    fn has_labels(&self) -> bool {
        self.version < TargetVersion::Pg16
    }

    fn set_julian_day(&mut self, day: i32) {
        (self.year, self.month, self.day) = date_of(day);
        self.julian = true;
    }

    /// `date_in`.
    fn date(mut self, text: &str) -> Decoded<Span> {
        self.date_time(&split(text, 129)?)?;
        match self.value {
            Value::Epoch => return Ok(i128::from(EPOCH).into()),
            Value::Late | Value::Early => return Ok(Span::infinity(self.value == Value::Early)),
            Value::Fields if self.current => return Ok(Span::UNKNOWN),
            Value::Fields => {}
        }
        if !self.is_valid_julian() {
            return Err(Fault::ValueOverflow);
        }
        let day = i128::from(julian_day(self.year, self.month, self.day));
        if (0..=LAST_DATE).contains(&day) {
            Ok(day.into())
        } else {
            Err(Fault::ValueOverflow)
        }
    }

    /// `timestamp_in` and `timestamptz_in`, with `tm2timestamp`.
    fn timestamp(mut self, text: &str, with_zone: bool) -> Decoded<Span> {
        const MIN: i128 = -211_813_488_000_000_000;
        const END: i128 = 9_223_371_331_200_000_000;

        self.date_time(&split(text, 153)?)?;
        match self.value {
            Value::Epoch => {
                return Ok((i128::from(EPOCH - J2000) * i128::from(MICROS_PER_DAY)).into());
            }
            Value::Late | Value::Early => return Ok(Span::infinity(self.value == Value::Early)),
            Value::Fields if self.current => return Ok(Span::UNKNOWN),
            Value::Fields => {}
        }
        if !self.is_valid_julian() {
            return Err(Fault::ValueOverflow);
        }
        let day = i128::from(julian_day(self.year, self.month, self.day) - J2000);
        let time = time_of_day(self.hour, self.minute, self.second, self.micros);
        if !(0..=MICROS_PER_DAY).contains(&time) {
            // Before 16 `h` takes any number, and the answer then depends on how
            // far the time moves the date.
            return Err(Fault::NotSure);
        }
        let local = day * i128::from(MICROS_PER_DAY) + i128::from(time);
        let valid = |value: i128| (MIN..END).contains(&value);
        let value = match self.zone {
            _ if !with_zone => local.into(),
            Zone::Offset(offset) => {
                (local - i128::from(offset) * i128::from(MICROS_PER_SECOND)).into()
            }
            // Each offset is below a week, also in a POSIX time zone.
            _ => {
                let margin = 7 * i128::from(MICROS_PER_DAY);
                Span {
                    first: local - margin,
                    last: local + margin,
                }
            }
        };
        match (valid(value.first), valid(value.last)) {
            (true, true) => Ok(value),
            (false, false) => Err(Fault::ValueOverflow),
            _ => Err(Fault::NotSure),
        }
    }

    /// `time_in` and `timetz_in`.
    fn time(mut self, text: &str) -> Decoded {
        self.time_only(&split(text, 129)?)
    }

    /// `IS_VALID_JULIAN`.
    fn is_valid_julian(&self) -> bool {
        let month = (self.year, self.month);
        ((-4713, 11)..(5_874_898, 6)).contains(&month)
    }

    /// `DecodeDateTime`.
    fn date_time(&mut self, fields: &[Field]) -> Decoded {
        for (index, field) in fields.iter().enumerate() {
            let text = field.text.as_str();
            let found = match field.kind {
                FieldKind::Date if self.label == Some(Label::Julian) => {
                    let (Some(day @ 0..), rest) = strtoint(text) else {
                        return Err(Fault::FieldOverflow);
                    };
                    self.set_julian_day(day);
                    self.zone = Zone::Offset(zone_offset(rest)?);
                    self.label = None;
                    DATE | TIME | ZONE
                }
                FieldKind::Date
                    if self.label.is_some() || self.mask & (MONTH | DAY) == MONTH | DAY =>
                {
                    if text.starts_with(|c: char| c.is_ascii_digit()) || self.label.is_some() {
                        if self.label.is_some_and(|label| label != Label::Time) {
                            return Err(Fault::BadFormat);
                        }
                        self.label = None;
                        self.time_and_zone(text, self.mask)?
                    } else {
                        self.named_zone(text)?
                    }
                }
                FieldKind::Date => self.decode_date(text)?,
                FieldKind::Time => {
                    if self.label.is_some_and(|label| label != Label::Time) {
                        return Err(Fault::BadFormat);
                    }
                    self.label = None;
                    self.decode_time(text)?;
                    if time_overflows(self.hour, self.minute, self.second, self.micros) {
                        return Err(Fault::FieldOverflow);
                    }
                    TIME
                }
                FieldKind::Zone => {
                    self.zone = Zone::Offset(zone_offset(text)?);
                    ZONE
                }
                FieldKind::Number => {
                    if let Some(label) = self.label.take() {
                        self.value = Value::Fields;
                        self.labelled(label, text, self.mask | DATE)?
                    } else {
                        let point = text.find('.');
                        if point.is_some() && self.mask & DATE == 0 {
                            self.decode_date(text)?
                        } else if point.is_some_and(|point| point > 2)
                            || (text.len() >= 6 && (self.mask & DATE == 0 || self.mask & TIME == 0))
                        {
                            self.number_field(text, self.mask)?
                        } else {
                            self.number(text, self.text_month, self.mask)?
                        }
                    }
                }
                FieldKind::Word | FieldKind::Special => match self.word(field)? {
                    Some(word) => self.date_word(word, fields.get(index + 1))?,
                    None => continue,
                },
            };
            if found & self.mask != 0 {
                return Err(Fault::BadFormat);
            }
            self.mask |= found;
            self.check_dst_modifier()?;
        }
        let modern = !self.has_labels();
        if modern && self.label.is_some() {
            return Err(Fault::BadFormat);
        }
        // Before 16 `epoch` and `infinity` get these checks too.
        if !modern || self.value == Value::Fields {
            self.validate_date()?;
            self.apply_am_pm()?;
        }
        if self.value == Value::Fields {
            if self.mask & DATE != DATE {
                return Err(Fault::BadFormat);
            }
            if self.mask & DST_MODIFIER != 0 && (self.zone == Zone::Named || self.mask & ZONE == 0)
            {
                return Err(Fault::BadFormat);
            }
        }
        Ok(())
    }

    /// `DecodeTimeOnly`.
    fn time_only(&mut self, fields: &[Field]) -> Decoded {
        let last = fields.last().map(|field| field.kind);
        // PostgreSQL changes the kind of the last field to a time zone or a
        // time after it read it, and by then no field asks for it.
        let several = fields.len() >= 2;
        for (index, field) in fields.iter().enumerate() {
            let text = field.text.as_str();
            let found = match field.kind {
                FieldKind::Date
                    if index == 0
                        && several
                        && (last == Some(FieldKind::Date) || fields[1].kind == FieldKind::Time) =>
                {
                    self.decode_date(text)?
                }
                FieldKind::Date => {
                    if text.starts_with(|c: char| c.is_ascii_digit()) {
                        self.time_and_zone(text, self.mask | DATE)?
                    } else {
                        self.named_zone(text)?
                    }
                }
                FieldKind::Time => {
                    if !self.has_labels() {
                        if self.label.is_some_and(|label| label != Label::Time) {
                            return Err(Fault::BadFormat);
                        }
                        self.label = None;
                    }
                    self.decode_time(text)?;
                    TIME
                }
                FieldKind::Zone => {
                    self.zone = Zone::Offset(zone_offset(text)?);
                    ZONE
                }
                FieldKind::Number => {
                    if let Some(label) = self.label.take() {
                        self.labelled(label, text, self.mask | DATE)?
                    } else if let Some(point) = text.find('.') {
                        if index == 0 && several && last == Some(FieldKind::Date) {
                            self.decode_date(text)?
                        } else if point > 2 {
                            self.number_field(text, self.mask | DATE)?
                        } else {
                            return Err(Fault::BadFormat);
                        }
                    } else if text.len() > 4 {
                        self.number_field(text, self.mask | DATE)?
                    } else {
                        self.number(text, false, self.mask | DATE)?
                    }
                }
                FieldKind::Word | FieldKind::Special => match self.word(field)? {
                    Some(word) => self.time_word(word, fields.get(index + 1))?,
                    None => continue,
                },
            };
            if found & self.mask != 0 {
                return Err(Fault::BadFormat);
            }
            self.mask |= found;
            self.check_dst_modifier()?;
        }
        if !self.has_labels() && self.label.is_some() {
            return Err(Fault::BadFormat);
        }
        self.validate_date()?;
        self.apply_am_pm()?;
        if time_overflows(self.hour, self.minute, self.second, self.micros) {
            return Err(Fault::FieldOverflow);
        }
        if self.mask & TIME != TIME {
            return Err(Fault::BadFormat);
        }
        let partial_date = self.mask & DATE != 0 && self.mask & DATE != DATE;
        if self.zone == Zone::Named {
            if self.mask & DST_MODIFIER != 0 {
                return Err(Fault::BadFormat);
            }
            // Without a date it needs a zone that never changed its offset.
            if self.mask & DATE != DATE {
                return Err(Fault::NotSure);
            }
        }
        if self.zone == Zone::Abbreviation && partial_date {
            return Err(Fault::NotSure);
        }
        if self.mask & ZONE == 0 && (self.mask & DST_MODIFIER != 0 || partial_date) {
            return Err(Fault::BadFormat);
        }
        Ok(())
    }

    /// Whether `dst` can follow an abbreviation depends on its zone.
    fn check_dst_modifier(&self) -> Decoded {
        if self.mask & DST_MODIFIER != 0 && self.zone == Zone::Abbreviation {
            Err(Fault::NotSure)
        } else {
            Ok(())
        }
    }

    /// The meaning of a word. `None` stands for a word without a meaning, such
    /// as `at`.
    fn word(&self, field: &Field) -> Decoded<Option<WordMeaning>> {
        let zone = if field.kind == FieldKind::Word {
            zones::word(&field.text)
        } else {
            ZoneName::Unknown
        };
        if zone == ZoneName::Abbreviation {
            return Ok(Some(WordMeaning::Abbreviation));
        }
        match date_word(&field.text, self.version) {
            Some(DateWord::Ignored) => Ok(None),
            Some(word) => Ok(Some(WordMeaning::Date(word))),
            None => match zone {
                ZoneName::Zone => Ok(Some(WordMeaning::Zone)),
                ZoneName::Maybe => Err(Fault::NotSure),
                ZoneName::Abbreviation | ZoneName::Unknown => Err(Fault::BadFormat),
            },
        }
    }

    /// A word of `DecodeDateTime`. It gives the bits of its fields.
    fn date_word(&mut self, word: WordMeaning, next: Option<&Field>) -> Decoded<u32> {
        Ok(match word {
            WordMeaning::Date(DateWord::Reserved(Reserved::Now)) => {
                self.set_current_date();
                self.set_current_time();
                self.zone = Zone::Session;
                self.value = Value::Fields;
                DATE | TIME | ZONE
            }
            WordMeaning::Date(DateWord::Reserved(Reserved::SomeDay)) => {
                self.set_current_date();
                self.value = Value::Fields;
                DATE
            }
            WordMeaning::Date(DateWord::Reserved(Reserved::AllBalls)) => {
                self.set_midnight();
                self.value = Value::Fields;
                TIME | ZONE
            }
            WordMeaning::Date(DateWord::Reserved(
                reserved @ (Reserved::Epoch | Reserved::Late | Reserved::Early),
            )) => {
                self.value = match reserved {
                    Reserved::Epoch => Value::Epoch,
                    Reserved::Early => Value::Early,
                    _ => Value::Late,
                };
                if self.has_labels() {
                    RESERVED
                } else {
                    DATE | TIME | ZONE
                }
            }
            WordMeaning::Date(DateWord::Month(month)) => {
                let is_day = self.mask & MONTH != 0
                    && !self.text_month
                    && self.mask & DAY == 0
                    && (1..=31).contains(&self.month);
                if is_day {
                    self.day = self.month;
                }
                self.text_month = true;
                self.month = month;
                if is_day { DAY } else { MONTH }
            }
            WordMeaning::Date(DateWord::DayOfWeek) => DAY_OF_WEEK,
            WordMeaning::Date(DateWord::IsoTime) => {
                if self.mask & DATE != DATE {
                    return Err(Fault::BadFormat);
                }
                self.iso_time(next)?
            }
            other => self.common_word(other)?,
        })
    }

    /// A word of `DecodeTimeOnly`.
    fn time_word(&mut self, word: WordMeaning, next: Option<&Field>) -> Decoded<u32> {
        Ok(match word {
            WordMeaning::Date(DateWord::Reserved(Reserved::Now)) => {
                self.set_current_time();
                TIME
            }
            WordMeaning::Date(DateWord::Reserved(Reserved::AllBalls)) => {
                self.set_midnight();
                TIME | ZONE
            }
            WordMeaning::Date(DateWord::Reserved(_) | DateWord::Month(_) | DateWord::DayOfWeek) => {
                return Err(Fault::BadFormat);
            }
            WordMeaning::Date(DateWord::IsoTime) => self.iso_time(next)?,
            other => self.common_word(other)?,
        })
    }

    /// The words that a date and a time read in the same way.
    fn common_word(&mut self, word: WordMeaning) -> Decoded<u32> {
        Ok(match word {
            WordMeaning::Abbreviation => {
                self.zone = Zone::Abbreviation;
                ZONE
            }
            WordMeaning::Zone => {
                self.zone = Zone::Named;
                ZONE
            }
            WordMeaning::Date(DateWord::DstModifier) => {
                if let Zone::Offset(offset) = self.zone {
                    self.zone = Zone::Offset(offset + 3600);
                }
                DST_MODIFIER | DST_ZONE
            }
            WordMeaning::Date(DateWord::AmPm { pm }) => {
                self.pm = Some(pm);
                AM_PM
            }
            WordMeaning::Date(DateWord::Era { bc }) => {
                self.bc = bc;
                ERA
            }
            WordMeaning::Date(DateWord::Label(label)) => {
                self.set_label(label)?;
                0
            }
            WordMeaning::Date(
                DateWord::Reserved(_)
                | DateWord::Month(_)
                | DateWord::DayOfWeek
                | DateWord::Ignored
                | DateWord::IsoTime,
            ) => return Err(Fault::BadFormat),
        })
    }

    fn set_label(&mut self, label: Label) -> Decoded {
        if !self.has_labels() && self.label.is_some() {
            return Err(Fault::BadFormat);
        }
        self.label = Some(label);
        Ok(())
    }

    /// `t`: the next field is a time.
    fn iso_time(&mut self, next: Option<&Field>) -> Decoded<u32> {
        let time = |field: &Field| {
            matches!(
                field.kind,
                FieldKind::Number | FieldKind::Time | FieldKind::Date
            )
        };
        if self.has_labels() && !next.is_some_and(time) {
            return Err(Fault::BadFormat);
        }
        self.set_label(Label::Time)?;
        Ok(0)
    }

    /// A date that every calendar has, in place of the current one.
    fn set_current_date(&mut self) {
        (self.year, self.month, self.day) = (2025, 1, 1);
        self.current = true;
    }

    fn set_current_time(&mut self) {
        self.set_midnight();
        self.zone = Zone::Session;
        self.current = true;
    }

    fn set_midnight(&mut self) {
        (self.hour, self.minute, self.second, self.micros) = (0, 0, 0, 0);
        self.zone = Zone::Offset(0);
    }

    /// A field such as `America/New_York`.
    fn named_zone(&mut self, name: &str) -> Decoded<u32> {
        if zones::name(name) != ZoneName::Zone {
            return Err(Fault::NotSure);
        }
        self.zone = Zone::Named;
        Ok(ZONE)
    }

    /// A field such as `040506-08`.
    fn time_and_zone(&mut self, text: &str, mask: u32) -> Decoded<u32> {
        if self.mask & TIME == TIME {
            return Err(Fault::BadFormat);
        }
        let Some(at) = text.find('-') else {
            return Err(Fault::BadFormat);
        };
        self.zone = Zone::Offset(zone_offset(&text[at..])?);
        Ok(self.number_field(&text[..at], mask)? | ZONE)
    }

    /// A number after a label. `mask` is for the time after `t`.
    fn labelled(&mut self, label: Label, text: &str, mask: u32) -> Decoded<u32> {
        let (value, rest) = strtoint(text);
        let Some(value) = value else {
            return Err(Fault::FieldOverflow);
        };
        let has_fraction = rest.starts_with('.');
        if !has_fraction && !rest.is_empty() {
            return Err(Fault::BadFormat);
        }
        match label {
            Label::Julian => {
                if value < 0 {
                    return Err(Fault::FieldOverflow);
                }
                self.set_julian_day(value);
                if !has_fraction {
                    return Ok(DATE);
                }
                self.set_time_of_day(fraction(rest, self.version)?);
                Ok(DATE | TIME)
            }
            Label::Time => {
                let found = self.number_field(text, mask)?;
                if found == TIME {
                    Ok(TIME)
                } else {
                    Err(Fault::BadFormat)
                }
            }
            _ if !self.has_labels() => Err(Fault::BadFormat),
            Label::Second => {
                self.second = value;
                if has_fraction {
                    self.micros = micros(fraction(rest, self.version)?);
                    Ok(ALL_SECONDS)
                } else {
                    Ok(SECOND)
                }
            }
            _ if has_fraction => Err(Fault::BadFormat),
            Label::Year => {
                self.year = value;
                Ok(YEAR)
            }
            Label::Month if self.mask & MONTH != 0 && self.mask & HOUR != 0 => {
                self.minute = value;
                Ok(MINUTE)
            }
            Label::Month => {
                self.month = value;
                Ok(MONTH)
            }
            Label::Day => {
                self.day = value;
                Ok(DAY)
            }
            Label::Hour => {
                self.hour = value;
                Ok(HOUR)
            }
            Label::Minute => {
                self.minute = value;
                Ok(MINUTE)
            }
            Label::Other => Err(Fault::BadFormat),
        }
    }

    /// `dt2time` of a fraction of a day.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "the fraction is below 1"
    )]
    fn set_time_of_day(&mut self, fraction: f64) {
        let time = (fraction * MICROS_PER_DAY as f64) as i64;
        self.hour = (time / MICROS_PER_HOUR) as i32;
        self.minute = (time / MICROS_PER_MINUTE % 60) as i32;
        self.second = (time / MICROS_PER_SECOND % 60) as i32;
        self.micros = time % MICROS_PER_SECOND;
    }

    /// `DecodeDate`: a date with delimiters.
    fn decode_date(&mut self, text: &str) -> Decoded<u32> {
        let mut rest = text;
        let mut parts = Vec::new();
        while !rest.is_empty() && parts.len() < 25 {
            rest = rest.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
            let Some(first) = rest.chars().next() else {
                return Err(Fault::BadFormat);
            };
            let end = rest
                .find(|c: char| {
                    if first.is_ascii_digit() {
                        !c.is_ascii_digit()
                    } else {
                        !c.is_ascii_alphabetic()
                    }
                })
                .unwrap_or(rest.len());
            parts.push(&rest[..end]);
            // The next character goes away, whatever it is.
            rest = rest.get(end + 1..).unwrap_or("");
        }

        let mut mask = self.mask;
        let mut text_month = false;
        let is_word = |part: &str| part.starts_with(|c: char| c.is_ascii_alphabetic());
        for part in parts.iter().filter(|part| is_word(part)) {
            match date_word(part, self.version) {
                Some(DateWord::Ignored) => {}
                Some(DateWord::Month(month)) => {
                    self.month = month;
                    text_month = true;
                    if mask & MONTH != 0 {
                        return Err(Fault::BadFormat);
                    }
                    mask |= MONTH;
                }
                _ => return Err(Fault::BadFormat),
            }
        }
        for part in &parts {
            if matches!(date_word(part, self.version), Some(DateWord::Month(_))) {
                continue;
            }
            let micros = self.micros;
            let found = self.number(part, text_month, mask)?;
            self.micros = micros;
            if found & mask != 0 {
                return Err(Fault::BadFormat);
            }
            mask |= found;
        }
        if mask & !(DAY_OF_YEAR | ZONE) != DATE {
            return Err(Fault::BadFormat);
        }
        Ok(mask & !self.mask)
    }

    /// `DecodeTime`: a time with delimiters.
    fn decode_time(&mut self, text: &str) -> Decoded {
        let time = ClockTime::parse(text, false, self.version)?;
        self.hour = i32::try_from(time.hour).map_err(|_| Fault::FieldOverflow)?;
        self.minute = time.minute;
        self.second = time.second;
        self.micros = time.micros;
        Ok(())
    }

    /// `DecodeNumber`: a number that is one field of a date.
    fn number(&mut self, text: &str, text_month: bool, mask: u32) -> Decoded<u32> {
        let (value, rest) = strtoint(text);
        let Some(value) = value else {
            return Err(Fault::FieldOverflow);
        };
        if rest.len() == text.len() {
            return Err(Fault::BadFormat);
        }
        if rest.starts_with('.') {
            if text.len() - rest.len() > 2 {
                return self.number_field(text, mask | DATE);
            }
            self.micros = micros(fraction(rest, self.version)?);
        } else if !rest.is_empty() {
            return Err(Fault::BadFormat);
        }
        if text.len() == 3 && mask & DATE == YEAR && (1..=366).contains(&value) {
            self.day_of_year = value;
            return Ok(DAY_OF_YEAR | MONTH | DAY);
        }
        let year_first = text.len() >= 3 || self.order == DateOrder::Ymd;
        let date = mask & DATE;
        let found = if date == 0 {
            match self.order {
                _ if year_first => YEAR,
                DateOrder::Dmy => DAY,
                DateOrder::Mdy | DateOrder::Ymd => MONTH,
            }
        } else if date == YEAR || date == DAY {
            MONTH
        } else if date == MONTH {
            if text_month && year_first { YEAR } else { DAY }
        } else if date == YEAR | MONTH {
            if text_month && text.len() >= 3 && self.short_year {
                // The first number was the day.
                self.day = self.year;
                self.year = value;
                self.short_year = false;
                return Ok(DAY);
            }
            DAY
        } else if date == MONTH | DAY {
            YEAR
        } else if date == DATE {
            return self.number_field(text, mask);
        } else {
            return Err(Fault::BadFormat);
        };
        match found {
            YEAR => {
                self.year = value;
                self.short_year = text.len() <= 2;
            }
            MONTH => self.month = value,
            _ => self.day = value,
        }
        Ok(found)
    }

    /// `DecodeNumberField`: a date or a time without delimiters.
    fn number_field(&mut self, text: &str, mask: u32) -> Decoded<u32> {
        let modern = self.version >= TargetVersion::Pg18;
        if modern
            && !text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
        {
            return Err(Fault::BadFormat);
        }
        let mut digits = text;
        if let Some(point) = text.find('.') {
            self.micros = micros(if modern {
                fraction(&text[point..], self.version)?
            } else {
                strtod_fraction(&text[point..])?.0
            });
            digits = &text[..point];
        } else if mask & DATE != DATE && text.len() >= 6 {
            let end = text.len();
            self.day = atoi(&text[end - 2..]);
            self.month = atoi(&text[end - 4..end - 2]);
            self.year = atoi(&text[..end - 4]);
            if end == 6 {
                self.short_year = true;
            }
            return Ok(DATE);
        }
        if mask & TIME != TIME && matches!(digits.len(), 4 | 6) {
            self.hour = atoi(&digits[..2]);
            self.minute = atoi(&digits[2..4]);
            self.second = atoi(&digits[4..]);
            return Ok(TIME);
        }
        Err(Fault::BadFormat)
    }

    /// `ValidateDate`.
    fn validate_date(&mut self) -> Decoded {
        if self.bc && self.current {
            return Err(Fault::NotSure);
        }
        if self.mask & YEAR != 0 && !self.julian {
            if self.bc {
                if self.year <= 0 {
                    return Err(Fault::FieldOverflow);
                }
                self.year = -(self.year - 1);
            } else if self.short_year {
                match self.year {
                    ..0 => return Err(Fault::FieldOverflow),
                    0..70 => self.year += 2000,
                    70..100 => self.year += 1900,
                    _ => {}
                }
            } else if self.year <= 0 {
                return Err(Fault::FieldOverflow);
            }
        }
        if self.mask & DAY_OF_YEAR != 0 {
            let first = julian_day(self.year, 1, 1);
            (self.year, self.month, self.day) =
                date_of(first.wrapping_add(self.day_of_year).wrapping_sub(1));
        }
        if self.mask & MONTH != 0 && !(1..=12).contains(&self.month) {
            return Err(Fault::MonthDayOverflow);
        }
        if self.mask & DAY != 0 && !(1..=31).contains(&self.day) {
            return Err(Fault::MonthDayOverflow);
        }
        if self.mask & DATE == DATE {
            let days = match self.month {
                2 if is_leap(self.year) => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            if self.day > days {
                return Err(Fault::FieldOverflow);
            }
        }
        Ok(())
    }

    fn apply_am_pm(&mut self) -> Decoded {
        let Some(pm) = self.pm else {
            return Ok(());
        };
        if self.current {
            return Err(Fault::NotSure);
        }
        if self.hour > 12 {
            return Err(Fault::FieldOverflow);
        }
        if !pm && self.hour == 12 {
            self.hour = 0;
        } else if pm && self.hour != 12 {
            self.hour += 12;
        }
        Ok(())
    }
}

/// What a word of a date or a time is.
#[derive(Clone, Copy, Debug)]
enum WordMeaning {
    /// An abbreviation of a time zone.
    Abbreviation,
    /// The name of a time zone.
    Zone,
    Date(DateWord),
}

/// `DecodeTimeCommon`: the parts of `04:05:06.789`.
struct ClockTime {
    hour: i64,
    minute: i32,
    second: i32,
    micros: i64,
}

impl ClockTime {
    /// With `minute_to_second`, two numbers are minutes and seconds.
    fn parse(text: &str, minute_to_second: bool, version: TargetVersion) -> Decoded<Self> {
        let (hour, rest) = strtol(text);
        let hour = hour.ok_or(Fault::FieldOverflow)?;
        if version < TargetVersion::Pg15 && i32::try_from(hour).is_err() {
            return Err(Fault::FieldOverflow);
        }
        let rest = rest.strip_prefix(':').ok_or(Fault::BadFormat)?;
        let (minute, rest) = strtoint(rest);
        let mut time = Self {
            hour,
            minute: minute.ok_or(Fault::FieldOverflow)?,
            second: 0,
            micros: 0,
        };
        if rest.is_empty() {
            if minute_to_second {
                time.shift()?;
            }
        } else if rest.starts_with('.') {
            time.micros = micros(fraction(rest, version)?);
            time.shift()?;
        } else {
            let rest = rest.strip_prefix(':').ok_or(Fault::BadFormat)?;
            let (second, rest) = strtoint(rest);
            time.second = second.ok_or(Fault::FieldOverflow)?;
            if rest.starts_with('.') {
                time.micros = micros(fraction(rest, version)?);
            } else if !rest.is_empty() {
                return Err(Fault::BadFormat);
            }
        }
        if time.hour < 0
            || !(0..60).contains(&time.minute)
            || !(0..=60).contains(&time.second)
            || !(0..=MICROS_PER_SECOND).contains(&time.micros)
        {
            return Err(Fault::FieldOverflow);
        }
        Ok(time)
    }

    /// The hours are minutes, and the minutes are seconds.
    fn shift(&mut self) -> Decoded {
        self.second = self.minute;
        self.minute = i32::try_from(self.hour).map_err(|_| Fault::FieldOverflow)?;
        self.hour = 0;
        Ok(())
    }
}

/// The unit of a number in an `interval`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Microsecond,
    Millisecond,
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
    Decade,
    Century,
    Millennium,
    /// A unit that no number can have.
    Other,
}

/// What a word of an `interval` means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IntervalWord {
    Unit(Unit),
    Ago,
}

/// `DecodeUnits`: look a word up in `deltatktbl`. PostgreSQL compares only
/// 10 letters.
fn interval_word(word: &str) -> Option<IntervalWord> {
    let unit = match word.get(..10).unwrap_or(word) {
        "ago" => return Some(IntervalWord::Ago),
        "us" | "usec" | "usecond" | "useconds" | "usecs" | "microsecon" => Unit::Microsecond,
        "ms" | "msec" | "msecond" | "mseconds" | "msecs" | "millisecon" => Unit::Millisecond,
        "s" | "sec" | "second" | "seconds" | "secs" => Unit::Second,
        "m" | "min" | "mins" | "minute" | "minutes" => Unit::Minute,
        "h" | "hour" | "hours" | "hr" | "hrs" => Unit::Hour,
        "d" | "day" | "days" => Unit::Day,
        "w" | "week" | "weeks" => Unit::Week,
        "mon" | "mons" | "month" | "months" => Unit::Month,
        "y" | "year" | "years" | "yr" | "yrs" => Unit::Year,
        "dec" | "decade" | "decades" | "decs" => Unit::Decade,
        "c" | "cent" | "centuries" | "century" => Unit::Century,
        "mil" | "millennia" | "millennium" | "mils" => Unit::Millennium,
        "qtr" | "quarter" | "timezone" => Unit::Other,
        _ => return None,
    };
    Some(IntervalWord::Unit(unit))
}

/// The fields of an `interval` with a typmod: `INTERVAL_RANGE` and the bits of
/// `INTERVAL_MASK`.
mod range {
    pub(super) const MONTH: i32 = 1 << 1;
    pub(super) const YEAR: i32 = 1 << 2;
    pub(super) const DAY: i32 = 1 << 3;
    pub(super) const HOUR: i32 = 1 << 10;
    pub(super) const MINUTE: i32 = 1 << 11;
    pub(super) const SECOND: i32 = 1 << 12;
    pub(super) const FULL: i32 = 0x7FFF;
}

/// `interval_in`. With `sql_standard`, `IntervalStyle` is `sql_standard`.
fn interval_in(text: &str, typmod: Typmod, sql_standard: bool, version: TargetVersion) -> Decoded {
    let (range, precision) = if typmod >= 0 {
        ((typmod >> 16) & range::FULL, typmod & 0xFFFF)
    } else {
        (range::FULL, 0xFFFF)
    };
    let decoded =
        split(text, 256).and_then(|fields| decode_interval(&fields, range, sql_standard, version));
    let value = match decoded {
        Err(Fault::BadFormat) => decode_iso_interval(text, version)?,
        other => other?,
    };
    let Some(value) = value else {
        return Ok(());
    };
    let months = i64::from(value.years) * 12 + i64::from(value.months);
    let limit = i64::from(i32::MAX);
    if version < TargetVersion::Pg15 && (limit - 10..=limit + 10).contains(&months.abs()) {
        // Before 15 a fraction of a year is not rounded to months.
        return Err(Fault::NotSure);
    }
    if i32::try_from(months).is_err() {
        return Err(Fault::ValueOverflow);
    }
    // The precision rounds the time.
    if precision != 0xFFFF
        && value
            .micros
            .checked_abs()
            .and_then(|micros| micros.checked_add(MICROS_PER_SECOND))
            .is_none()
    {
        return Err(Fault::NotSure);
    }
    Ok(())
}

/// `struct pg_itm_in`.
struct IntervalValue {
    years: i32,
    months: i32,
    days: i32,
    micros: i64,
    version: TargetVersion,
}

impl IntervalValue {
    fn new(version: TargetVersion) -> Self {
        Self {
            years: 0,
            months: 0,
            days: 0,
            micros: 0,
            version,
        }
    }

    /// PostgreSQL 14 did not look for an overflow of a field.
    fn overflow(&self) -> Fault {
        if self.version < TargetVersion::Pg15 {
            Fault::NotSure
        } else {
            Fault::FieldOverflow
        }
    }

    /// `AdjustFractMicroseconds`.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "the fraction is below 1"
    )]
    fn add_part_of_micros(&mut self, fraction: f64, scale: i64) -> Option<()> {
        let scaled = fraction * scale as f64;
        let mut whole = scaled as i64;
        let left = scaled - whole as f64;
        if left > 0.5 {
            whole += 1;
        } else if left < -0.5 {
            whole -= 1;
        }
        self.micros = self.micros.checked_add(whole)?;
        Some(())
    }

    /// `AdjustMicroseconds`.
    fn add_micros(&mut self, value: i64, fraction: f64, scale: i64) -> Option<()> {
        self.micros = self.micros.checked_add(value.checked_mul(scale)?)?;
        self.add_part_of_micros(fraction, scale)
    }

    /// `AdjustDays`.
    fn add_days(&mut self, value: i64, scale: i32) -> Option<()> {
        let days = i32::try_from(value).ok()?.checked_mul(scale)?;
        self.days = self.days.checked_add(days)?;
        Some(())
    }

    /// `AdjustFractDays`.
    #[expect(clippy::cast_possible_truncation, reason = "the fraction is below 1")]
    fn add_part_of_days(&mut self, fraction: f64, scale: i32) -> Option<()> {
        let scaled = fraction * f64::from(scale);
        let days = scaled as i32;
        self.days = self.days.checked_add(days)?;
        self.add_part_of_micros(scaled - f64::from(days), MICROS_PER_DAY)
    }

    /// `AdjustMonths` and `AdjustFractDays`.
    fn add_months(&mut self, value: i64, fraction: f64) -> Option<()> {
        self.months = self.months.checked_add(i32::try_from(value).ok()?)?;
        self.add_part_of_days(fraction, 30)
    }

    /// `AdjustYears` and `AdjustFractYears`.
    #[expect(clippy::cast_possible_truncation, reason = "the fraction is below 1")]
    fn add_years(&mut self, value: i64, fraction: f64, scale: i32) -> Option<()> {
        let years = i32::try_from(value).ok()?.checked_mul(scale)?;
        self.years = self.years.checked_add(years)?;
        let months = (fraction * f64::from(scale) * 12.0).round_ties_even() as i32;
        self.months = self.months.checked_add(months)?;
        Some(())
    }

    /// Add a number with its unit. It gives the bits of its fields.
    fn add(&mut self, value: i64, fraction: f64, unit: Unit) -> Decoded<u32> {
        let (added, found) = match unit {
            Unit::Microsecond => (self.add_micros(value, fraction, 1), MICROSECOND),
            Unit::Millisecond => (self.add_micros(value, fraction, 1000), MILLISECOND),
            Unit::Second => (
                self.add_micros(value, fraction, MICROS_PER_SECOND),
                if fraction == 0.0 { SECOND } else { ALL_SECONDS },
            ),
            Unit::Minute => (self.add_micros(value, fraction, MICROS_PER_MINUTE), MINUTE),
            Unit::Hour => (self.add_micros(value, fraction, MICROS_PER_HOUR), HOUR),
            Unit::Day => (
                self.add_days(value, 1)
                    .and_then(|()| self.add_part_of_micros(fraction, MICROS_PER_DAY)),
                DAY,
            ),
            Unit::Week => (
                self.add_days(value, 7)
                    .and_then(|()| self.add_part_of_days(fraction, 7)),
                WEEK,
            ),
            Unit::Month => (self.add_months(value, fraction), MONTH),
            Unit::Year => (self.add_years(value, fraction, 1), YEAR),
            Unit::Decade => (self.add_years(value, fraction, 10), DECADE),
            Unit::Century => (self.add_years(value, fraction, 100), CENTURY),
            Unit::Millennium => (self.add_years(value, fraction, 1000), MILLENNIUM),
            Unit::Other => return Err(Fault::BadFormat),
        };
        match added {
            Some(()) => Ok(found),
            None => Err(self.overflow()),
        }
    }

    /// `DecodeTimeForInterval`.
    fn set_time(&mut self, text: &str, range: i32) -> Decoded {
        let minute_to_second = range == range::MINUTE | range::SECOND;
        let time = ClockTime::parse(text, minute_to_second, self.version)?;
        let mut micros = Some(time.micros);
        for (value, scale) in [
            (time.hour, MICROS_PER_HOUR),
            (i64::from(time.minute), MICROS_PER_MINUTE),
            (i64::from(time.second), MICROS_PER_SECOND),
        ] {
            micros = micros.and_then(|sum| sum.checked_add(value.checked_mul(scale)?));
        }
        self.micros = micros.ok_or(Fault::FieldOverflow)?;
        Ok(())
    }

    /// `ago`.
    fn negate(&mut self) -> Decoded {
        let negated = (|| {
            Some(Self {
                years: self.years.checked_neg()?,
                months: self.months.checked_neg()?,
                days: self.days.checked_neg()?,
                micros: self.micros.checked_neg()?,
                version: self.version,
            })
        })();
        *self = negated.ok_or(self.overflow())?;
        Ok(())
    }
}

/// The unit of the last number, from the typmod.
fn default_unit(range: i32) -> Unit {
    use range::{DAY, HOUR, MINUTE, MONTH, YEAR};
    if range == YEAR {
        Unit::Year
    } else if range == MONTH || range == YEAR | MONTH {
        Unit::Month
    } else if range == DAY {
        Unit::Day
    } else if range == HOUR || range == DAY | HOUR {
        Unit::Hour
    } else if range == MINUTE || range == HOUR | MINUTE || range == DAY | HOUR | MINUTE {
        Unit::Minute
    } else {
        Unit::Second
    }
}

/// `DecodeInterval`. `None` stands for an infinite interval.
fn decode_interval(
    fields: &[Field],
    range: i32,
    sql_standard: bool,
    version: TargetVersion,
) -> Decoded<Option<IntervalValue>> {
    let modern = version >= TargetVersion::Pg17;
    let signed = |field: &Field| field.text.starts_with(['-', '+']);
    let force_negative = sql_standard
        && fields
            .split_first()
            .is_some_and(|(first, rest)| first.text.starts_with('-') && !rest.iter().any(signed));
    let mut value = IntervalValue::new(version);
    let mut mask = 0;
    let mut unit = None;
    // A unit that waits for its number.
    let mut waiting = false;
    let mut before = false;
    let mut infinite = false;

    for (index, field) in fields.iter().enumerate().rev() {
        let text = field.text.as_str();
        let is_last = index == fields.len() - 1;
        let found = match field.kind {
            FieldKind::Time => {
                value.set_time(text, range)?;
                if force_negative {
                    value.micros = -value.micros.abs();
                }
                unit = Some(Unit::Day);
                waiting = false;
                TIME
            }
            FieldKind::Zone if text.contains(':') && signed_time(&mut value, text, range)? => {
                if force_negative {
                    value.micros = -value.micros.abs();
                }
                unit = Some(Unit::Day);
                waiting = false;
                TIME
            }
            FieldKind::Zone | FieldKind::Date | FieldKind::Number => {
                let of = unit.unwrap_or_else(|| default_unit(range));
                let (of, mut number, mut part) = interval_number(text, of, version)?;
                if force_negative {
                    number = -number.checked_abs().ok_or(Fault::NotSure)?;
                    part = -part.abs();
                }
                let found = value.add(number, part, of)?;
                unit = Some(if of == Unit::Hour { Unit::Day } else { of });
                waiting = false;
                found
            }
            FieldKind::Word | FieldKind::Special => {
                if modern && waiting {
                    return Err(Fault::BadFormat);
                }
                match interval_word(text) {
                    Some(IntervalWord::Unit(of)) => {
                        unit = Some(of);
                        waiting = true;
                        0
                    }
                    Some(IntervalWord::Ago) => {
                        if modern && !is_last {
                            return Err(Fault::BadFormat);
                        }
                        before = true;
                        // A number after it has no unit.
                        unit = Some(Unit::Other);
                        0
                    }
                    None if !modern => return Err(Fault::BadFormat),
                    None => match date_word(text, version) {
                        Some(DateWord::Ignored) => {
                            // The next number gets the unit of the typmod.
                            unit = None;
                            continue;
                        }
                        Some(DateWord::Label(label)) => {
                            // `interval_word` has every other label with a unit.
                            unit = Some(if label == Label::Minute {
                                Unit::Minute
                            } else {
                                Unit::Other
                            });
                            waiting = true;
                            0
                        }
                        Some(DateWord::Reserved(Reserved::Late | Reserved::Early)) if is_last => {
                            infinite = true;
                            // The type of the word, which is no unit.
                            unit = Some(Unit::Other);
                            DATE | TIME
                        }
                        _ => return Err(Fault::BadFormat),
                    },
                }
            }
        };
        if found & mask != 0 {
            return Err(Fault::BadFormat);
        }
        mask |= found;
    }
    if mask == 0 || (modern && waiting) {
        return Err(Fault::BadFormat);
    }
    if before {
        value.negate()?;
    }
    Ok((!infinite).then_some(value))
}

/// A signed time such as `-04:05`. It answers `false` when the text is no time,
/// and then the text is read as a number.
fn signed_time(value: &mut IntervalValue, text: &str, range: i32) -> Decoded<bool> {
    let micros = value.micros;
    match value.set_time(&text[1..], range) {
        Ok(()) => {
            if text.starts_with('-') {
                value.micros = -value.micros;
            }
            Ok(true)
        }
        Err(Fault::NotSure) => Err(Fault::NotSure),
        Err(_) => {
            value.micros = micros;
            Ok(false)
        }
    }
}

/// A number of an interval, or years and months as in `1-2`. It gives the unit,
/// the whole part and the fraction.
fn interval_number(text: &str, unit: Unit, version: TargetVersion) -> Decoded<(Unit, i64, f64)> {
    let negative = text.starts_with('-');
    let (number, rest) = strtol(text);
    let number = number.ok_or(Fault::FieldOverflow)?;
    if version < TargetVersion::Pg15 && i32::try_from(number).is_err() {
        return Err(Fault::FieldOverflow);
    }
    if let Some(months) = rest.strip_prefix('-') {
        let (months, rest) = strtoint(months);
        let Some(months @ 0..12) = months else {
            return Err(Fault::FieldOverflow);
        };
        if !rest.is_empty() {
            return Err(Fault::BadFormat);
        }
        let months = i64::from(if negative { -months } else { months });
        let total = number
            .checked_mul(12)
            .and_then(|total| total.checked_add(months))
            .ok_or(Fault::FieldOverflow)?;
        if version < TargetVersion::Pg15 && i32::try_from(total).is_err() {
            return Err(Fault::FieldOverflow);
        }
        return Ok((Unit::Month, total, 0.0));
    }
    let mut part = 0.0;
    if rest.starts_with('.') {
        part = fraction(rest, version)?;
        if negative {
            part = -part;
        }
    } else if !rest.is_empty() {
        return Err(Fault::BadFormat);
    }
    Ok((unit, number, part))
}

/// The text of an interval such as `P1Y2M3DT4H5M6S`.
struct IsoReader<'t> {
    rest: &'t str,
    version: TargetVersion,
}

impl IsoReader<'_> {
    /// The next character. The end of the text is a zero byte, as in C.
    fn next(&mut self) -> u8 {
        let next = self.rest.bytes().next().unwrap_or(0);
        self.rest = self.rest.get(1..).unwrap_or("");
        next
    }

    /// `ParseISO8601Number`.
    #[expect(clippy::cast_possible_truncation, reason = "the range is checked")]
    fn number(&mut self) -> Decoded<(i64, f64)> {
        let text = self.rest;
        if !text.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') {
            return Err(Fault::BadFormat);
        }
        let old = self.version < TargetVersion::Pg15;
        let digits = text.strip_prefix('-').unwrap_or(text);
        let word = |word: &str| {
            digits
                .get(..word.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(word))
        };
        if word("inf") {
            return Err(Fault::FieldOverflow);
        }
        if word("nan") {
            return Err(if old {
                Fault::NotSure
            } else {
                Fault::FieldOverflow
            });
        }
        if word("0x") {
            return Err(Fault::NotSure);
        }
        let count = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
        let whole = count(digits);
        let mut end = whole;
        let mut has_digit = whole > 0;
        if digits[end..].starts_with('.') {
            let part = count(&digits[end + 1..]);
            has_digit |= part > 0;
            end += 1 + part;
        }
        if !has_digit {
            return Err(Fault::BadFormat);
        }
        let mantissa = &digits[..end];
        if digits[end..].starts_with(['e', 'E']) {
            let after = &digits[end + 1..];
            let sign = usize::from(after.starts_with(['+', '-']));
            let exponent = count(&after[sign..]);
            if exponent > 0 {
                end += 1 + sign + exponent;
            }
        }
        let value = digits[..end].parse::<f64>().map_err(|_| Fault::NotSure)?;
        let is_zero = !mantissa.contains(|c: char| matches!(c, '1'..='9'));
        if value.is_infinite() || (value == 0.0 && !is_zero) {
            return Err(Fault::BadFormat);
        }
        if value.is_subnormal() {
            return Err(Fault::NotSure);
        }
        let value = if digits.len() < text.len() {
            -value
        } else {
            value
        };
        let (min, max) = if old {
            (f64::from(i32::MIN), f64::from(i32::MAX))
        } else {
            (-1.0e15, 1.0e15)
        };
        if value < min || value > max {
            return Err(Fault::FieldOverflow);
        }
        self.rest = &digits[end..];
        let whole = value.trunc();
        Ok((whole as i64, value - whole))
    }
}

/// `DecodeISO8601Interval`.
fn decode_iso_interval(text: &str, version: TargetVersion) -> Decoded<Option<IntervalValue>> {
    let Some(rest) = text.strip_prefix('P').filter(|rest| !rest.is_empty()) else {
        return Err(Fault::BadFormat);
    };
    let mut value = IntervalValue::new(version);
    let mut reader = IsoReader { rest, version };
    let mut in_date = true;
    let mut has_field = false;
    while !reader.rest.is_empty() {
        if let Some(rest) = reader.rest.strip_prefix('T') {
            reader.rest = rest;
            in_date = false;
            has_field = false;
            continue;
        }
        let start = reader.rest;
        let width = start
            .strip_prefix('-')
            .unwrap_or(start)
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        let (number, part) = reader.number()?;
        let end = reader.next();
        let unit = match (in_date, end) {
            (true, b'Y') => Unit::Year,
            (true, b'M') => Unit::Month,
            (true, b'W') => Unit::Week,
            (true, b'D') => Unit::Day,
            (false, b'H') => Unit::Hour,
            (false, b'M') => Unit::Minute,
            (false, b'S') => Unit::Second,
            // The basic format, such as `P00010203T040506`.
            (true, b'T' | 0) if width == 8 && !has_field => {
                value.add(number / 10_000, 0.0, Unit::Year)?;
                value.add(number / 100 % 100, 0.0, Unit::Month)?;
                value.add(number % 100, part, Unit::Day)?;
                if end == 0 {
                    return Ok(Some(value));
                }
                in_date = false;
                has_field = false;
                continue;
            }
            (false, 0) if width == 6 && !has_field => {
                value.add(number / 10_000, 0.0, Unit::Hour)?;
                value.add(number / 100 % 100, 0.0, Unit::Minute)?;
                value.add(number % 100, 0.0, Unit::Second)?;
                value.add(0, part, Unit::Microsecond)?;
                return Ok(Some(value));
            }
            // The extended format, such as `P0001-02-03T04:05:06`.
            (true, b'T' | b'-' | 0) | (false, b':' | 0) => {
                if has_field {
                    return Err(Fault::BadFormat);
                }
                let (delimiter, units) = if in_date {
                    (b'-', [Unit::Year, Unit::Month, Unit::Day])
                } else {
                    (b':', [Unit::Hour, Unit::Minute, Unit::Second])
                };
                value.add(number, part, units[0])?;
                let mut end = end;
                for unit in &units[1..] {
                    if end != delimiter {
                        break;
                    }
                    let (number, part) = reader.number()?;
                    value.add(number, part, *unit)?;
                    end = reader.next();
                    if *unit == units[2] && end == delimiter {
                        return Err(Fault::BadFormat);
                    }
                }
                match end {
                    0 => return Ok(Some(value)),
                    b'T' if in_date => {
                        in_date = false;
                        has_field = false;
                        continue;
                    }
                    _ => return Err(Fault::BadFormat),
                }
            }
            _ => return Err(Fault::BadFormat),
        };
        value.add(number, part, unit)?;
        has_field = true;
    }
    Ok(Some(value))
}
