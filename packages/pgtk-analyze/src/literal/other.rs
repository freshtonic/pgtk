//! The input functions of the bit strings, `bytea` and the types of the system.

use pgtk_sql::TargetVersion;

use super::LiteralError;
use super::builtin::{
    Checked, Context, INVALID_TEXT, OUT_OF_RANGE, Radix, Refusal, digit, fits_32_bits, invalid,
    is_space, oid_prefix, out_of_range, sign, skip_space, uint32_prefix, unsigned_prefix,
};
use crate::types::Typmod;

/// The character at the start of a text, for an error. The server only knows
/// the length of a longer one in UTF-8.
fn shown(context: &Context<'_>, text: &str) -> Checked<char> {
    let next = text.chars().next().expect("the text is not empty");
    if next.is_ascii() || context.is_utf8() {
        Ok(next)
    } else {
        Err(Refusal::NotSure)
    }
}

/// `bit_in` and `varbit_in`.
pub(super) fn bits(context: &Context<'_>, text: &str, typmod: Typmod, is_varying: bool) -> Checked {
    let (radix, digits) = match text.as_bytes().first() {
        Some(b'b' | b'B') => (2, &text[1..]),
        Some(b'x' | b'X') => (16, &text[1..]),
        _ => (2, text),
    };
    let length = if radix == 2 {
        digits.len()
    } else {
        // `VARBITMAXLEN`.
        if digits.len() > (0x7FFF_FFFF - 8 + 1) / 4 {
            return Err(Refusal::NotSure);
        }
        digits.len() * 4
    };
    if let Ok(limit @ 1..) = usize::try_from(typmod) {
        if is_varying && length > limit {
            return Err(LiteralError::new(
                "22001",
                format!("bit string too long for type bit varying({limit})"),
            )
            .into());
        }
        if !is_varying && length != limit {
            return Err(LiteralError::new(
                "22026",
                format!("bit string length {length} does not match type bit({limit})"),
            )
            .into());
        }
    }
    let Some(at) = digits.find(|c: char| c.to_digit(radix).is_none()) else {
        return Ok(());
    };
    let kind = if radix == 2 { "binary" } else { "hexadecimal" };
    Err(LiteralError::new(
        INVALID_TEXT,
        format!(
            "\"{}\" is not a valid {kind} digit",
            shown(context, &digits[at..])?
        ),
    )
    .into())
}

/// `byteain`.
pub(super) fn bytea(context: &Context<'_>, text: &str) -> Checked {
    let error = |message: String| Err(LiteralError::new("22023", message).into());
    if let Some(mut digits) = text.strip_prefix("\\x") {
        // `hex_decode_safe`. White space can only be between the bytes.
        loop {
            digits = digits.trim_start_matches([' ', '\n', '\t', '\r']);
            if digits.is_empty() {
                return Ok(());
            }
            for _ in 0..2 {
                if digits.is_empty() {
                    return error("invalid hexadecimal data: odd number of digits".to_owned());
                }
                if digit(digits.as_bytes().first(), 16).is_none() {
                    let digit = shown(context, digits)?;
                    return error(format!("invalid hexadecimal digit: \"{digit}\""));
                }
                digits = &digits[1..];
            }
        }
    }
    let mut rest = text.as_bytes();
    while let Some(at) = rest.iter().position(|byte| *byte == b'\\') {
        rest = match &rest[at + 1..] {
            [b'\\', rest @ ..] | [b'0'..=b'3', b'0'..=b'7', b'0'..=b'7', rest @ ..] => rest,
            _ => {
                return Err(
                    LiteralError::new(INVALID_TEXT, "invalid input syntax for type bytea").into(),
                );
            }
        };
    }
    Ok(())
}

/// `pg_lsn_in`.
pub(super) fn lsn(text: &str) -> Checked {
    let is_component = |digits: &str| {
        (1..=8).contains(&digits.len()) && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
    };
    match text.split_once('/') {
        Some((first, second)) if is_component(first) && is_component(second) => Ok(()),
        _ => Err(invalid("pg_lsn", text)),
    }
}

