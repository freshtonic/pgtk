//! The input functions of `inet`, `cidr`, `macaddr` and `macaddr8`.
//!
//! The functions follow `inet_net_pton.c`, `network.c`, `mac.c` and `mac8.c`
//! of PostgreSQL 17.

use super::LiteralError;
use super::builtin::{
    Checked, INVALID_TEXT, OUT_OF_RANGE, Refusal, digit, invalid, is_space, sign, skip_space,
};

/// The bytes of an address, and the bits of its network.
type Address = (Vec<u8>, i32);

/// `inet_in` and `cidr_in`.
pub(super) fn address(text: &str, is_cidr: bool) -> Checked {
    let ty = if is_cidr { "cidr" } else { "inet" };
    let is_v6 = text.contains(':');
    let address = match (is_v6, is_cidr) {
        (true, _) => address_v6(text),
        (false, true) => network_v4(text),
        (false, false) => address_v4(text),
    };
    let max = if is_v6 { 128 } else { 32 };
    let Some((mut bytes, bits @ 0..)) = address.filter(|(_, bits)| *bits <= max) else {
        return Err(invalid(ty, text));
    };
    if is_cidr {
        // `addressOK`.
        bytes.resize(if is_v6 { 16 } else { 4 }, 0);
        let is_host_bit = |index: usize| {
            i32::try_from(index).is_ok_and(|index| index >= bits)
                && bytes[index / 8] & (0x80 >> (index % 8)) != 0
        };
        if (0..bytes.len() * 8).any(is_host_bit) {
            let mut error =
                LiteralError::new(INVALID_TEXT, format!("invalid cidr value: \"{text}\""));
            error.detail = Some("Value has bits set to right of mask.".to_owned());
            return Err(error.into());
        }
    }
    Ok(())
}

/// A decimal number below 256 at the start of the text.
fn octet(bytes: &mut &[u8]) -> Option<u8> {
    let mut value = 0_u8;
    let start = bytes.len();
    while let Some(next) = digit(bytes.first(), 10) {
        value = value
            .checked_mul(10)?
            .checked_add(u8::try_from(next).expect("one digit"))?;
        *bytes = &bytes[1..];
    }
    (bytes.len() < start).then_some(value)
}

/// `/` and the number of bits at the end of an IPv4 address, when there is one.
fn bits_v4(bytes: &[u8]) -> Option<Option<i32>> {
    let digits = match bytes {
        [] => return Some(None),
        [b'/', digits @ ..] if !digits.is_empty() => digits,
        _ => return None,
    };
    let mut bits = 0_i32;
    for next in digits {
        let next = digit(Some(next), 10)?;
        bits = bits
            .wrapping_mul(10)
            .wrapping_add(i32::try_from(next).expect("one digit"));
    }
    (0..=32).contains(&bits).then_some(Some(bits))
}

/// `inet_net_pton_ipv4`.
fn address_v4(text: &str) -> Option<Address> {
    let mut rest = text.as_bytes();
    let mut bytes = Vec::new();
    while rest.first().is_some_and(u8::is_ascii_digit) {
        bytes.push(octet(&mut rest)?);
        if bytes.len() > 4 {
            return None;
        }
        match rest.first() {
            None | Some(b'/') => break,
            Some(b'.') => rest = &rest[1..],
            _ => return None,
        }
    }
    if bytes.is_empty() {
        return None;
    }
    let length = i32::try_from(bytes.len()).expect("at most four bytes");
    let bits = match bits_v4(rest)? {
        Some(bits) => bits,
        None if length == 4 => 32,
        None => return None,
    };
    (bits / 8 <= length).then_some((bytes, bits))
}

