//! A Rejection: its PostgreSQL part and its Explanation.
//!
//! When the raw parser of the target version refuses a text, PostgreSQL
//! reports an error with a SQLSTATE, a message and a cursor position. A
//! Rejection carries that report as its PostgreSQL part ([`PostgresError`]),
//! and it agrees with PostgreSQL exactly:
//!
//! - a syntax error is SQLSTATE `42601` with `syntax error at or near
//!   "<token>"`, or `syntax error at end of input`, at the token where
//!   PostgreSQL's parser stops (`scanner_yyerror` in `scan.l`);
//! - a lexical error is the `scan.l` error of that text, for example
//!   `unterminated quoted string at or near "'abc"`;
//! - a declared rejection, a `gram.y` action that refuses what its rule
//!   matched, is the SQLSTATE and message of that `ereport`.
//!
//! The cursor position is PostgreSQL's: the 1-based character index into the
//! source text, as `scanner_errposition` counts it.
//!
//! [`postgres_error`] makes the PostgreSQL part of a failed statement parse,
//! and [`explanation`] its [`Explanation`]: what PostgreSQL does not say.
//! [`Rejection::of`] makes both. The document interface gives them for each
//! rejected statement (`SqlRejection::postgres` and
//! `SqlRejection::explanation`, with the `spans` feature).

use std::fmt;
use std::ops::Range;

use recursa::{ParseError, ParseErrorKind};
use regex::Regex;

use crate::explanation::{Explanation, Label};

/// The SQLSTATE of a syntax error, `ERRCODE_SYNTAX_ERROR`.
pub const SYNTAX_ERROR: &str = "42601";

/// The PostgreSQL part of a Rejection: the error that the raw parser of the
/// target version reports for the text.
///
/// # Examples
///
/// ```
/// let source = "SELECT a, FROM t";
/// let lexed = pgtk_sql::lex(source);
/// let error = pgtk_sql::ast::Statement::parse(&mut lexed.input()).expect_err("PostgreSQL rejects it");
/// let postgres = pgtk_sql::rejection::postgres_error(source, &error);
/// assert_eq!(postgres.sqlstate(), "42601");
/// assert_eq!(postgres.message(), r#"syntax error at or near "FROM""#);
/// # #[cfg(feature = "spans")]
/// assert_eq!(postgres.position(), Some(11));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostgresError {
    sqlstate: &'static str,
    message: String,
    location: Option<usize>,
    position: Option<u32>,
}

impl PostgresError {
    /// A syntax error at the byte offset `location` of `source`, with the
    /// text of the token there, or at end of input when `token` is `None`.
    pub(crate) fn syntax(source: &str, location: usize, token: Option<&str>) -> Self {
        let what = if after_uescape(source, location) {
            // `base_yylex` reads the `UESCAPE` after a Unicode string or
            // identifier, and refuses a next token that is no string
            // (REL_17_11 parser.c 283).
            "UESCAPE must be followed by a simple string literal"
        } else {
            "syntax error"
        };
        let message = match token {
            Some(token) => format!("{what} at or near \"{token}\""),
            None => format!("{what} at end of input"),
        };
        Self::new(source, SYNTAX_ERROR, message, Some(location))
    }

    pub(crate) fn new(
        source: &str,
        sqlstate: &'static str,
        message: String,
        location: Option<usize>,
    ) -> Self {
        let position = location.map(|location| character_position(source, location));
        Self {
            sqlstate,
            message,
            location,
            position,
        }
    }

    /// The five-character SQLSTATE, for example `42601`.
    pub fn sqlstate(&self) -> &'static str {
        self.sqlstate
    }

    /// PostgreSQL's primary message, byte for byte.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// PostgreSQL's cursor position: the 1-based character index into the
    /// source text, when PostgreSQL reports one.
    pub fn position(&self) -> Option<u32> {
        self.position
    }

    /// The byte offset of the cursor position in the source text.
    pub fn location(&self) -> Option<usize> {
        self.location
    }
}

impl fmt::Display for PostgresError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.sqlstate, self.message)?;
        if let Some(position) = self.position {
            write!(formatter, " (at character {position})")?;
        }
        Ok(())
    }
}

impl std::error::Error for PostgresError {}

/// A Rejection: the error that PostgreSQL reports for a text that the raw
/// parser of the target version refuses (its PostgreSQL part), and the
/// Explanation that adds to it.
///
/// It dereferences to its PostgreSQL part.
///
/// # Examples
///
/// ```
/// use pgtk_sql::rejection::Rejection;
///
/// let source = "SELECT a, FROM t";
/// let lexed = pgtk_sql::lex(source);
/// let error = pgtk_sql::ast::Statement::parse(&mut lexed.input()).expect_err("PostgreSQL rejects it");
/// let rejection = Rejection::of(source, &error);
/// assert_eq!(rejection.sqlstate(), "42601");
/// assert_eq!(rejection.message(), r#"syntax error at or near "FROM""#);
/// # #[cfg(feature = "spans")] {
/// let label = rejection.explanation().primary_label().expect("a label");
/// assert_eq!(&source[label.span.clone()], "FROM");
/// # }
/// ```
#[derive(Clone, Debug, PartialEq, Eq, derive_more::Deref)]
pub struct Rejection {
    #[deref]
    postgres: PostgresError,
    explanation: Explanation,
}

impl Rejection {
    /// A Rejection of its two parts.
    pub fn new(postgres: PostgresError, explanation: Explanation) -> Self {
        Self {
            postgres,
            explanation,
        }
    }

    /// The Rejection of a failed parse of `source`, as [`postgres_error`]
    /// and [`explanation`] make its parts.
    pub fn of(source: &str, error: &ParseError) -> Self {
        Self::new(postgres_error(source, error), explanation(source, error))
    }

    /// The Rejection as a server of `version` reports it, for a server that is
    /// older than this build.
    ///
    /// Before 18, PostgreSQL gives no cursor position with some of the errors
    /// that its grammar raises, such as `unrecognized JSON encoding`. Three
    /// errors about constraints have another text in an older version. The
    /// older position of a second `LIMIT` or `OFFSET` clause, and of a wrong
    /// `VARIADIC` argument of an ordered-set aggregate, is not restored: these
    /// keep the position that this build gives.
    ///
    /// ```
    /// use pgtk_sql::TargetVersion;
    /// use pgtk_sql::rejection::Rejection;
    ///
    /// let source = "SELECT 1 FETCH FIRST 2 ROWS WITH TIES";
    /// let lexed = pgtk_sql::lex(source);
    /// let error = pgtk_sql::ast::Statement::parse(&mut lexed.input()).expect_err("PostgreSQL rejects it");
    /// let rejection = Rejection::of(source, &error).for_server(TargetVersion::Pg17);
    /// assert_eq!(rejection.message(), "WITH TIES cannot be specified without ORDER BY clause");
    /// assert_eq!(rejection.position(), None);
    /// ```
    #[must_use]
    pub fn for_server(mut self, version: crate::TargetVersion) -> Self {
        let before_18 = version < crate::TargetVersion::Pg18;
        if before_18 && self.postgres.message == "constraints cannot be altered to be NOT VALID" {
            self.postgres.message = "FOREIGN KEY constraints cannot be marked NOT VALID".to_owned();
        }
        if version < crate::TargetVersion::Pg19
            && let Some(rest) = self.postgres.message.strip_prefix("constraint triggers ")
        {
            self.postgres.message = format!("TRIGGER constraints {rest}");
        }
        let message = self.postgres.message.as_str();
        let positioned_from_18 = message == "WITH TIES cannot be specified without ORDER BY clause"
            || message == "SKIP LOCKED and WITH TIES options cannot be used together"
            || message == "OUT and INOUT arguments aren't allowed in TABLE functions"
            || message.starts_with("unrecognized partitioning strategy \"")
            || message.starts_with("unrecognized JSON encoding: ")
            || message.contains(" constraints cannot be marked ");
        if before_18 && positioned_from_18 {
            self.postgres.location = None;
            self.postgres.position = None;
        }
        self
    }