/// `tidin`: a block and an offset in parentheses.
pub(super) fn tid(text: &str, version: TargetVersion) -> Checked {
    let error = || invalid("tid", text);
    let bytes = text.as_bytes();
    // The text before the first number does not matter.
    let end = bytes
        .iter()
        .position(|byte| *byte == b')')
        .unwrap_or(bytes.len());
    let head = &bytes[..end];
    let first = head
        .iter()
        .position(|byte| matches!(byte, b',' | b'('))
        .ok_or_else(error)?;
    let second = head[first + 1..]
        .iter()
        .position(|byte| *byte == b',')
        .ok_or_else(error)?
        + first
        + 1;
    let (block, rest) = unsigned_prefix(&bytes[first + 1..], Radix::Decimal)?
        .unwrap_or((Some(0), &bytes[first + 1..]));
    let block = block
        .filter(|_| rest.first() == Some(&b','))
        .ok_or_else(error)?;
    // Before 15 only the low 32 bits count.
    if version >= TargetVersion::Pg15 && !fits_32_bits(block) {
        return Err(error());
    }
    let start = &bytes[second + 1..];
    let (offset, rest) = unsigned_prefix(start, Radix::Decimal)?.unwrap_or((Some(0), start));
    let offset = offset
        .filter(|_| rest.first() == Some(&b')'))
        .ok_or_else(error)?;
    if version < TargetVersion::Pg15 && offset > 0xFFFF_FFFF {
        // It is C's `strtol`, of which the low 32 bits count.
        return Err(Refusal::NotSure);
    }
    if offset > 0xFFFF {
        Err(error())
    } else {
        Ok(())
    }
}

/// `xidin`, `cidin` and `xid8in`. Before 16 they read what they can and accept
/// every text.
pub(super) fn transaction(text: &str, ty: &str, version: TargetVersion) -> Checked {
    if version < TargetVersion::Pg16 {
        return Ok(());
    }
    if ty == "xid8" {
        unsigned_64_bits(text, ty)
    } else {
        uint32_prefix(text, ty, Radix::Any, true).map(drop)
    }
}

/// `uint64in_subr`.
pub(super) fn unsigned_64_bits(text: &str, ty: &str) -> Checked {
    match unsigned_prefix(text.as_bytes(), Radix::Any)? {
        Some((None, _)) => Err(out_of_range(ty, text)),
        Some((_, rest)) if skip_space(rest).is_empty() => Ok(()),
        _ => Err(invalid(ty, text)),
    }
}

/// `parse_snapshot`, of `pg_snapshot` and `txid_snapshot`.
pub(super) fn snapshot(text: &str) -> Checked {
    /// `strtoull`, which gives zero when there is no number.
    fn number(text: &mut &[u8]) -> Checked<u64> {
        let Some((value, rest)) = unsigned_prefix(text, Radix::Decimal)? else {
            return Ok(0);
        };
        *text = rest;
        Ok(value.unwrap_or(u64::MAX))
    }

    let error = || invalid("pg_snapshot", text);
    let mut rest = text.as_bytes();
    let mut limits = [0; 2];
    for limit in &mut limits {
        *limit = number(&mut rest)?;
        rest = rest.strip_prefix(b":").ok_or_else(error)?;
    }
    let [first, end] = limits;
    // The low 32 bits are a transaction, and zero is not one.
    if limits.iter().any(|limit| limit & 0xFFFF_FFFF == 0) || end < first {
        return Err(error());
    }
    let mut last = first;
    while !rest.is_empty() {
        let value = number(&mut rest)?;
        if value < last || value >= end {
            return Err(error());
        }
        last = value;
        if let Some(after) = rest.strip_prefix(b",") {
            rest = after;
        } else if !rest.is_empty() {
            return Err(error());
        }
    }
    Ok(())
}

/// `int2vectorin`: the errors give the text from the wrong number on.
pub(super) fn int2vector(mut text: &str, version: TargetVersion) -> Checked {
    if version < TargetVersion::Pg15 {
        return Err(Refusal::NotSure);
    }
    loop {
        text = text.trim_start_matches(|c: char| u8::try_from(c).is_ok_and(is_space));
        if text.is_empty() {
            return Ok(());
        }
        let (negative, digits) = sign(text.as_bytes());
        let count = digits
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if count == 0 {
            return Err(invalid("smallint", text));
        }
        let limit = if negative { 32_768 } else { 32_767 };
        let mut value = 0_u32;
        for byte in &digits[..count] {
            value = value * 10 + u32::from(byte - b'0');
            if value > limit {
                return Err(LiteralError::new(
                    OUT_OF_RANGE,
                    format!("value \"{text}\" is out of range for type smallint"),
                )
                .into());
            }
        }
        if !matches!(digits.get(count), None | Some(b' ')) {
            return Err(invalid("smallint", text));
        }
        text = &text[text.len() - digits.len() + count..];
    }
}

/// `oidvectorin`. Nothing has to be between the numbers.
pub(super) fn oidvector(mut text: &str, version: TargetVersion) -> Checked {
    if version < TargetVersion::Pg15 {
        return Err(Refusal::NotSure);
    }
    loop {
        text = text.trim_start_matches(|c: char| u8::try_from(c).is_ok_and(is_space));
        if text.is_empty() {
            return Ok(());
        }
        let rest = oid_prefix(text, false, version)?;
        text = &text[text.len() - rest.len()..];
    }
}