/// `inet_cidr_pton_ipv4`.
fn network_v4(text: &str) -> Option<Address> {
    let mut rest = text.as_bytes();
    let mut bytes = Vec::new();
    if let [b'0', b'x' | b'X', digits @ ..] = rest
        && digit(digits.first(), 16).is_some()
    {
        rest = digits;
        while let Some(high) = digit(rest.first(), 16) {
            let low = digit(rest.get(1), 16);
            bytes.push(u8::try_from(high * 16 + low.unwrap_or(0)).expect("two digits"));
            rest = &rest[if low.is_some() { 2 } else { 1 }..];
        }
    } else {
        loop {
            bytes.push(octet(&mut rest)?);
            match rest.first() {
                None | Some(b'/') => break,
                Some(b'.') => rest = &rest[1..],
                _ => return None,
            }
        }
    }
    if bytes.len() > 4 {
        return None;
    }
    let length = i32::try_from(bytes.len()).expect("at most four bytes") * 8;
    let bits = bits_v4(rest)?.unwrap_or_else(|| {
        // The width of the old network class.
        let class = match bytes[0] {
            240.. => 32,
            224.. => 8,
            192.. => 24,
            128.. => 16,
            _ => 8,
        };
        match class.max(length) {
            8 if bytes[0] == 224 => 4,
            bits => bits,
        }
    });
    Some((bytes, bits))
}

/// `getbits`.
fn bits_v6(digits: &[u8]) -> Option<i32> {
    let is_number = digits.iter().all(u8::is_ascii_digit)
        && (digits.len() == 1 || digits.first().is_some_and(|first| *first != b'0'));
    let bits = std::str::from_utf8(digits).ok()?.parse().ok()?;
    (is_number && bits <= 128).then_some(bits)
}

/// `getv4`: an IPv4 address at the end of an IPv6 one, with the bits.
fn tail_v4(text: &[u8]) -> Option<(Vec<u8>, Option<i32>)> {
    let slash = text.iter().position(|byte| *byte == b'/');
    let bits = match slash {
        Some(slash) => Some(bits_v6(&text[slash + 1..])?),
        None => None,
    };
    let address = &text[..slash.unwrap_or(text.len())];
    let mut bytes = Vec::new();
    let mut parts = address.split(|byte| *byte == b'.').peekable();
    while let Some(part) = parts.next() {
        // An empty part is a zero, but not at the end of the text.
        if part.is_empty() {
            if parts.peek().is_none() && slash.is_none() {
                return None;
            }
            bytes.push(0);
        } else {
            let mut rest = part;
            let value = octet(&mut rest)?;
            if !rest.is_empty() || (part.len() > 1 && part[0] == b'0') {
                return None;
            }
            bytes.push(value);
        }
    }
    (bytes.len() <= 4).then_some((bytes, bits))
}

/// `inet_cidr_pton_ipv6`.
fn address_v6(text: &str) -> Option<Address> {
    const LENGTH: usize = 16;

    let mut rest = text.as_bytes();
    // `::` can be at the start.
    if rest.first() == Some(&b':') {
        rest = &rest[1..];
        if rest.first() != Some(&b':') {
            return None;
        }
    }
    let mut bytes = Vec::new();
    // Where the `::` is.
    let mut gap = None;
    let mut bits = 128;
    loop {
        let start = rest;
        let count = rest
            .iter()
            .take_while(|byte| byte.is_ascii_hexdigit())
            .count();
        if count > 4 {
            return None;
        }
        rest = &rest[count..];
        let next = rest.first();
        if next == Some(&b'.')
            && bytes.len() + 4 <= LENGTH
            && let Some((tail, tail_bits)) = tail_v4(start)
        {
            // It always takes four bytes.
            let length = bytes.len() + 4;
            bytes.extend(tail);
            bytes.resize(length, 0);
            bits = tail_bits.unwrap_or(bits);
            break;
        }
        if count > 0 {
            let word = std::str::from_utf8(&start[..count]).ok()?;
            let word = u16::from_str_radix(word, 16).ok()?;
            bytes.extend(word.to_be_bytes());
            if bytes.len() > LENGTH {
                return None;
            }
        }
        match next {
            None => break,
            Some(b':') if count == 0 => {
                if gap.is_some() {
                    return None;
                }
                gap = Some(bytes.len());
            }
            Some(b':') if rest.len() == 1 => return None,
            Some(b':') => {}
            Some(b'/') => {
                bits = bits_v6(&rest[1..])?;
                break;
            }
            _ => return None,
        }
        rest = &rest[1..];
    }
    if let Some(gap) = gap {
        if bytes.len() >= LENGTH {
            return None;
        }
        let missing = LENGTH - bytes.len();
        bytes.splice(gap..gap, std::iter::repeat_n(0, missing));
    }
    (bytes.len() == LENGTH).then_some((bytes, bits))
}