    /// The PostgreSQL part: what PostgreSQL reports, exactly.
    pub fn postgres(&self) -> &PostgresError {
        &self.postgres
    }

    /// The Explanation: what PostgreSQL does not say.
    pub fn explanation(&self) -> &Explanation {
        &self.explanation
    }

    /// The two parts.
    pub fn into_parts(self) -> (PostgresError, Explanation) {
        (self.postgres, self.explanation)
    }
}

/// PostgreSQL's primary message, byte for byte. The SQLSTATE and the cursor
/// position are in [`PostgresError`]'s `Display`.
impl fmt::Display for Rejection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.postgres.message())
    }
}

impl std::error::Error for Rejection {}

/// A Rejection as a miette Diagnostic, with the `miette` feature: the
/// SQLSTATE is the code, PostgreSQL's message is the message, and the labels,
/// notes and help are the Explanation's. The spans are byte ranges in the
/// source text, so give the report the source:
///
/// ```
/// use pgtk_sql::rejection::Rejection;
///
/// let source = "SELECT a, FROM t";
/// let lexed = pgtk_sql::lex(source);
/// let error = pgtk_sql::ast::Statement::parse(&mut lexed.input()).expect_err("PostgreSQL rejects it");
/// let report = miette::Report::new(Rejection::of(source, &error)).with_source_code(source);
/// assert_eq!(report.code().map(|code| code.to_string()).as_deref(), Some("42601"));
/// assert_eq!(report.to_string(), r#"syntax error at or near "FROM""#);
/// ```
#[cfg(feature = "miette")]
impl miette::Diagnostic for Rejection {
    fn code<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new(self.postgres.sqlstate()))
    }

    fn severity(&self) -> Option<miette::Severity> {
        Some(miette::Severity::Error)
    }

    fn help<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        self.explanation
            .help_lines()
            .map(|help| Box::new(help) as Box<dyn fmt::Display>)
    }

    /// The labels of the Explanation, or PostgreSQL's cursor with no text
    /// when the Explanation has none.
    fn labels(&self) -> Option<Box<dyn Iterator<Item = miette::LabeledSpan> + '_>> {
        if self.explanation.labels.is_empty() {
            let location = self.postgres.location()?;
            return Some(Box::new(std::iter::once(
                miette::LabeledSpan::new_primary_with_span(None, location..location),
            )));
        }
        Some(Box::new(self.explanation.labeled_spans()))
    }

    fn related<'a>(&'a self) -> Option<Box<dyn Iterator<Item = &'a dyn miette::Diagnostic> + 'a>> {
        let advice = self.explanation.notes_advice()?;
        Some(Box::new(std::iter::once(advice)))
    }
}

/// Whether the two tokens before the byte offset `location` are a `U&'...'`
/// string or a `U&"..."` identifier and `UESCAPE`.
fn after_uescape(source: &str, location: usize) -> bool {
    let lexed = crate::lex(source);
    let before = lexed
        .tokens()
        .filter(|token| (token.span().end() as usize) <= location)
        .map(|token| &source[token.span().range()])
        .collect::<Vec<_>>();
    match before.as_slice() {
        [.., literal, uescape] => {
            uescape.eq_ignore_ascii_case("UESCAPE")
                && literal.len() > 2
                && literal.as_bytes()[..2].eq_ignore_ascii_case(b"U&")
        }
        _ => false,
    }
}

/// PostgreSQL's 1-based character position of the byte offset `location`.
fn character_position(source: &str, location: usize) -> u32 {
    let prefix = source.get(..location).unwrap_or(source);
    u32::try_from(prefix.chars().count() + 1).unwrap_or(u32::MAX)
}

/// The PostgreSQL part of a failed parse of `source`, the complete text that
/// PostgreSQL parses.
///
/// `error` is the error of a parse of tokens that [`crate::lex`] made from
/// `source`, through any parse entry point. A parse that keeps no spans
/// (without the `spans` feature) gives no cursor position, and the text of
/// the token is not known, so a syntax error names no token.
pub fn postgres_error(source: &str, error: &ParseError) -> PostgresError {
    let span = error.span();
    let located = span != recursa::Span::SYNTHETIC;
    let start = span.start() as usize;
    match error.kind() {
        ParseErrorKind::DeclaredRejection => declared(source, error, located),
        ParseErrorKind::UnexpectedEof if located => PostgresError::syntax(source, start, None),
        ParseErrorKind::UnexpectedEof => PostgresError::new(
            source,
            SYNTAX_ERROR,
            "syntax error at end of input".to_owned(),
            None,
        ),
        ParseErrorKind::LexicalError if located => lexical(source, start),
        ParseErrorKind::UnexpectedToken
        | ParseErrorKind::LexicalError
        | ParseErrorKind::InvalidTokenSpan
        | ParseErrorKind::GrammarMismatch => match source.get(span.range()) {
            Some(token) if located => PostgresError::syntax(source, start, Some(token)),
            _ => PostgresError::new(source, SYNTAX_ERROR, "syntax error".to_owned(), None),
        },
    }
}

/// The Explanation of a failed parse of `source`: what PostgreSQL does not
/// say about the error.
///
/// For a syntax error, it is a label on the token at the error that names
/// the tokens the grammar expects there, in words. For a lexical error, it is
/// a label on the text that does not lex. For a declared rejection, it is a
/// label on the item that the rule refuses.
///
/// `error` is the error of a parse of tokens that [`crate::lex`] made from
/// `source`. A parse that keeps no spans (without the `spans` feature) gives
/// an empty Explanation, because it does not know where the error is.
///
/// ```
/// let source = "SELECT * FROM t WHERE";
/// let lexed = pgtk_sql::lex(source);
/// let error = pgtk_sql::ast::Statement::parse(&mut lexed.input()).expect_err("PostgreSQL rejects it");
/// let explanation = pgtk_sql::rejection::explanation(source, &error);
/// # #[cfg(feature = "spans")] {
/// let label = explanation.primary_label().expect("a label");
/// assert_eq!(label.span, 21..21); // the end of input
/// assert_eq!(label.text, "expected an expression");
/// # }
/// ```
pub fn explanation(source: &str, error: &ParseError) -> Explanation {
    let span = error.span();
    if span == recursa::Span::SYNTHETIC {
        return Explanation::default();
    }
    let failure = match error.kind() {
        ParseErrorKind::UnexpectedEof => Failure::EndOfInput,
        ParseErrorKind::LexicalError => Failure::Lexical,
        ParseErrorKind::DeclaredRejection => Failure::Declared,
        ParseErrorKind::UnexpectedToken
        | ParseErrorKind::InvalidTokenSpan
        | ParseErrorKind::GrammarMismatch => Failure::Unexpected,
    };
    let expected = error.expected().collect::<Vec<_>>();
    explain(source, failure, span.range(), error.found(), &expected)
}

/// How a parse failed, as its Explanation tells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    /// A token that the grammar does not expect.
    Unexpected,
    /// The end of input, where the grammar expects more.
    EndOfInput,
    /// A text that does not lex.
    Lexical,
    /// An item that a declared rejection rule refuses.
    Declared,
}

/// The most expected tokens that a label names. When the grammar expects
/// more, a note names them all.
const LABEL_EXPECTED: usize = 5;

