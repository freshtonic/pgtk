//! The input function of `jsonpath`: the scanner of `jsonpath_scan.l` and the
//! grammar of `jsonpath_gram.y`, with their errors.
//!
//! The parser of PostgreSQL stops at the first token that can't follow the
//! tokens before it. A parser by hand stops at the same token when it knows at
//! each place which tokens can follow.

use pgtk_sql::TargetVersion;

use super::LiteralError;
use super::builtin::{Checked, Context, INVALID_TEXT, Refusal, integer, numeric};

/// The parser of PostgreSQL has a stack that is not endless.
const DEPTH_MAX: usize = 200;
/// PostgreSQL recurses into each item that follows an item.
const TOKENS_MAX: usize = 2000;

const SYNTAX_ERROR: &str = "42601";

/// `jsonpath_in`.
pub(super) fn check(context: &Context<'_>, text: &str) -> Checked {
    let mut parser = Parser {
        text,
        version: context.version,
        utf8: context.is_utf8(),
        at: 0,
        tokens: 0,
        depth: 0,
        filters: 0,
        in_subscript: false,
        misplaced: None,
        token: Token::End,
        shown: "",
        value: String::new(),
    };
    parser.next()?;
    if parser.token == Token::End {
        return Err(LiteralError::new(
            INVALID_TEXT,
            format!("invalid input syntax for type jsonpath: \"{text}\""),
        )
        .into());
    }
    if parser.is_word("strict") || parser.is_word("lax") {
        parser.next()?;
    }
    parser.expression(Wanted::Any)?;
    if parser.token != Token::End {
        return Err(parser.unexpected());
    }
    match parser.misplaced {
        Some(message) => Err(syntax_error(message)),
        None => Ok(()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token {
    /// A word without quotes, with the keyword that it is.
    Word(Option<&'static str>),
    String,
    Variable,
    Integer,
    /// A number with a fraction or an exponent.
    Numeric,
    /// `==`, `<` and the like.
    Comparison,
    And,
    Or,
    Not,
    /// `**`
    AnyLevel,
    /// One byte that means itself.
    Sign(u8),
    End,
}

/// What can stand at a place.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wanted {
    Any,
    Value,
    Predicate,
}

/// What an expression is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Found {
    Value,
    Predicate,
}

/// The arguments of a method.
#[derive(Clone, Copy)]
enum Arguments {
    None,
    /// `.decimal()`: up to two integers.
    Integers,
    OptionalInteger,
    OptionalString,
    TwoStrings,
    StringAndInteger,
}

/// The words with a meaning, with the first version of each. The first three
/// need their case.
const KEYWORDS: [(&str, TargetVersion); 41] = [
    ("null", TargetVersion::Pg14),
    ("true", TargetVersion::Pg14),
    ("false", TargetVersion::Pg14),
    ("is", TargetVersion::Pg14),
    ("to", TargetVersion::Pg14),
    ("abs", TargetVersion::Pg14),
    ("lax", TargetVersion::Pg14),
    ("flag", TargetVersion::Pg14),
    ("last", TargetVersion::Pg14),
    ("size", TargetVersion::Pg14),
    ("type", TargetVersion::Pg14),
    ("with", TargetVersion::Pg14),
    ("floor", TargetVersion::Pg14),
    ("double", TargetVersion::Pg14),
    ("exists", TargetVersion::Pg14),
    ("starts", TargetVersion::Pg14),
    ("strict", TargetVersion::Pg14),
    ("ceiling", TargetVersion::Pg14),
    ("unknown", TargetVersion::Pg14),
    ("datetime", TargetVersion::Pg14),
    ("keyvalue", TargetVersion::Pg14),
    ("like_regex", TargetVersion::Pg14),
    ("bigint", TargetVersion::Pg17),
    ("boolean", TargetVersion::Pg17),
    ("date", TargetVersion::Pg17),
    ("decimal", TargetVersion::Pg17),
    ("integer", TargetVersion::Pg17),
    ("number", TargetVersion::Pg17),
    ("string", TargetVersion::Pg17),
    ("time", TargetVersion::Pg17),
    ("time_tz", TargetVersion::Pg17),
    ("timestamp", TargetVersion::Pg17),
    ("timestamp_tz", TargetVersion::Pg17),
    ("btrim", TargetVersion::Pg19),
    ("initcap", TargetVersion::Pg19),
    ("lower", TargetVersion::Pg19),
    ("ltrim", TargetVersion::Pg19),
    ("replace", TargetVersion::Pg19),
    ("rtrim", TargetVersion::Pg19),
    ("split_part", TargetVersion::Pg19),
    ("upper", TargetVersion::Pg19),
];

fn method(keyword: &str) -> Option<Arguments> {
    Some(match keyword {
        "abs" | "size" | "type" | "floor" | "double" | "ceiling" | "keyvalue" | "bigint"
        | "boolean" | "date" | "integer" | "number" | "string" | "lower" | "upper" | "initcap" => {
            Arguments::None
        }
        "decimal" => Arguments::Integers,
        "time" | "time_tz" | "timestamp" | "timestamp_tz" => Arguments::OptionalInteger,
        "datetime" | "ltrim" | "rtrim" | "btrim" => Arguments::OptionalString,
        "replace" => Arguments::TwoStrings,
        "split_part" => Arguments::StringAndInteger,
        _ => return None,
    })
}

struct Parser<'t> {
    text: &'t str,
    version: TargetVersion,
    utf8: bool,
    /// The byte after the current token.
    at: usize,
    tokens: usize,
    depth: usize,
    /// The number of filters around the current token.
    filters: usize,
    in_subscript: bool,
    /// The first item that is at a wrong place. PostgreSQL looks for it after
    /// it parsed the whole text.
    misplaced: Option<&'static str>,
    token: Token,
    /// `yytext`: what a syntax error shows for the current token. It is the
    /// last text that the scanner matched, so for a string it is a quote.
    shown: &'t str,
    /// The value of a word or a string.
    value: String,
}

/// The grammar.
impl Parser<'_> {
    fn is_word(&self, keyword: &'static str) -> bool {
        self.token == Token::Word(Some(keyword))
    }

    fn unexpected(&self) -> Refusal {
        self.error_at_token("syntax error")
    }

    fn accept(&mut self, token: Token) -> Checked<bool> {
        let found = self.token == token;
        if found {
            self.next()?;
        }
        Ok(found)
    }

    fn expect(&mut self, token: Token) -> Checked {
        if self.accept(token)? {
            Ok(())
        } else {
            Err(self.unexpected())
        }
    }

    fn expect_sign(&mut self, sign: u8) -> Checked {
        self.expect(Token::Sign(sign))
    }

    fn expect_word(&mut self, keyword: &'static str) -> Checked {
        self.expect(Token::Word(Some(keyword)))
    }

    /// `expr`, `predicate`, or either of them.
    fn expression(&mut self, wanted: Wanted) -> Checked<Found> {
        self.depth += 1;
        if self.depth > DEPTH_MAX {
            return Err(Refusal::NotSure);
        }
        let mut found = self.condition(wanted)?;
        if found == Found::Predicate {
            while self.accept(Token::And)? || self.accept(Token::Or)? {
                found = self.condition(Wanted::Predicate)?;
            }
        }
        self.depth -= 1;
        Ok(found)
    }

    /// An expression without `&&` and `||` outside of parentheses.
    fn condition(&mut self, wanted: Wanted) -> Checked<Found> {
        if wanted != Wanted::Value {
            let negated = self.accept(Token::Not)?;
            if self.is_word("exists") {
                self.next()?;
                self.expect_sign(b'(')?;
                self.expression(Wanted::Value)?;
                self.expect_sign(b')')?;
                return Ok(Found::Predicate);
            }
            if negated {
                self.expect_sign(b'(')?;
                self.expression(Wanted::Predicate)?;
                self.expect_sign(b')')?;
                return Ok(Found::Predicate);
            }
        }
        if self.sum(wanted)? == Found::Predicate {
            return Ok(Found::Predicate);
        }
        if wanted == Wanted::Value {
            return Ok(Found::Value);
        }
        if self.accept(Token::Comparison)? {
            self.sum(Wanted::Value)?;
        } else if self.is_word("starts") {
            self.next()?;
            self.expect_word("with")?;
            if !matches!(self.token, Token::String | Token::Variable) {
                return Err(self.unexpected());
            }
            self.next()?;
        } else if self.is_word("like_regex") {
            self.next()?;
            self.regular_expression()?;
        } else if wanted == Wanted::Any {
            return Ok(Found::Value);
        } else {
            return Err(self.unexpected());
        }
        Ok(Found::Predicate)
    }

    /// Operands with arithmetic operators between them, or one predicate in
    /// parentheses when it can stand here.
    fn sum(&mut self, mut wanted: Wanted) -> Checked<Found> {
        loop {
            while let Token::Sign(b'+' | b'-') = self.token {
                wanted = Wanted::Value;
                self.next()?;
            }
            if self.operand(wanted)? == Found::Predicate {
                return Ok(Found::Predicate);
            }
            if !matches!(self.token, Token::Sign(b'+' | b'-' | b'*' | b'/' | b'%')) {
                return Ok(Found::Value);
            }
            wanted = Wanted::Value;
            self.next()?;
        }
    }

    /// `path_primary` or an expression in parentheses, with its accessors.
    fn operand(&mut self, wanted: Wanted) -> Checked<Found> {
        match self.token {
            Token::Sign(b'(') => {
                self.next()?;
                let found = self.expression(Wanted::Any)?;
                self.expect_sign(b')')?;
                if found == Found::Predicate && !self.accessor()? {
                    if wanted == Wanted::Value {
                        return Err(self.unexpected());
                    }
                    if self.is_word("is") {
                        self.next()?;
                        self.expect_word("unknown")?;
                    }
                    return Ok(Found::Predicate);
                }
            }
            Token::Integer | Token::Numeric => {
                numeric(self.shown, self.version)?;
                self.next()?;
            }
            Token::Sign(b'@') => {
                if self.filters == 0 {
                    self.misplaced
                        .get_or_insert("@ is not allowed in root expressions");
                }
                self.next()?;
            }
            Token::Word(Some("last")) => {
                if !self.in_subscript {
                    self.misplaced
                        .get_or_insert("LAST is allowed only in array subscripts");
                }
                self.next()?;
            }
            Token::String
            | Token::Variable
            | Token::Sign(b'$')
            | Token::Word(Some("null" | "true" | "false")) => self.next()?,
            _ => return Err(self.unexpected()),
        }
        while self.accessor()? {}
        Ok(Found::Value)
    }

    /// `accessor_op`, when there is one.
    fn accessor(&mut self) -> Checked<bool> {
        match self.token {
            Token::Sign(b'.') => {
                self.next()?;
                self.member()?;
            }
            Token::Sign(b'[') => {
                self.next()?;
                self.subscripts()?;
            }
            Token::Sign(b'?') => {
                self.next()?;
                self.expect_sign(b'(')?;
                self.filters += 1;
                self.expression(Wanted::Predicate)?;
                self.filters -= 1;
                self.expect_sign(b')')?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// What follows a `.`: a key, a method or a level.
    fn member(&mut self) -> Checked {
        match self.token {
            Token::Sign(b'*') | Token::String | Token::Word(None) => self.next(),
            Token::Word(Some(keyword)) => {
                self.next()?;
                match method(keyword) {
                    Some(arguments) if self.accept(Token::Sign(b'('))? => self.arguments(arguments),
                    _ => Ok(()),
                }
            }
            Token::AnyLevel => {
                self.next()?;
                if self.accept(Token::Sign(b'{'))? {
                    self.level()?;
                    if self.is_word("to") {
                        self.next()?;
                        self.level()?;
                    }
                    self.expect_sign(b'}')?;
                }
                Ok(())
            }
            _ => Err(self.unexpected()),
        }
    }

    /// `any_level`.
    fn level(&mut self) -> Checked {
        if self.token == Token::Integer {
            integer(self.shown, "integer", 31, self.version)?;
        } else if !self.is_word("last") {
            return Err(self.unexpected());
        }
        self.next()
    }

    /// The arguments of a method, and the parenthesis after them.
    fn arguments(&mut self, arguments: Arguments) -> Checked {
        let empty = self.token == Token::Sign(b')');
        match arguments {
            Arguments::Integers if !empty => {
                let mut count = 1;
                self.signed_integer()?;
                while self.accept(Token::Sign(b','))? {
                    self.signed_integer()?;
                    count += 1;
                }
                if count > 2 && self.token == Token::Sign(b')') {
                    return Err(refused(
                        SYNTAX_ERROR,
                        ".decimal() can only have an optional precision[,scale].".to_owned(),
                    ));
                }
            }
            Arguments::OptionalInteger if !empty => self.unsigned_integer()?,
            Arguments::OptionalString if !empty => self.expect(Token::String)?,
            Arguments::TwoStrings => {
                self.expect(Token::String)?;
                self.expect_sign(b',')?;
                self.expect(Token::String)?;
            }
            Arguments::StringAndInteger => {
                self.expect(Token::String)?;
                self.expect_sign(b',')?;
                self.signed_integer()?;
            }
            _ => {}
        }
        self.expect_sign(b')')
    }

    fn signed_integer(&mut self) -> Checked {
        if let Token::Sign(b'+' | b'-') = self.token {
            self.next()?;
        }
        self.unsigned_integer()
    }

    fn unsigned_integer(&mut self) -> Checked {
        if self.token != Token::Integer {
            return Err(self.unexpected());
        }
        numeric(self.shown, self.version)?;
        self.next()
    }

    /// What follows a `[`.
    fn subscripts(&mut self) -> Checked {
        if !self.accept(Token::Sign(b'*'))? {
            let outer = std::mem::replace(&mut self.in_subscript, true);
            loop {
                self.expression(Wanted::Value)?;
                if self.is_word("to") {
                    self.next()?;
                    self.expression(Wanted::Value)?;
                }
                if !self.accept(Token::Sign(b','))? {
                    break;
                }
            }
            self.in_subscript = outer;
        }
        self.expect_sign(b']')
    }

    /// What follows `like_regex`.
    fn regular_expression(&mut self) -> Checked {
        if self.token != Token::String {
            return Err(self.unexpected());
        }
        let pattern = std::mem::take(&mut self.value);
        self.next()?;
        let mut flags = String::new();
        // The parser reads no token after the flags before it checks them.
        let has_flags = self.is_word("flag");
        if has_flags {
            self.next()?;
            if self.token != Token::String {
                return Err(self.unexpected());
            }
            flags = std::mem::take(&mut self.value);
        }
        if let Some(flag) = flags.chars().find(|flag| !"ismxq".contains(*flag)) {
            return Err(refused(
                SYNTAX_ERROR,
                if self.version < TargetVersion::Pg15 {
                    format!("unrecognized flag character \"{flag}\" in LIKE_REGEX predicate")
                } else {
                    format!("Unrecognized flag character \"{flag}\" in LIKE_REGEX predicate.")
                },
            ));
        }
        if !flags.contains('q') {
            if flags.contains('x') {
                return Err(LiteralError::new(
                    "0A000",
                    "XQuery \"x\" flag (expanded regular expressions) is not implemented",
                )
                .into());
            }
            if !is_plain_pattern(&pattern) {
                return Err(Refusal::NotSure);
            }
        }
        if has_flags { self.next() } else { Ok(()) }
    }
}

/// Whether a regular expression is so simple that it can't be wrong:
/// characters and dots with at most one quantifier each, between anchors.
fn is_plain_pattern(pattern: &str) -> bool {
    /// Far below the limits of PostgreSQL.
    const LENGTH_MAX: usize = 1000;

    let pattern = pattern.strip_prefix('^').unwrap_or(pattern);
    let pattern = pattern.strip_suffix('$').unwrap_or(pattern);
    let mut can_repeat = false;
    pattern.len() <= LENGTH_MAX
        && pattern.chars().all(|c| match c {
            '*' | '+' | '?' => std::mem::replace(&mut can_repeat, false),
            '\\' | '^' | '$' | '|' | '(' | ')' | '[' | ']' | '{' | '}' => false,
            _ => {
                can_repeat = true;
                true
            }
        })
}

fn syntax_error(message: impl Into<String>) -> Refusal {
    LiteralError::new(SYNTAX_ERROR, message).into()
}

fn refused(sqlstate: &'static str, detail: String) -> Refusal {
    let mut error = LiteralError::new(sqlstate, "invalid input syntax for type jsonpath");
    error.detail = Some(detail);
    error.into()
}

/// `special`.
fn is_special(byte: u8) -> bool {
    b"?%$.[]{}()|&!=<>@#,*:-+/".contains(&byte)
}

/// `blank`.
fn is_blank(byte: u8) -> bool {
    b" \t\n\r\x0c".contains(&byte)
}

/// `other`.
fn is_other(byte: u8) -> bool {
    !is_special(byte) && !is_blank(byte) && byte != b'\\' && byte != b'"'
}

/// The scanner.
impl<'t> Parser<'t> {
    /// The text from the current place.
    fn rest(&self) -> &'t [u8] {
        &self.text.as_bytes()[self.at..]
    }

    /// The number of bytes from the current place for which `accepts` is true.
    fn run(&self, accepts: impl Fn(u8) -> bool) -> usize {
        let rest = self.rest();
        rest.iter()
            .position(|byte| !accepts(*byte))
            .unwrap_or(rest.len())
    }

    /// Match `length` bytes.
    fn take(&mut self, length: usize) -> Checked<&'t str> {
        // PostgreSQL can cut a character in two, and shows a part of it.
        self.shown = self
            .text
            .get(self.at..self.at + length)
            .ok_or(Refusal::NotSure)?;
        self.at += length;
        Ok(self.shown)
    }

    /// `jsonpath_yyerror`.
    fn error_at_token(&self, message: &str) -> Refusal {
        let shown = self.shown;
        syntax_error(if shown.is_empty() {
            format!("{message} at end of jsonpath input")
        } else {
            format!("{message} at or near \"{shown}\" of jsonpath input")
        })
    }

    /// The error of a match of `length` bytes.
    fn error_at<T>(&mut self, length: usize, message: &str) -> Checked<T> {
        self.take(length)?;
        Err(self.error_at_token(message))
    }

    /// Read the next token.
    fn next(&mut self) -> Checked {
        self.tokens += 1;
        if self.tokens > TOKENS_MAX {
            return Err(Refusal::NotSure);
        }
        self.token = loop {
            match self.rest() {
                [] => {
                    self.shown = "";
                    break Token::End;
                }
                [b'/', b'*', ..] => self.comment()?,
                [byte, ..] if is_blank(*byte) => self.at += 1,
                rest => {
                    if let Some(token) = self.token(rest)? {
                        break token;
                    }
                }
            }
        };
        Ok(())
    }

    /// The token at the current place. A word before a comment is lost.
    fn token(&mut self, rest: &[u8]) -> Checked<Option<Token>> {
        let (length, token) = match rest {
            [b'"', ..] => {
                self.at += 1;
                self.quoted()?;
                return Ok(Some(Token::String));
            }
            [b'$', b'"', ..] => {
                self.at += 2;
                self.quoted()?;
                return Ok(Some(Token::Variable));
            }
            [b'$', byte, ..] if is_other(*byte) => {
                self.at += 1;
                let length = self.run(is_other);
                self.at -= 1;
                (length + 1, Token::Variable)
            }
            [b'&', b'&', ..] => (2, Token::And),
            [b'|', b'|', ..] => (2, Token::Or),
            [b'*', b'*', ..] => (2, Token::AnyLevel),
            [b'<' | b'=' | b'!' | b'>', b'=', ..] | [b'<', b'>', ..] => (2, Token::Comparison),
            [b'<' | b'>', ..] => (1, Token::Comparison),
            [b'!', ..] => (1, Token::Not),
            _ => {
                let word = self.run(is_other);
                match number(rest, self.version) {
                    Some((length, number)) if length >= word => match number {
                        Number::Token(token) => (length, token),
                        Number::Error(message) => return self.error_at(length, message),
                    },
                    _ if word > 0 || rest[0] == b'\\' => return self.word(),
                    _ => (1, Token::Sign(rest[0])),
                }
            }
        };
        self.take(length)?;
        Ok(Some(token))
    }

    /// The rest of a comment.
    fn comment(&mut self) -> Checked {
        self.at += 2;
        let Some(length) = self.text[self.at..].find("*/") else {
            self.shown = "";
            return Err(self.error_at_token("unexpected end of comment"));
        };
        self.at += length + 2;
        Ok(())
    }

    /// A word without quotes.
    fn word(&mut self) -> Checked<Option<Token>> {
        self.value.clear();
        loop {
            match self.rest() {
                [b'\\', ..] => self.escape()?,
                [b'/', b'*', ..] => {
                    self.comment()?;
                    return Ok(None);
                }
                [byte, ..] if is_blank(*byte) => {
                    self.take(self.run(is_blank))?;
                    break;
                }
                [byte, ..] if is_other(*byte) => {
                    let part = self.take(self.run(is_other))?;
                    self.value.push_str(part);
                }
                // The scanner goes back to the start of the next token.
                _ => {
                    self.shown = "";
                    break;
                }
            }
        }
        let keyword = KEYWORDS.iter().enumerate().find(|(index, (name, since))| {
            *since <= self.version
                && if *index < 3 {
                    self.value == *name
                } else {
                    self.value.eq_ignore_ascii_case(name)
                }
        });
        Ok(Some(Token::Word(keyword.map(|(_, (name, _))| *name))))
    }

    /// The text up to a quote, and the quote.
    fn quoted(&mut self) -> Checked {
        self.value.clear();
        loop {
            match self.rest() {
                [] => {
                    self.shown = "";
                    return Err(self.error_at_token(if self.version < TargetVersion::Pg16 {
                        "unexpected end of quoted string"
                    } else {
                        "unterminated quoted string"
                    }));
                }
                [b'"', ..] => {
                    self.take(1)?;
                    return Ok(());
                }
                [b'\\', ..] => self.escape()?,
                _ => {
                    let part = self.take(self.run(|byte| byte != b'"' && byte != b'\\'))?;
                    self.value.push_str(part);
                }
            }
        }
    }

    /// A backslash with what belongs to it.
    fn escape(&mut self) -> Checked {
        let Some(escaped) = self.text[self.at + 1..]
            .chars()
            .next()
            .filter(|c| *c != '\n')
        else {
            return self.error_at(1, "unexpected end after backslash");
        };
        match escaped {
            'u' => return self.unicode_escapes(),
            'x' => {
                let digits = hexadecimal(&self.rest()[2..], 2);
                if digits.len() < 2 {
                    let message = if self.version < TargetVersion::Pg16 {
                        "invalid hex character sequence"
                    } else {
                        "invalid hexadecimal character sequence"
                    };
                    return self.error_at(2 + digits.len(), message);
                }
                self.character(code_point(digits))?;
                self.at += 4;
                return Ok(());
            }
            _ => {}
        }
        self.value.push(match escaped {
            'b' => '\x08',
            'f' => '\x0c',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'v' => '\x0b',
            other => other,
        });
        self.at += 1 + escaped.len_utf8();
        Ok(())
    }

    /// `parseUnicode`: all the `\u` escapes that follow each other.
    fn unicode_escapes(&mut self) -> Checked {
        let rest = self.rest();
        let mut length = 0;
        let mut codes = Vec::new();
        while let [b'\\', b'u', escape @ ..] = &rest[length..] {
            let (digits, size, complete) = if let [b'{', escape @ ..] = escape {
                let digits = hexadecimal(escape, 6);
                let closed = !digits.is_empty() && escape.get(digits.len()) == Some(&b'}');
                (digits, digits.len() + 3 + usize::from(closed), closed)
            } else {
                let digits = hexadecimal(escape, 4);
                (digits, digits.len() + 2, digits.len() == 4)
            };
            length += size;
            if !complete {
                let message = if self.version < TargetVersion::Pg16 {
                    "invalid unicode sequence"
                } else {
                    "invalid Unicode escape sequence"
                };
                return self.error_at(length, message);
            }
            codes.push(code_point(digits));
        }
        let mut high_surrogate = None;
        for code in codes {
            let code = match (code, high_surrogate.take()) {
                (0xD800..=0xDBFF, None) => {
                    high_surrogate = Some(code);
                    continue;
                }
                (0xD800..=0xDBFF, Some(_)) => {
                    return Err(refused(
                        INVALID_TEXT,
                        "Unicode high surrogate must not follow a high surrogate.".to_owned(),
                    ));
                }
                (0xDC00..=0xDFFF, Some(high)) => {
                    0x10000 + ((high - 0xD800) << 10) + (code - 0xDC00)
                }
                (0xDC00..=0xDFFF, None) | (_, Some(_)) => return Err(no_low_surrogate()),
                (code, None) => code,
            };
            self.character(code)?;
        }
        if high_surrogate.is_some() {
            return Err(no_low_surrogate());
        }
        self.at += length;
        Ok(())
    }

    /// `addUnicodeChar`.
    fn character(&mut self, code: u32) -> Checked {
        if code == 0 {
            let mut error = LiteralError::new("22P05", "unsupported Unicode escape sequence");
            error.detail = Some("\\u0000 cannot be converted to text.".to_owned());
            return Err(error.into());
        }
        let Some(character) = char::from_u32(code) else {
            return Err(syntax_error("invalid Unicode code point"));
        };
        // The server converts the character to its encoding.
        if !character.is_ascii() && !self.utf8 {
            return Err(Refusal::NotSure);
        }
        self.value.push(character);
        Ok(())
    }
}

fn no_low_surrogate() -> Refusal {
    refused(
        INVALID_TEXT,
        "Unicode low surrogate must follow a high surrogate.".to_owned(),
    )
}

/// The hexadecimal digits at the start of a text, at most `limit`.
fn hexadecimal(text: &[u8], limit: usize) -> &[u8] {
    let length = text
        .iter()
        .take(limit)
        .take_while(|byte| byte.is_ascii_hexdigit())
        .count();
    &text[..length]
}

fn code_point(digits: &[u8]) -> u32 {
    digits.iter().fold(0, |code, digit| {
        code * 16 + char::from(*digit).to_digit(16).unwrap_or_default()
    })
}

enum Number {
    Token(Token),
    Error(&'static str),
}

/// The longest match of the rules for numbers, with its length. These rules
/// come before the one for words, so a number wins from a word of its length.
fn number(text: &[u8], version: TargetVersion) -> Option<(usize, Number)> {
    let digits = |from: usize| digits(text, from, 10, version);
    // The end of the exponent, or what is wrong with it.
    let exponent = |from: usize| -> Option<(usize, bool)> {
        let Some(b'e' | b'E') = text.get(from) else {
            return None;
        };
        let signed = matches!(text.get(from + 1), Some(b'+' | b'-'));
        let start = from + 1 + usize::from(signed);
        match digits(start) {
            Some(end) => Some((end, true)),
            // From 15 a letter after a number is an error of its own.
            None if signed || version < TargetVersion::Pg15 => Some((start, false)),
            None => None,
        }
    };
    let modern = version >= TargetVersion::Pg15;
    let whole = match text.first() {
        Some(b'0') => Some(1),
        _ => digits(0),
    };
    let decimal = match whole {
        Some(end) if text.get(end) == Some(&b'.') => digits(end + 1).or(modern.then_some(end + 1)),
        None if modern && text.first() == Some(&b'.') => digits(1),
        _ => None,
    };
    let radix = match text.get(..2) {
        Some(b"0x" | b"0X") => 16,
        Some(b"0o" | b"0O") => 8,
        Some(b"0b" | b"0B") => 2,
        _ => 0,
    };
    let mut end = decimal.or(whole)?;
    let mut token = if decimal.is_some() {
        Token::Numeric
    } else {
        Token::Integer
    };
    if version >= TargetVersion::Pg16
        && radix > 0
        && let Some(prefixed) = self::digits(text, 2, radix, version)
    {
        // No junk rule is for these. A word that is longer wins.
        return Some((prefixed, Number::Token(Token::Integer)));
    }
    match exponent(end) {
        Some((end, false)) => {
            return Some((
                end,
                Number::Error(if modern {
                    "invalid numeric literal"
                } else {
                    "invalid floating point number"
                }),
            ));
        }
        Some((real, true)) => {
            end = real;
            token = Token::Numeric;
        }
        None => {}
    }
    if modern && text.get(end).copied().is_some_and(is_other) {
        return Some((
            end + 1,
            Number::Error("trailing junk after numeric literal"),
        ));
    }
    Some((end, Number::Token(token)))
}

/// The end of the digits from `from`, when there are any. From 16 there can be
/// one `_` between two digits.
fn digits(text: &[u8], from: usize, radix: u32, version: TargetVersion) -> Option<usize> {
    let is_digit = |at: usize| {
        text.get(at)
            .is_some_and(|byte| char::from(*byte).is_digit(radix))
    };
    if !is_digit(from) {
        return None;
    }
    let mut at = from + 1;
    loop {
        if is_digit(at) {
            at += 1;
        } else if version >= TargetVersion::Pg16 && text.get(at) == Some(&b'_') && is_digit(at + 1)
        {
            at += 2;
        } else {
            return Some(at);
        }
    }
}
