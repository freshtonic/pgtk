//! The input functions of `json` and `jsonb`: the parser of
//! `src/common/jsonapi.c`, with its errors.

use pgtk_catalog::Catalog;
use pgtk_sql::TargetVersion;

use super::LiteralError;
use super::builtin::{Checked, INVALID_TEXT, Refusal, numeric};

/// PostgreSQL recurses into each array and object, and stops at a depth that
/// depends on its stack.
const DEPTH_MAX: usize = 1000;

/// `json_in`, or `jsonb_in` when `decode` is true: that one also decodes each
/// escape and converts each number.
pub(super) fn check(
    text: &str,
    decode: bool,
    catalog: &Catalog,
    version: TargetVersion,
) -> Checked {
    let utf8 = catalog.metadata().encoding.name == "UTF8";
    if decode {
        parse(text, utf8, version, &mut Jsonb(version))
    } else {
        parse(text, utf8, version, &mut Json)
    }
}

/// `pg_parse_json`: tell `reader` what the text has.
pub(super) fn parse<R: Reader>(
    text: &str,
    utf8: bool,
    version: TargetVersion,
    reader: &mut R,
) -> Checked {
    let mut parser = Parser {
        text,
        utf8,
        version,
        reader,
        token: Token::End,
        start: 0,
        end: 0,
        value: String::new(),
    };
    parser.document()
}

/// `JsonSemAction`: the functions that the parser calls for each part of the
/// text. An error of one of them ends the parse.
pub(super) trait Reader {
    /// Whether the parser decodes the escapes of the strings.
    const DECODES: bool;

    fn object_start(&mut self) -> Checked {
        Ok(())
    }
    fn object_end(&mut self) -> Checked {
        Ok(())
    }
    fn array_start(&mut self) -> Checked {
        Ok(())
    }
    fn array_end(&mut self) -> Checked {
        Ok(())
    }
    fn field(&mut self, _name: &str) -> Checked {
        Ok(())
    }
    fn element(&mut self, _is_null: bool) -> Checked {
        Ok(())
    }
    /// The value of a string, or the text of a number or a word.
    fn scalar(&mut self, _value: &str, _is_number: bool) -> Checked {
        Ok(())
    }
}

struct Json;

impl Reader for Json {
    const DECODES: bool = false;
}

struct Jsonb(TargetVersion);

impl Reader for Jsonb {
    const DECODES: bool = true;

    fn scalar(&mut self, value: &str, is_number: bool) -> Checked {
        if is_number {
            numeric(value, self.0)
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    ObjectStart,
    ObjectEnd,
    ArrayStart,
    ArrayEnd,
    Comma,
    Colon,
    String,
    Number,
    /// `true`, `false` or `null`.
    Word,
    End,
}

struct Parser<'t, R> {
    text: &'t str,
    reader: &'t mut R,
    utf8: bool,
    version: TargetVersion,
    /// The current token, and its bytes in the text.
    token: Token,
    start: usize,
    end: usize,
    /// The value of a string token, when the reader needs it.
    value: String,
}

impl<R: Reader> Parser<'_, R> {
    fn document(&mut self) -> Checked {
        self.lex()?;
        self.value(0)?;
        self.expect(Token::End, "end of input")
    }

    fn value(&mut self, depth: usize) -> Checked {
        if depth > DEPTH_MAX {
            return Err(Refusal::NotSure);
        }
        match self.token {
            Token::ObjectStart => self.object(depth),
            Token::ArrayStart => self.array(depth),
            // The value is read once the token after it is.
            Token::String => {
                let value = std::mem::take(&mut self.value);
                self.lex()?;
                self.reader.scalar(&value, false)
            }
            Token::Word | Token::Number => {
                let value = &self.text[self.start..self.end];
                let is_number = self.token == Token::Number;
                self.lex()?;
                self.reader.scalar(value, is_number)
            }
            _ => Err(self.unexpected("JSON value")),
        }
    }

    fn object(&mut self, depth: usize) -> Checked {
        self.reader.object_start()?;
        self.lex()?;
        match self.token {
            Token::ObjectEnd => {}
            Token::String => loop {
                self.field(depth)?;
                if self.token != Token::Comma {
                    break;
                }
                self.lex()?;
            },
            _ => return Err(self.unexpected("string or \"}\"")),
        }
        self.expect(Token::ObjectEnd, "\",\" or \"}\"")?;
        self.reader.object_end()
    }