/// The Explanation of a parse that failed with `failure` at the byte range
/// `span` of `source`, on the token kind `found`, where the grammar expects
/// the atoms `expected`.
pub(crate) fn explain(
    source: &str,
    failure: Failure,
    span: Range<usize>,
    found: Option<&str>,
    expected: &[&str],
) -> Explanation {
    let expected_words = crate::explanation::expected_in_words(expected);
    let disjunction = crate::explanation::disjunction;
    match failure {
        Failure::Unexpected | Failure::EndOfInput => {
            let span = if failure == Failure::EndOfInput {
                span.start..span.start
            } else {
                span
            };
            let mut explanation = Explanation::default();
            // A misspelled keyword: the expected keywords near the word.
            let token = source.get(span.clone()).unwrap_or("");
            let is_keyword = found.is_some_and(|found| found.starts_with("fixed:"));
            if !is_keyword
                && !token.is_empty()
                && token.chars().all(|c| c.is_ascii_alphabetic() || c == '_')
            {
                let keywords = expected
                    .iter()
                    .filter_map(|atom| atom.strip_prefix("fixed:"));
                let near = crate::explanation::nearest(&token.to_ascii_uppercase(), keywords);
                if !near.is_empty() {
                    explanation = explanation.with_help(format!(
                        "did you mean {}?",
                        crate::explanation::quoted_list(&near, "or")
                    ));
                }
            }
            let crate::explanation::Expected { words, keywords } = expected_words;
            let all: Vec<String> = words.iter().chain(&keywords).cloned().collect();
            let label = if all.is_empty() {
                if span.is_empty() {
                    "the statement ends here".to_owned()
                } else {
                    "not expected here".to_owned()
                }
            } else if all.len() <= LABEL_EXPECTED {
                format!("expected {}", disjunction(&all))
            } else if !words.is_empty() && words.len() < LABEL_EXPECTED {
                explanation = explanation.with_note(format!(
                    "the keywords expected here are {}",
                    keywords.join(", ")
                ));
                let mut words = words;
                words.push("a keyword".to_owned());
                format!("expected {}", disjunction(&words))
            } else {
                explanation = explanation.with_note(format!("expected here: {}", all.join(", ")));
                if span.is_empty() {
                    "the statement ends here".to_owned()
                } else {
                    "not expected here".to_owned()
                }
            };
            // The primary label comes first.
            Explanation {
                labels: vec![Label::primary(span, label)],
                ..explanation
            }
        }
        Failure::Lexical => {
            // An unterminated comment, string or identifier runs to the end
            // of input.
            if lexical(source, span.start)
                .message()
                .starts_with("unterminated")
            {
                Explanation::default().with_label(Label::primary(
                    span.start..source.len(),
                    "not closed before the end of input",
                ))
            } else {
                Explanation::default().with_label(Label::primary(span, ""))
            }
        }
        Failure::Declared => Explanation::default().with_label(Label::primary(span, "")),
    }
}

/// The PostgreSQL part of a declared rejection.
fn declared(source: &str, error: &ParseError, located: bool) -> PostgresError {
    let span = located.then(|| error.span().range());
    let Some(note) = error.rejection() else {
        return PostgresError::new(
            source,
            SYNTAX_ERROR,
            error.to_string(),
            span.map(|span| span.start),
        );
    };
    declared_error(
        source,
        note.code().unwrap_or(SYNTAX_ERROR),
        note.message(),
        span,
    )
}

/// The PostgreSQL part of a declared rejection with the SQLSTATE `sqlstate`
/// and the message `message` of its rule, over the byte range `span` of
/// `source`: the item that the rule refuses.
///
/// The message of a rule is fixed text. Where the `ereport` of `gram.y`
/// formats a value into its message, or reports the error the way a syntax
/// error is reported, this gives the text that PostgreSQL gives.
pub(crate) fn declared_error(
    source: &str,
    sqlstate: &'static str,
    message: &str,
    span: Option<std::ops::Range<usize>>,
) -> PostgresError {
    let Some(span) = span else {
        return PostgresError::new(source, sqlstate, message.to_owned(), None);
    };
    let start = span.start;
    if let Some(error) = unicode_escape(source, start, message) {
        return error;
    }
    let message = match message {
        // `parser_yyerror` in the action of `TriggerEvents OR
        // TriggerOneEvent` (REL_17_11 gram.y 6131): a syntax error at the
        // token after the event, which the parser holds when it reduces.
        //
        // The parser reduces `INSERT`, `DELETE` and `TRUNCATE` with no
        // lookahead, so it holds the event's own last token. It needs the
        // next token to end `UPDATE` or `UPDATE OF columnList`.
        "duplicate trigger events specified" => {
            let last = tokens_in(source, &span).pop();
            let (location, token) = match last {
                Some((text, range))
                    if ["INSERT", "DELETE", "TRUNCATE"]
                        .iter()
                        .any(|word| text.eq_ignore_ascii_case(word)) =>
                {
                    (range.start, Some(text))
                }
                _ => token_at_or_after(source, span.end),
            };
            let message = match token {
                Some(token) => format!("{message} at or near \"{token}\""),
                None => format!("{message} at end of input"),
            };
            return PostgresError::new(source, sqlstate, message, Some(location));
        }
        // `parser_yyerror` after the `UESCAPE` of a Unicode string or
        // identifier, in `base_yylex` (REL_17_11 parser.c 300).
        "invalid Unicode escape character" => {
            let token = first_token(source, start).unwrap_or("");
            format!("{message} at or near \"{token}\"")
        }
        // `insertSelectOptions` reports these at `optionLoc`, the `WITH` of
        // `WITH TIES` (REL_17_11 gram.y 18913 and 18924).
        // Before 18 the error has no position: PostgreSQL 15 and 17 report
        // none for it.
        "WITH TIES cannot be specified without ORDER BY clause"
        | "SKIP LOCKED and WITH TIES options cannot be used together" => {
            let location = if cfg!(feature = "since-pg18") {
                Some(with_ties(source, span).unwrap_or(start))
            } else {
                None
            };
            return PostgresError::new(source, sqlstate, message.to_owned(), location);
        }
        // `insertSelectOptions` reports a second `ORDER BY` at its first
        // expression (REL_17_11 gram.y 18881).
        "multiple ORDER BY clauses not allowed" => {
            let tokens = tokens_in(source, &span);
            let location = expression_position(&tokens, 2);
            return PostgresError::new(source, sqlstate, message.to_owned(), location);
        }
        // `insertSelectOptions` reports a second limit or offset at the
        // clause from 18, and at its expression before. A locking clause or
        // `FOR READ ONLY` can come before the clause in the span.
        "multiple LIMIT clauses not allowed" => {
            let location = limit_position(source, span, &["LIMIT", "FETCH"]);
            return PostgresError::new(source, sqlstate, message.to_owned(), location);
        }
        "multiple OFFSET clauses not allowed" => {
            let location = limit_position(source, span, &["OFFSET"]);
            return PostgresError::new(source, sqlstate, message.to_owned(), location);
        }
        // `makeOrderedSetArgs` reports the first aggregated argument, from 18
        // at its `FunctionParameter.location` (REL_18_6 gram.y 19007). Before
        // 18 a FunctionParameter has no location, so the error has no
        // position (REL_17_11 gram.y 18844).
        "an ordered-set aggregate with a VARIADIC direct argument must have one VARIADIC \
         aggregated argument of the same data type" => {
            let location = if cfg!(feature = "since-pg18") {
                after_order_by(source, span)
            } else {
                // The position before 18 is the type of that argument.
                first_ordered_type(source, span)
            };
            return PostgresError::new(source, sqlstate, message.to_owned(), location);
        }
        // The action of `func_name '(' func_arg_list opt_sort_clause ')'
        // Sconst` reports the first named argument, or the sort clause
        // (REL_17_11 gram.y 17250 and 17257).
        "type modifier cannot have parameter name" => {
            let location = named_argument(source, &span).unwrap_or(start);
            return PostgresError::new(source, sqlstate, message.to_owned(), Some(location));
        }
        "type modifier cannot have ORDER BY" => {
            let location = argument_tokens(source, &span)
                .into_iter()
                .find(|(text, _)| text.eq_ignore_ascii_case("ORDER"))
                .map_or(start, |(_, range)| range.start);
            return PostgresError::new(source, sqlstate, message.to_owned(), Some(location));
        }
        // `mergeTableFuncParameters` reports the first OUT or INOUT argument,
        // from 18 at its location (REL_18_6 gram.y 19296), and with no
        // position before 18 (REL_17_11 gram.y 19129).
        "OUT and INOUT arguments aren't allowed in TABLE functions" => {
            let location = if cfg!(feature = "since-pg18") {
                output_argument(source, span)
            } else {
                None
            };
            return PostgresError::new(source, sqlstate, message.to_owned(), location);
        }
        // These `ereport`s have no position before 18 (REL_17_11 gram.y
        // 16926 and 19361).
        "unrecognized partitioning strategy" | "unrecognized JSON encoding" => {
            let text = if message == "unrecognized JSON encoding" {
                format!("{message}: {}", folded_name(source, start))
            } else {
                format!("{message} \"{}\"", folded_name(source, start))
            };
            let location = cfg!(feature = "since-pg18").then_some(start);
            return PostgresError::new(source, sqlstate, text, location);
        }
        "WHERE clause not allowed with COPY TO" => {
            let location = keyword_position(source, span, &["WHERE"]);
            return PostgresError::new(source, sqlstate, message.to_owned(), location);
        }
        "CREATE SCHEMA IF NOT EXISTS cannot include schema elements" => {
            let location = keyword_position(source, span, &["CREATE", "GRANT"]);
            return PostgresError::new(source, sqlstate, message.to_owned(), location);
        }
        // The position is the closing parenthesis (`parser_errposition(@3)`).
        "missing argument" => {
            return PostgresError::new(source, sqlstate, message.to_owned(), Some(span.end - 1));
        }
        // The position is `generated_when`, the word after `GENERATED`.
        "for a generated column, GENERATED ALWAYS must be specified" => {
            let location = tokens_in(source, &span)
                .get(1)
                .map_or(start, |(_, range)| range.start);
            return PostgresError::new(source, sqlstate, message.to_owned(), Some(location));
        }
        // `key_update` reports its first word, the `ON` of `ON UPDATE`.
        "a column list with SET NULL is only supported for ON DELETE actions"
        | "a column list with SET DEFAULT is only supported for ON DELETE actions" => {
            let location = tokens_in(source, &(0..start))
                .iter()
                .rfind(|(text, _)| text.eq_ignore_ascii_case("ON"))
                .map_or(start, |(_, range)| range.start);
            return PostgresError::new(source, sqlstate, message.to_owned(), Some(location));
        }
        "invalid publication object list"
        | "invalid table name"
        | "invalid schema name"
        | "WHERE clause not allowed for schema"
        | "column specification not allowed for schema" => {
            let location = publication_object_position(source, span);
            return PostgresError::new(source, sqlstate, message.to_owned(), Some(location));
        }
        _ if message == "constraints cannot be altered to be NOT VALID"
            || message.contains("constraints cannot be marked ")
            || message.starts_with("constraint triggers cannot be marked ") =>
        {
            // Before 18 the list has no location (REL_17_11 gram.y 73-79,
            // `YYLLOC_DEFAULT`).
            let location =
                cfg!(feature = "since-pg18").then(|| constraint_attributes_start(source, start));
            return PostgresError::new(source, sqlstate, message.to_owned(), location);
        }
        // The `ereport`s that format the name that they refuse.
        "unrecognized row security option" => {
            format!("{message} \"{}\"", folded_name(source, start))
        }
        "unrecognized column option" => {
            format!("{message} \"{}\"", folded_name(source, start))
        }
        "option name cannot be used in XMLTABLE" => format!(
            "option name \"{}\" cannot be used in XMLTABLE",
            folded_name(source, start)
        ),
        _ => message.to_owned(),
    };
    PostgresError::new(source, sqlstate, message, Some(start))
}