/// The formats of `macaddr_in`: the number of digits that each `%x` reads at
/// most, and the character after each one.
const MAC_FORMATS: [(Option<usize>, [Option<u8>; 5]); 7] = [
    (None, [Some(b':'); 5]),
    (None, [Some(b'-'); 5]),
    (Some(2), [None, None, Some(b':'), None, None]),
    (Some(2), [None, None, Some(b'-'), None, None]),
    (Some(2), [None, Some(b'.'), None, Some(b'.'), None]),
    (Some(2), [None, Some(b'-'), None, Some(b'-'), None]),
    (Some(2), [None; 5]),
];

/// `macaddr_in`, which is a series of calls of C's `sscanf`.
pub(super) fn mac(text: &str) -> Checked {
    // C reads `0x` before a number, in different ways.
    if text.contains("0x") || text.contains("0X") {
        return Err(Refusal::NotSure);
    }
    for (width, separators) in MAC_FORMATS {
        if let Some(octets) = scan_mac(text.as_bytes(), width, separators) {
            if octets.iter().all(|octet| (0..=255).contains(octet)) {
                return Ok(());
            }
            return Err(LiteralError::new(
                OUT_OF_RANGE,
                format!("invalid octet value in \"macaddr\" value: \"{text}\""),
            )
            .into());
        }
    }
    Err(invalid("macaddr", text))
}

/// The six numbers that one format reads, when nothing comes after them.
fn scan_mac(
    mut rest: &[u8],
    width: Option<usize>,
    separators: [Option<u8>; 5],
) -> Option<[i32; 6]> {
    let mut octets = [0; 6];
    for (index, octet) in octets.iter_mut().enumerate() {
        if let Some(separator) = index.checked_sub(1).and_then(|index| separators[index]) {
            rest = rest.strip_prefix(&[separator])?;
        }
        rest = skip_space(rest);
        let mut width = width.unwrap_or(usize::MAX);
        let (is_negative, digits) = sign(rest);
        if digits.len() < rest.len() {
            width -= 1;
        }
        let count = digits
            .iter()
            .take(width)
            .take_while(|byte| byte.is_ascii_hexdigit())
            .count();
        let number = std::str::from_utf8(&digits[..count]).ok()?;
        if number.is_empty() {
            return None;
        }
        let value = match u64::from_str_radix(number, 16) {
            Ok(value) if is_negative => value.wrapping_neg(),
            Ok(value) => value,
            Err(_) => u64::MAX,
        };
        *octet = low_32_bits(value);
        rest = &digits[count..];
    }
    skip_space(rest).is_empty().then_some(octets)
}

#[expect(clippy::cast_possible_truncation, reason = "as in C")]
fn low_32_bits(value: u64) -> i32 {
    (value as u32).cast_signed()
}

/// `macaddr8_in`.
pub(super) fn mac8(text: &str) -> Checked {
    let error = || Err(invalid("macaddr8", text));
    let mut rest = skip_space(text.as_bytes());
    let mut count = 0;
    let mut spacer = None;
    // A single character at the end is not looked at.
    while rest.len() > 1 {
        count += 1;
        if count > 8 || digit(rest.first(), 16).is_none() || digit(rest.get(1), 16).is_none() {
            return error();
        }
        rest = &rest[2..];
        if let Some(next @ (b':' | b'-' | b'.')) = rest.first() {
            if *spacer.get_or_insert(*next) != *next {
                return error();
            }
            rest = &rest[1..];
        }
        if (count == 6 || count == 8) && rest.first().copied().is_some_and(is_space) {
            rest = skip_space(rest);
            if !rest.is_empty() {
                return error();
            }
        }
    }
    if count == 6 || count == 8 {
        Ok(())
    } else {
        error()
    }
}