    fn field(&mut self, depth: usize) -> Checked {
        let name = std::mem::take(&mut self.value);
        self.expect(Token::String, "string")?;
        self.expect(Token::Colon, "\":\"")?;
        self.reader.field(&name)?;
        self.value(depth + 1)
    }

    fn array(&mut self, depth: usize) -> Checked {
        self.reader.array_start()?;
        self.lex()?;
        if self.token != Token::ArrayEnd {
            loop {
                let is_null = &self.text[self.start..self.end] == "null";
                self.reader.element(is_null)?;
                self.value(depth + 1)?;
                if self.token != Token::Comma {
                    break;
                }
                self.lex()?;
            }
        }
        self.expect(Token::ArrayEnd, "\",\" or \"]\"")?;
        self.reader.array_end()
    }

    /// Read past `token`, or report that the text has no `what` here. The end
    /// of the text has no token after it.
    fn expect(&mut self, token: Token, what: &str) -> Checked {
        if self.token != token {
            return Err(self.unexpected(what));
        }
        if token == Token::End {
            Ok(())
        } else {
            self.lex()
        }
    }

    fn unexpected(&self, what: &str) -> Refusal {
        if self.token == Token::End {
            return invalid("The input string ended unexpectedly.".to_owned());
        }
        let found = &self.text[self.start..self.end];
        invalid(format!("Expected {what}, but found \"{found}\"."))
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.text.as_bytes().get(at).copied()
    }

    /// `json_lex`: read the next token.
    fn lex(&mut self) -> Checked {
        let mut at = self.end;
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.byte(at) {
            at += 1;
        }
        self.start = at;
        self.end = at + 1;
        self.token = match self.byte(at) {
            None => {
                self.end = at;
                Token::End
            }
            Some(b'{') => Token::ObjectStart,
            Some(b'}') => Token::ObjectEnd,
            Some(b'[') => Token::ArrayStart,
            Some(b']') => Token::ArrayEnd,
            Some(b',') => Token::Comma,
            Some(b':') => Token::Colon,
            Some(b'"') => return self.string(),
            Some(b'-' | b'0'..=b'9') => return self.number(),
            Some(_) => {
                let word = self.word_end(at);
                self.end = word.max(at + 1);
                match &self.text[at..self.end] {
                    "true" | "false" | "null" => Token::Word,
                    _ => return Err(self.invalid_token()),
                }
            }
        };
        Ok(())
    }