/// The byte offset of the first word of `span`, outside parentheses, that is
/// one of `keywords`.
fn keyword_position(
    source: &str,
    span: std::ops::Range<usize>,
    keywords: &[&str],
) -> Option<usize> {
    clause_tokens(source, span, keywords)
        .first()
        .map(|(_, range)| range.start)
}

/// The position that PostgreSQL reports for a publication object that it
/// refuses.
///
/// For `ALL TABLES` and `ALL SEQUENCES` it is the first object that repeats a
/// kind. For another object it is its first word, but gram.y sets no location
/// for `ONLY name` and `name *`, and reports the start of the statement
/// (REL_17_11 gram.y 10626).
fn publication_object_position(source: &str, span: std::ops::Range<usize>) -> usize {
    let start = span.start;
    let mut depth = 0_usize;
    let mut tokens = tokens_in(source, &span);
    tokens.retain(|(text, _)| match *text {
        "(" => {
            depth += 1;
            depth == 1
        }
        ")" => {
            depth = depth.saturating_sub(1);
            false
        }
        _ => depth == 0,
    });
    let is = |index: usize, word: &str| {
        tokens
            .get(index)
            .is_some_and(|(text, _)| text.eq_ignore_ascii_case(word))
    };
    if is(0, "ALL") {
        let mut seen = Vec::new();
        for index in (0..tokens.len()).filter(|index| is(*index, "ALL")) {
            let tables = is(index + 1, "TABLES");
            if seen.contains(&tables) {
                return tokens[index].1.start;
            }
            seen.push(tables);
        }
        return start;
    }
    let first = tokens
        .iter()
        .position(|(text, _)| [",", "(", "*"].contains(text) || text.eq_ignore_ascii_case("WHERE"));
    let star = first.is_some_and(|index| tokens[index].0 == "*");
    if is(0, "ONLY") || star { 0 } else { start }
}

/// The start of the `ConstraintAttributeSpec` that holds the attribute at
/// `at`: `processCASbits` reports the list, not the attribute.
fn constraint_attributes_start(source: &str, at: usize) -> usize {
    const WORDS: &[&str] = &[
        "NOT",
        "DEFERRABLE",
        "INITIALLY",
        "IMMEDIATE",
        "DEFERRED",
        "VALID",
        "NO",
        "INHERIT",
        "ENFORCED",
    ];
    let tokens = tokens_in(source, &(0..at));
    let mut start = at;
    for (index, (text, range)) in tokens.iter().enumerate().rev() {
        // The word after `CONSTRAINT` is a name.
        let name = index > 0 && tokens[index - 1].0.eq_ignore_ascii_case("CONSTRAINT");
        let attribute = WORDS.iter().any(|word| text.eq_ignore_ascii_case(word));
        if name || !attribute {
            break;
        }
        start = range.start;
    }
    start
}

/// The byte offset of the `WITH` of the first `WITH TIES` in `span` that no
/// parenthesis holds.
fn with_ties(source: &str, span: std::ops::Range<usize>) -> Option<usize> {
    let lexed = crate::lex(source);
    let tokens = lexed
        .tokens()
        .filter(|token| {
            let range = token.span().range();
            range.start >= span.start && range.end <= span.end
        })
        .map(|token| (token.kind(), token.span().range()))
        .collect::<Vec<_>>();
    let mut depth = 0_usize;
    for (index, (kind, range)) in tokens.iter().enumerate() {
        match *kind {
            crate::TokenKind::LPAREN => depth += 1,
            crate::TokenKind::RPAREN => depth = depth.saturating_sub(1),
            _ if depth == 0
                && source[range.clone()].eq_ignore_ascii_case("WITH")
                && tokens
                    .get(index + 1)
                    .is_some_and(|(_, next)| source[next.clone()].eq_ignore_ascii_case("TIES")) =>
            {
                return Some(range.start);
            }
            _ => {}
        }
    }
    None
}

/// The tokens of `source` inside `span`, with their byte ranges.
fn tokens_in<'s>(
    source: &'s str,
    span: &std::ops::Range<usize>,
) -> Vec<(&'s str, std::ops::Range<usize>)> {
    let lexed = crate::lex(source);
    lexed
        .tokens()
        .map(|token| token.span().range())
        .filter(|range| range.start >= span.start && range.end <= span.end)
        .map(|range| (&source[range.clone()], range))
        .collect()
}

/// The tokens of `span` from the first top-level token that is one of
/// `keywords`.
fn clause_tokens<'s>(
    source: &'s str,
    span: std::ops::Range<usize>,
    keywords: &[&str],
) -> Vec<(&'s str, std::ops::Range<usize>)> {
    let mut depth = 0_usize;
    let tokens = tokens_in(source, &span);
    let start = tokens.iter().position(|(text, _)| {
        match *text {
            "(" => depth += 1,
            ")" => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0
            && keywords
                .iter()
                .any(|keyword| text.eq_ignore_ascii_case(keyword))
    });
    start.map_or_else(Vec::new, |start| tokens[start..].to_vec())
}

/// The position of a second `LIMIT`, `FETCH` or `OFFSET` clause that
/// `insertSelectOptions` refuses. From 18 it is the first keyword of the
/// clause. Before 18 it is the location of the expression of the clause, and
/// there is none for `FETCH FIRST ROWS ONLY`.
fn limit_position(source: &str, span: std::ops::Range<usize>, keywords: &[&str]) -> Option<usize> {
    let tokens = clause_tokens(source, span, keywords);
    let first = tokens.first()?;
    if cfg!(feature = "since-pg18") {
        return Some(first.1.start);
    }
    let mut index = 1;
    if first.0.eq_ignore_ascii_case("FETCH") {
        if tokens.get(index).is_some_and(|(text, _)| {
            text.eq_ignore_ascii_case("FIRST") || text.eq_ignore_ascii_case("NEXT")
        }) {
            index += 1;
        }
        if tokens.get(index).is_some_and(|(text, _)| {
            text.eq_ignore_ascii_case("ROW") || text.eq_ignore_ascii_case("ROWS")
        }) {
            return None;
        }
    }
    expression_position(&tokens, index)
}

/// The location of the expression that starts at `tokens[index]`: its first
/// token, which is the location PostgreSQL gives to most expressions. It
/// gives none to a subscript or a field selection, such as `a[1]`, and this
/// gives the first token for those too.
///
/// A parenthesis adds no node to the expression, so its location is that of
/// what the parentheses hold, except for a subquery and a row.
fn expression_position(
    tokens: &[(&str, std::ops::Range<usize>)],
    mut index: usize,
) -> Option<usize> {
    while tokens.get(index).is_some_and(|(text, _)| *text == "(")
        && !is_parenthesized_query(tokens, index)
        && !is_implicit_row(tokens, index)
    {
        index += 1;
    }
    tokens.get(index).map(|(_, range)| range.start)
}

/// The index of the parenthesis that closes the one at `tokens[open]`.
fn closing_parenthesis(tokens: &[(&str, std::ops::Range<usize>)], open: usize) -> Option<usize> {
    let mut depth = 0_usize;
    (open..tokens.len()).find(|index| {
        match tokens[*index].0 {
            "(" => depth += 1,
            ")" => depth -= 1,
            _ => {}
        }
        depth == 0
    })
}

/// Reports whether the parenthesis at `tokens[open]` holds a query, which can
/// have parentheses of its own: `((SELECT 1) UNION SELECT 2)`.
fn is_parenthesized_query(tokens: &[(&str, std::ops::Range<usize>)], open: usize) -> bool {
    let is_one_of = |index: usize, words: &[&str]| {
        tokens
            .get(index)
            .is_some_and(|(text, _)| words.iter().any(|word| text.eq_ignore_ascii_case(word)))
    };
    if is_one_of(open + 1, &["SELECT", "WITH", "VALUES", "TABLE"]) {
        return true;
    }
    is_one_of(open + 1, &["("])
        && is_parenthesized_query(tokens, open + 1)
        && closing_parenthesis(tokens, open + 1).is_some_and(|close| {
            is_one_of(
                close + 1,
                &[
                    ")",
                    "UNION",
                    "INTERSECT",
                    "EXCEPT",
                    "ORDER",
                    "LIMIT",
                    "OFFSET",
                    "FETCH",
                    "FOR",
                ],
            )
        })
}

/// Reports whether the parenthesis at `tokens[open]` holds a row without the
/// word `ROW`, such as `(1, 2)`.
fn is_implicit_row(tokens: &[(&str, std::ops::Range<usize>)], open: usize) -> bool {
    let Some(close) = closing_parenthesis(tokens, open) else {
        return false;
    };
    let mut depth = 0_usize;
    tokens[open + 1..close].iter().any(|(text, _)| {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && *text == ","
    })
}

/// The byte offset of the type of the first aggregated argument of an
/// ordered-set aggregate, the position that PostgreSQL before 18 reports.
///
/// The argument is `[mode] [name] type` or `name mode type`. A name comes
/// before the type when a further word follows that cannot continue a type
/// name.
fn first_ordered_type(source: &str, span: std::ops::Range<usize>) -> Option<usize> {
    let tokens = tokens_in(source, &span);
    let order = tokens.windows(2).position(|window| {
        window[0].0.eq_ignore_ascii_case("ORDER") && window[1].0.eq_ignore_ascii_case("BY")
    })?;
    let mut depth = 0_usize;
    let mut argument = Vec::new();
    for (text, range) in &tokens[order + 2..] {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" if depth > 0 => depth -= 1,
            "," | ")" if depth == 0 => break,
            _ => {}
        }
        argument.push((*text, range.start));
    }
    // `U&"..." UESCAPE 'c'` is one word.
    while let Some(name) = argument.windows(3).position(|window| {
        window[0].0.to_ascii_lowercase().starts_with("u&\"")
            && window[1].0.eq_ignore_ascii_case("UESCAPE")
    }) {
        argument.drain(name + 1..name + 3);
    }
    let is_mode =
        |text: &str| text.eq_ignore_ascii_case("IN") || text.eq_ignore_ascii_case("VARIADIC");
    let mut rest = &argument[..];
    if rest.len() > 1 && !is_mode(rest[0].0) && is_mode(rest[1].0) {
        // `name mode type`.
        return type_location(&rest[2..]);
    }
    if rest.first().is_some_and(|(text, _)| is_mode(text)) {
        rest = &rest[1..];
    }
    // `name type` or `type`: the first word is a name when the second word
    // starts a type of its own.
    let continues = |first: &str, second: &str| {
        matches!(second, "(" | "." | "[" | "%")
            || second.eq_ignore_ascii_case("ARRAY")
            || [
                ("DOUBLE", "PRECISION"),
                ("NATIONAL", "CHAR"),
                ("NATIONAL", "CHARACTER"),
                ("CHAR", "VARYING"),
                ("NCHAR", "VARYING"),
                ("CHARACTER", "VARYING"),
                ("BIT", "VARYING"),
                ("TIME", "WITH"),
                ("TIME", "WITHOUT"),
                ("TIMESTAMP", "WITH"),
                ("TIMESTAMP", "WITHOUT"),
                ("INTERVAL", "YEAR"),
                ("INTERVAL", "MONTH"),
                ("INTERVAL", "DAY"),
                ("INTERVAL", "HOUR"),
                ("INTERVAL", "MINUTE"),
                ("INTERVAL", "SECOND"),
            ]
            .iter()
            .any(|(a, b)| first.eq_ignore_ascii_case(a) && second.eq_ignore_ascii_case(b))
    };
    match rest {
        [(first, _), (second, _), ..] if !continues(first, second) => type_location(&rest[1..]),
        _ => type_location(rest),
    }
}