    /// The end of the letters, digits, `_` and non-ASCII characters from `at`.
    fn word_end(&self, mut at: usize) -> usize {
        while self
            .byte(at)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii())
        {
            at += 1;
        }
        at
    }

    fn invalid_token(&self) -> Refusal {
        let token = &self.text[self.start..self.end];
        invalid(format!("Token \"{token}\" is invalid."))
    }

    fn digits(&self, mut at: usize) -> Option<usize> {
        let start = at;
        while self.byte(at).is_some_and(|byte| byte.is_ascii_digit()) {
            at += 1;
        }
        (at > start).then_some(at)
    }

    /// `json_lex_number`.
    fn number(&mut self) -> Checked {
        let mut at = self.start + usize::from(self.byte(self.start) == Some(b'-'));
        let mut correct = true;
        if self.byte(at) == Some(b'0') {
            at += 1;
        } else if let Some(end) = self.digits(at) {
            at = end;
        } else {
            correct = false;
        }
        if self.byte(at) == Some(b'.') {
            at += 1;
            match self.digits(at) {
                Some(end) => at = end,
                None => correct = false,
            }
        }
        if let Some(b'e' | b'E') = self.byte(at) {
            at += 1;
            if let Some(b'+' | b'-') = self.byte(at) {
                at += 1;
            }
            match self.digits(at) {
                Some(end) => at = end,
                None => correct = false,
            }
        }
        self.end = self.word_end(at);
        if !correct || self.end > at {
            return Err(self.invalid_token());
        }
        self.token = Token::Number;
        Ok(())
    }

    /// `json_lex_string`.
    fn string(&mut self) -> Checked {
        let low_surrogate =
            || invalid("Unicode low surrogate must follow a high surrogate.".to_owned());
        let mut high_surrogate = None;
        let mut at = self.start;
        self.value.clear();
        // The start of the characters that are not in the value yet.
        let mut plain = at + 1;
        loop {
            at += 1;
            // The text of the token goes up to the place of the error.
            self.end = at;
            let Some(byte) = self.byte(at) else {
                return Err(self.invalid_token());
            };
            match byte {
                b'"' => break,
                b'\\' => {
                    if R::DECODES {
                        self.value.push_str(&self.text[plain..at]);
                    }
                    at += 1;
                    self.end = at;
                    let Some(escape) = self.byte(at) else {
                        return Err(self.invalid_token());
                    };
                    if escape == b'u' {
                        let mut code = self.code_unit(&mut at)?;
                        plain = at + 1;
                        if !R::DECODES {
                            continue;
                        }
                        match code {
                            0xD800..=0xDBFF if high_surrogate.is_some() => {
                                return Err(invalid(
                                    "Unicode high surrogate must not follow a high surrogate."
                                        .to_owned(),
                                ));
                            }
                            0xD800..=0xDBFF => high_surrogate = Some(code),
                            0xDC00..=0xDFFF => {
                                let high = high_surrogate.take().ok_or_else(low_surrogate)?;
                                code = 0x10000 + ((high - 0xD800) << 10) + (code - 0xDC00);
                            }
                            _ if high_surrogate.is_some() => return Err(low_surrogate()),
                            0 => {
                                let mut error = LiteralError::new(
                                    "22P05",
                                    "unsupported Unicode escape sequence",
                                );
                                error.detail =
                                    Some("\\u0000 cannot be converted to text.".to_owned());
                                return Err(error.into());
                            }
                            _ => {}
                        }
                        // The server converts the character to its encoding.
                        if code > 0x7F && !self.utf8 {
                            return Err(Refusal::NotSure);
                        }
                        // The first half of a pair is no character.
                        self.value.extend(char::from_u32(code));
                        continue;
                    }
                    if high_surrogate.is_some() {
                        return Err(low_surrogate());
                    }
                    if !b"\"\\/bfnrt".contains(&escape) {
                        let found = self.text[at..].chars().next().unwrap_or_default();
                        return Err(invalid(format!(
                            "Escape sequence \"\\{found}\" is invalid."
                        )));
                    }
                    if R::DECODES {
                        self.value.push(match escape {
                            b'b' => '\x08',
                            b'f' => '\x0c',
                            b'n' => '\n',
                            b'r' => '\r',
                            b't' => '\t',
                            other => char::from(other),
                        });
                    }
                    plain = at + 1;
                }
                // Before 16 the check of the byte comes first.
                _ if high_surrogate.is_some()
                    && (byte >= 32 || self.version >= TargetVersion::Pg16) =>
                {
                    return Err(low_surrogate());
                }
                0..32 => {
                    return Err(invalid(format!(
                        "Character with value 0x{byte:02x} must be escaped."
                    )));
                }
                _ => {}
            }
        }
        if high_surrogate.is_some() {
            return Err(low_surrogate());
        }
        if R::DECODES {
            self.value.push_str(&self.text[plain..at]);
        }
        self.end = at + 1;
        self.token = Token::String;
        Ok(())
    }

    /// The value of the four digits after the `u` at `at`, which moves to the
    /// last one.
    fn code_unit(&mut self, at: &mut usize) -> Checked<u32> {
        let mut code = 0;
        for _ in 0..4 {
            *at += 1;
            self.end = *at;
            let Some(byte) = self.byte(*at) else {
                return Err(self.invalid_token());
            };
            let Some(digit) = char::from(byte).to_digit(16) else {
                return Err(invalid(
                    "\"\\u\" must be followed by four hexadecimal digits.".to_owned(),
                ));
            };
            code = code * 16 + digit;
        }
        Ok(code)
    }
}

/// The message says `json` for `jsonb` too.
fn invalid(detail: String) -> Refusal {
    let mut error = LiteralError::new(INVALID_TEXT, "invalid input syntax for type json");
    error.detail = Some(detail);
    error.into()
}