/// The location of the type that starts `tokens`. gram.y gives `SETOF type`
/// the location of the type, not that of the `SETOF` (REL_17_11 gram.y
/// `Typename` and `func_type`).
fn type_location(tokens: &[(&str, usize)]) -> Option<usize> {
    let setof = tokens
        .first()
        .is_some_and(|(text, _)| text.eq_ignore_ascii_case("SETOF"));
    tokens.get(usize::from(setof)).map(|(_, start)| *start)
}

/// The tokens of the argument list in `span` that no inner parenthesis or
/// bracket holds. The span can include the parentheses of the list.
fn argument_tokens<'s>(
    source: &'s str,
    span: &std::ops::Range<usize>,
) -> Vec<(&'s str, std::ops::Range<usize>)> {
    let tokens = tokens_in(source, span);
    let whole = match tokens.as_slice() {
        // The first `(` closes at the end only when it opens the list.
        [(first, _), .., (last, _)] if *first == "(" && *last == ")" => {
            let mut depth = 0_usize;
            let close = tokens.iter().position(|(text, _)| {
                match *text {
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    _ => {}
                }
                depth == 0
            });
            close == Some(tokens.len() - 1)
        }
        _ => false,
    };
    let list = if whole {
        &tokens[1..tokens.len() - 1]
    } else {
        &tokens[..]
    };
    let mut depth = 0_usize;
    let mut top = Vec::new();
    for (text, range) in list {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            _ if depth == 0 => top.push((*text, range.clone())),
            _ => {}
        }
    }
    top
}

/// The byte offset of the first `name := value` or `name => value` of the
/// argument list in `span`.
fn named_argument(source: &str, span: &std::ops::Range<usize>) -> Option<usize> {
    let tokens = argument_tokens(source, span);
    tokens
        .windows(2)
        .find(|window| matches!(window[1].0, ":=" | "=>"))
        .map(|window| window[0].1.start)
}

/// The byte offset of the token after the first `ORDER BY` in `span`.
fn after_order_by(source: &str, span: std::ops::Range<usize>) -> Option<usize> {
    let tokens = tokens_in(source, &span);
    tokens.windows(3).find_map(|window| {
        (window[0].0.eq_ignore_ascii_case("ORDER") && window[1].0.eq_ignore_ascii_case("BY"))
            .then(|| window[2].1.start)
    })
}

/// The byte offset of the first argument of the first argument list in
/// `span` whose mode is `OUT`, `INOUT` or `IN OUT`. The mode comes before or
/// after the name of the argument.
fn output_argument(source: &str, span: std::ops::Range<usize>) -> Option<usize> {
    let tokens = tokens_in(source, &span);
    let open = tokens.iter().position(|(text, _)| *text == "(")?;
    let mut depth = 0_usize;
    let mut argument: Vec<&str> = Vec::new();
    let mut argument_start = None;
    for (text, range) in &tokens[open + 1..] {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" if depth > 0 => depth -= 1,
            "," | ")" if depth == 0 => {
                // `name IN OUT type` has the `OUT` in the third place. In any
                // other argument the third word can be part of a default.
                let words = match argument.get(1) {
                    Some(word) if word.eq_ignore_ascii_case("IN") => 3,
                    _ => 2,
                };
                let output = argument.iter().take(words).any(|word| {
                    word.eq_ignore_ascii_case("OUT") || word.eq_ignore_ascii_case("INOUT")
                });
                if output {
                    return argument_start;
                }
                if *text == ")" {
                    return None;
                }
                argument.clear();
                argument_start = None;
                continue;
            }
            _ => {}
        }
        argument_start.get_or_insert(range.start);
        argument.push(text);
    }
    None
}

/// The text of the first token of `source` at or after the byte offset
/// `start`.
fn first_token(source: &str, start: usize) -> Option<&str> {
    match token_at_or_after(source, start) {
        (_, Some(token)) => Some(token),
        (_, None) => None,
    }
}

/// The byte offset and the text of the first token of `source` at or after
/// the byte offset `start`, or the end of `source` and `None`.
fn token_at_or_after(source: &str, start: usize) -> (usize, Option<&str>) {
    let lexed = crate::lex(source);
    lexed
        .tokens()
        .find(|token| token.span().start() as usize >= start)
        .map_or((source.len(), None), |token| {
            (
                token.span().start() as usize,
                Some(&source[token.span().range()]),
            )
        })
}

/// The name that the identifier at `start` makes, as `scan.l` folds it.
fn folded_name(source: &str, start: usize) -> String {
    let token = first_token(source, start).unwrap_or("");
    crate::ident::fold_identifier(token)
        .map_or_else(|_| token.to_owned(), |folded| folded.name.into_owned())
}

/// The error of a Unicode escape in the literal at `start`, which a declared
/// rejection with the message `message` refuses.
///
/// pgtk-sql checks the escapes of a literal after it parses the literal.
/// PostgreSQL checks them as it reads them, and reports the escape that
/// fails: `parser.c` (`str_udeescape`) for a `U&'...'` string or a `U&"..."`
/// identifier, and `scan.l` for an `E'...'` string. This reads the escapes
/// again to find that escape.
fn unicode_escape(source: &str, start: usize, message: &str) -> Option<PostgresError> {
    if !matches!(
        message,
        "invalid Unicode escape"
            | "invalid Unicode escape value"
            | "invalid Unicode surrogate pair"
    ) {
        return None;
    }
    let rest = &source[start..];
    let bytes = rest.as_bytes();
    if bytes.len() > 2 && bytes[..2].eq_ignore_ascii_case(b"U&") && matches!(bytes[2], b'\'' | b'"')
    {
        unicode_string_escape(source, start)
    } else if bytes.len() > 1 && matches!(bytes[0], b'E' | b'e') && bytes[1] == b'\'' {
        escape_string_escape(source, start)
    } else {
        None
    }
}

/// `str_udeescape` of `parser.c` over the `U&'...'` string or `U&"..."`
/// identifier at `start`.
fn unicode_string_escape(source: &str, start: usize) -> Option<PostgresError> {
    let rest = &source[start..];
    let quote = rest.as_bytes()[2];
    // The value of the literal, as the scanner gives it to `str_udeescape`:
    // a doubled quote is one quote.
    let mut value = Vec::new();
    let mut index = 3;
    let bytes = rest.as_bytes();
    loop {
        match bytes.get(index) {
            None => return None,
            Some(&byte) if byte == quote => {
                if bytes.get(index + 1) == Some(&quote) {
                    value.push(quote);
                    index += 2;
                } else {
                    index += 1;
                    break;
                }
            }
            Some(&byte) => {
                value.push(byte);
                index += 1;
            }
        }
    }
    let escape = uescape_character(&rest[index..]).unwrap_or(b'\\');
    // `in - str + position + 3`: the offset in the value, after the `U&'`.
    let error = |message: &str, offset: usize| {
        Some(PostgresError::new(
            source,
            SYNTAX_ERROR,
            message.to_owned(),
            Some(start + 3 + offset),
        ))
    };
    let pair = |offset: usize| error("invalid Unicode surrogate pair", offset);
    let hex = |from: usize, count: usize| -> Option<u32> {
        let digits = value.get(from..from + count)?;
        if !digits.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    };
    let mut pair_first = false;
    let mut index = 0;
    while index < value.len() {
        if value[index] != escape {
            if pair_first {
                return pair(index);
            }
            index += 1;
            continue;
        }
        if value.get(index + 1) == Some(&escape) {
            if pair_first {
                return pair(index);
            }
            index += 2;
            continue;
        }
        let (code, length) = if let Some(code) = hex(index + 1, 4) {
            (code, 5)
        } else if value.get(index + 1) == Some(&b'+')
            && let Some(code) = hex(index + 2, 6)
        {
            (code, 8)
        } else {
            return error("invalid Unicode escape", index);
        };
        if code == 0 || code > 0x10_FFFF {
            return error("invalid Unicode escape value", index);
        }
        if pair_first {
            if !is_surrogate_second(code) {
                return pair(index);
            }
            pair_first = false;
        } else if is_surrogate_second(code) {
            return pair(index);
        } else if is_surrogate_first(code) {
            pair_first = true;
        }
        index += length;
    }
    if pair_first {
        return pair(index);
    }
    None
}

/// The escape character of the `UESCAPE` clause at the start of `rest`.
fn uescape_character(rest: &str) -> Option<u8> {
    static UESCAPE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let pattern = UESCAPE
        .get_or_init(|| Regex::new(r"^\s*(?i:uescape)\s*'([^'])'").expect("a valid pattern"));
    let character = pattern.captures(rest)?.get(1)?.as_str();
    (character.len() == 1).then(|| character.as_bytes()[0])
}

fn is_surrogate_first(code: u32) -> bool {
    (0xD800..=0xDBFF).contains(&code)
}

fn is_surrogate_second(code: u32) -> bool {
    (0xDC00..=0xDFFF).contains(&code)
}

/// The `xe` and `xeu` states of `scan.l` over the `E'...'` string at
/// `start`.
fn escape_string_escape(source: &str, start: usize) -> Option<PostgresError> {
    static UNICODE: std::sync::OnceLock<(Regex, Regex)> = std::sync::OnceLock::new();
    let (unicode, unicode_fail) = UNICODE.get_or_init(|| {
        (
            Regex::new(r"^\\(?:u[0-9A-Fa-f]{4}|U[0-9A-Fa-f]{8})").expect("a valid pattern"),
            Regex::new(r"^\\(?:u[0-9A-Fa-f]{0,3}|U[0-9A-Fa-f]{0,7})").expect("a valid pattern"),
        )
    });
    // `yyerror` at the escape sequence: the message, and the sequence.
    let at = |message: &str, location: usize, text: &str| {
        Some(PostgresError::new(
            source,
            SYNTAX_ERROR,
            format!("{message} at or near \"{text}\""),
            Some(location),
        ))
    };
    let mut index = start + 2;
    let mut pair_first = false;
    while index < source.len() {
        let rest = &source[index..];
        if let Some(found) = unicode.find(rest) {
            let text = found.as_str();
            let code = u32::from_str_radix(&text[2..], 16).ok()?;
            if pair_first {
                if !is_surrogate_second(code) {
                    return at("invalid Unicode surrogate pair", index, text);
                }
                pair_first = false;
            } else if is_surrogate_first(code) {
                pair_first = true;
            } else if is_surrogate_second(code) {
                return at("invalid Unicode surrogate pair", index, text);
            } else if code == 0 || code > 0x10_FFFF {
                return at("invalid Unicode escape value", index, text);
            }
            index += text.len();
            continue;
        }
        if unicode_fail.is_match(rest) {
            return Some(PostgresError::new(
                source,
                "22025",
                "invalid Unicode escape".to_owned(),
                Some(index),
            ));
        }
        let character = rest.chars().next()?;
        if pair_first {
            // `<xeu>.`: anything but a second escape.
            return at(
                "invalid Unicode surrogate pair",
                index,
                &rest[..character.len_utf8()],
            );
        }
        match character {
            '\'' if rest[1..].starts_with('\'') => index += 2,
            '\'' => return None,
            '\\' => {
                index += 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
            }
            _ => index += character.len_utf8(),
        }
    }
    None
}

/// The `scan.l` error of the lexical error that starts at the byte offset
/// `start` of `source`.
///
/// The lexer of pgtk-sql reports where its patterns stop matching. `scan.l`
/// names the construct: the literal or comment that does not close, the
/// number that an identifier follows directly, and so on. Its message ends
/// with the text of the failing token, which for a construct that does not
/// close is the rest of the input.
pub(crate) fn lexical(source: &str, start: usize) -> PostgresError {
    let rest = &source[start..];
    let at = |message: &str, location: usize, text: &str| {
        PostgresError::new(
            source,
            SYNTAX_ERROR,
            format!("{message} at or near \"{text}\""),
            Some(location),
        )
    };
    let to_end = |message: &str, location: usize| at(message, location, &source[location..]);

    if rest.starts_with("/*") {
        return to_end("unterminated /* comment", start);
    }
    if rest.starts_with('$') {
        if dollar_quote_opener().is_match(rest) {
            return to_end("unterminated dollar-quoted string", start);
        }
        if let Some(error) = parameter(source, start) {
            return error;
        }
    }
    if rest.starts_with('"') {
        // `U&"..."` starts at its `U`.
        let location = unicode_prefix(source, start).unwrap_or(start);
        return match quoted_identifier(rest) {
            QuotedIdentifier::ZeroLength => at(
                "zero-length delimited identifier",
                location,
                &source[location..start + 2],
            ),
            QuotedIdentifier::Unterminated | QuotedIdentifier::Closed => {
                to_end("unterminated quoted identifier", location)
            }
        };
    }
    if rest.starts_with('\'') {
        let (message, location) = quoted_string(source, start);
        return to_end(message, location);
    }
    if (rest.starts_with(|c: char| c.is_ascii_digit())
        || (rest.starts_with('.') && rest[1..].starts_with(|c: char| c.is_ascii_digit())))
        && let Some(error) = number(source, start)
    {
        return error;
    }
    // scan.l's `other` rule makes any other character a token of its own, and
    // the parser refuses it.
    let token = rest.chars().next().map(|c| &rest[..c.len_utf8()]);
    PostgresError::syntax(source, start, token)
}

fn dollar_quote_opener() -> &'static Regex {
    static OPENER: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    OPENER.get_or_init(|| {
        Regex::new(r"^\$(?:[A-Za-z_\u{0080}-\u{10FFFF}][A-Za-z0-9_\u{0080}-\u{10FFFF}]*)?\$")
            .expect("a valid pattern")
    })
}

/// scan.l `identifier`: `{ident_start}{ident_cont}*`.
const IDENTIFIER: &str = r"[A-Za-z_\u{0080}-\u{10FFFF}][A-Za-z0-9_$\u{0080}-\u{10FFFF}]*";

/// Whether `c` continues an identifier (scan.l `ident_cont`).
fn is_ident_cont(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$' || !c.is_ascii()
}

/// The byte offset of the `U` of a `U&` prefix that ends at `start`, when
/// one does: `U&'...'` and `U&"..."` are one token in scan.l.
fn unicode_prefix(source: &str, start: usize) -> Option<usize> {
    let before = source.get(..start)?;
    let prefix = before.strip_suffix('&')?;
    let prefix = prefix
        .strip_suffix('U')
        .or_else(|| prefix.strip_suffix('u'))?;
    (!prefix.ends_with(is_ident_cont)).then_some(prefix.len())
}

enum QuotedIdentifier {
    ZeroLength,
    Unterminated,
    Closed,
}

/// Scans a quoted identifier as scan.l's `xd` state does: `""` is a quote
/// inside the identifier, and a lone `"` closes it.
fn quoted_identifier(text: &str) -> QuotedIdentifier {
    let body = &text[1..];
    let mut index = 0;
    let bytes = body.as_bytes();
    while index < bytes.len() {
        if bytes[index] == b'"' {
            if bytes.get(index + 1) == Some(&b'"') {
                index += 2;
                continue;
            }
            return if index == 0 {
                QuotedIdentifier::ZeroLength
            } else {
                QuotedIdentifier::Closed
            };
        }
        index += 1;
    }
    QuotedIdentifier::Unterminated
}

/// The `scan.l` message and location of a quoted string whose `'` is at
/// `start`. The prefix of the string (`B`, `X`, `E`, `N` or `U&`) starts the
/// token.
fn quoted_string(source: &str, start: usize) -> (&'static str, usize) {
    // scan.l `quotecontinue`: a quote after a string and whitespace with a
    // newline continues that string, so the token starts at that string.
    if let Some(continued) = continued_string(source, start) {
        return quoted_string(source, continued);
    }
    if let Some(location) = unicode_prefix(source, start) {
        return ("unterminated quoted string", location);
    }
    let before = &source[..start];
    if let Some(letter) = before.chars().next_back() {
        let prefix_start = start - letter.len_utf8();
        let alone = !source[..prefix_start].ends_with(is_ident_cont);
        if alone {
            match letter {
                'B' | 'b' => return ("unterminated bit string literal", prefix_start),
                'X' | 'x' => return ("unterminated hexadecimal string literal", prefix_start),
                // `xnstart` gives back the quote: an `N'...'` string starts
                // at its quote.
                'E' | 'e' => return ("unterminated quoted string", prefix_start),
                _ => {}
            }
        }
    }
    ("unterminated quoted string", start)
}

/// The byte offset of the opening quote of the string that the quote at
/// `start` continues, when one does: the token before it is a quoted string,
/// and only whitespace and `--` comments with a newline are between them
/// (scan.l `quotecontinue {whitespace_with_newline}{quote}`).
fn continued_string(source: &str, start: usize) -> Option<usize> {
    let lexed = crate::lex(source);
    let previous = lexed
        .tokens()
        .map(|token| token.span().range())
        .take_while(|range| range.end <= start)
        .last()?;
    let text = &source[previous.clone()];
    if !text.ends_with('\'') {
        return None;
    }
    let gap = &source[previous.end..start];
    let mut newline = false;
    for line in gap.split_inclusive('\n') {
        let content = line.trim_start_matches([' ', '\t', '\r', '\x0c']);
        let content = content
            .strip_suffix('\n')
            .inspect(|_| newline = true)
            .unwrap_or(content);
        if !(content.is_empty() || content.starts_with("--")) {
            return None;
        }
    }
    if !newline {
        return None;
    }
    // The opening quote of the string: after its prefix.
    Some(previous.start + text.find('\'')?)
}

/// The error of a parameter that starts at `start`: `$1abc` is
/// `param_junk`, and from 18 a number that does not fit in `int32` is
/// "parameter number too large".
fn parameter(source: &str, start: usize) -> Option<PostgresError> {
    static PARAMETER: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let pattern = PARAMETER.get_or_init(|| {
        // scan.l `param \${decdigit}+` and `param_junk
        // \${decdigit}+{identifier}`: `_` does not separate the digits of a
        // parameter, so `$0_1` is `param_junk`.
        Regex::new(&format!(r"^\$([0-9]+)({IDENTIFIER})?")).expect("a valid pattern")
    });
    let captures = pattern.captures(&source[start..])?;
    let whole = captures.get(0)?.as_str();
    if captures.get(2).is_some() {
        return Some(PostgresError::new(
            source,
            SYNTAX_ERROR,
            format!("trailing junk after parameter at or near \"{whole}\""),
            Some(start),
        ));
    }
    // Added in 18: "parameter number too large" (REL_18_6 scan.l `{param}`,
    // commit d35cd061998).
    #[cfg(feature = "since-pg18")]
    {
        if captures.get(1)?.as_str().parse::<i32>().is_err() {
            return Some(PostgresError::new(
                source,
                SYNTAX_ERROR,
                format!("parameter number too large at or near \"{whole}\""),
                Some(start),
            ));
        }
    }
    None
}

/// The error of a number that starts at `start`: scan.l takes the longest
/// match of its number rules, the first rule on a tie, and reports a rule
/// that ends in an error.
fn number(source: &str, start: usize) -> Option<PostgresError> {
    static RULES: std::sync::OnceLock<Vec<(Regex, Option<&'static str>)>> =
        std::sync::OnceLock::new();
    let rules = RULES.get_or_init(number_rules);
    let rest = &source[start..];
    let mut best: Option<(usize, Option<&'static str>)> = None;
    for (pattern, message) in rules {
        if let Some(found) = pattern.find(rest)
            && best.is_none_or(|(length, _)| found.end() > length)
        {
            best = Some((found.end(), *message));
        }
    }
    let (length, message) = best?;
    let message = message?;
    Some(PostgresError::new(
        source,
        SYNTAX_ERROR,
        format!("{message} at or near \"{}\"", &rest[..length]),
        Some(start),
    ))
}

#[cfg(feature = "since-pg15")]
const TRAILING_JUNK: &str = "trailing junk after numeric literal";

/// The number rules of scan.l, in rule order, with the message of each rule
/// that is an error.
fn number_rules() -> Vec<(Regex, Option<&'static str>)> {
    let rule = |pattern: String, message: Option<&'static str>| {
        (
            Regex::new(&format!("^(?:{pattern})")).expect("a valid pattern"),
            message,
        )
    };
    // REL_16_15 scan.l 395-437, and REL_17_11 / REL_18_6 / REL_19_0 alike.
    #[cfg(feature = "since-pg16")]
    {
        let decinteger = r"[0-9](?:_?[0-9])*";
        let numeric = format!(r"(?:{decinteger}\.(?:{decinteger})?|\.{decinteger})");
        let real = format!(r"(?:{decinteger}|{numeric})[Ee][-+]?{decinteger}");
        let realfail = format!(r"(?:{decinteger}|{numeric})[Ee][-+]?");
        vec![
            rule(decinteger.to_owned(), None),
            rule(r"0[xX](?:_?[0-9A-Fa-f])+".to_owned(), None),
            rule(r"0[oO](?:_?[0-7])+".to_owned(), None),
            rule(r"0[bB](?:_?[01])+".to_owned(), None),
            rule(r"0[xX]_?".to_owned(), Some("invalid hexadecimal integer")),
            rule(r"0[oO]_?".to_owned(), Some("invalid octal integer")),
            rule(r"0[bB]_?".to_owned(), Some("invalid binary integer")),
            rule(numeric.clone(), None),
            // `numericfail` gives back the `..`; it is the integer.
            rule(real.clone(), None),
            rule(realfail, Some(TRAILING_JUNK)),
            rule(format!("{decinteger}{IDENTIFIER}"), Some(TRAILING_JUNK)),
            rule(format!("{numeric}{IDENTIFIER}"), Some(TRAILING_JUNK)),
            rule(format!("{real}{IDENTIFIER}"), Some(TRAILING_JUNK)),
        ]
    }
    // Added in 15: trailing junk after a number is an error
    // (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 15,
    // "Lexical and literal syntax"; commit 2549f0661). REL_15_19 scan.l
    // 395-403.
    #[cfg(all(feature = "since-pg15", not(feature = "since-pg16")))]
    {
        let integer = r"[0-9]+";
        let decimal = r"(?:[0-9]*\.[0-9]+|[0-9]+\.[0-9]*)";
        let real = format!(r"(?:{integer}|{decimal})[Ee][-+]?[0-9]+");
        vec![
            rule(integer.to_owned(), None),
            rule(decimal.to_owned(), None),
            rule(real.clone(), None),
            rule(
                format!(r"(?:{integer}|{decimal})[Ee][-+]?"),
                Some(TRAILING_JUNK),
            ),
            rule(format!("{integer}{IDENTIFIER}"), Some(TRAILING_JUNK)),
            rule(format!("{decimal}{IDENTIFIER}"), Some(TRAILING_JUNK)),
            rule(format!("{real}{IDENTIFIER}"), Some(TRAILING_JUNK)),
        ]
    }
    // Before 15 a number never fails to lex.
    #[cfg(not(feature = "since-pg15"))]
    {
        let _ = rule;
        Vec::new()
    }
}
