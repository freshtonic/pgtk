//! The Literal Validator: a check of the text of a literal that the caller
//! supplies.

mod builtin;
mod container;
mod datetime;
mod geometric;
mod json;
mod jsonpath;
mod network;
mod other;
mod statistics;
mod zones;

use std::borrow::Cow;

use pgtk_catalog::Catalog;
use pgtk_sql::TargetVersion;

use crate::diagnostic::Diagnostic;
use crate::settings::DateOrder;
use crate::types::{TypeRef, Typmod};

pub use builtin::BuiltinLiterals;

/// A string literal that got a type, such as `'abc'` in `'abc'::int`.
///
/// PostgreSQL gives the text to the input function of the type while it
/// analyses the Statement.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Literal<'a> {
    /// The value of the literal: its text without the quotes, and with each
    /// escape replaced.
    pub text: &'a str,
    /// The type that reads the text. For a domain it is the base type.
    pub ty: TypeRef,
    /// The typmod that the input function gets. For a literal of the
    /// Statement, PostgreSQL gives it for `interval` only. For every other
    /// type it is -1, and a later coercion applies the length or the
    /// precision. From 19, `JSON_ARRAY(query)` holds a hidden `[]`, which gets
    /// the typmod of its RETURNING clause.
    pub typmod: Typmod,
    /// The byte offset of the literal in the text of the Statement. `None`
    /// when the literal has no place there.
    pub offset: Option<usize>,
    /// The Catalog of the Analysis, to look `ty` up.
    pub catalog: &'a Catalog,
    /// The Target Version of the Analysis.
    pub target_version: TargetVersion,
    /// The [`date_order`](crate::Settings::date_order) of the Settings.
    pub date_order: Option<DateOrder>,
}

/// The error of an input function. Analysis makes a
/// [`Diagnostic`] of it, at the position of the literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiteralError {
    /// The five-character SQLSTATE, such as `22P02`.
    pub sqlstate: Cow<'static, str>,
    /// PostgreSQL's primary message.
    pub message: String,
    /// PostgreSQL's DETAIL line, when it has one.
    pub detail: Option<String>,
    /// PostgreSQL's HINT line, when it has one.
    pub hint: Option<String>,
}

impl LiteralError {
    /// An error without a detail and a hint.
    pub fn new(sqlstate: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self {
        Self {
            sqlstate: sqlstate.into(),
            message: message.into(),
            detail: None,
            hint: None,
        }
    }

    pub(crate) fn into_diagnostic(self, location: usize) -> Diagnostic {
        let mut diagnostic = Diagnostic::new(self.sqlstate, self.message).at(location);
        diagnostic.detail = self.detail;
        diagnostic.hint = self.hint;
        diagnostic
    }
}

/// What a Literal Validator says about a [`Literal`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiteralVerdict {
    /// The type accepts the text.
    Accepted,
    /// The type rejects the text, and so does Analysis.
    Rejected(LiteralError),
    /// The validator does not know. Analysis accepts the literal.
    NotChecked,
}

/// A check of the text of each literal that Analysis gives a type.
///
/// Without one, Analysis never rejects a literal for its text. Give it to
/// [`Analyzer::with_literal_validator`](crate::Analyzer::with_literal_validator).
///
/// ```
/// use pgtk_analyze::{
///     AnalyzeError, Analyzer, GRAMMAR_VERSION, Literal, LiteralError, LiteralValidator,
///     LiteralVerdict, Session, Settings,
/// };
/// use pgtk_catalog::Builtin;
///
/// /// Checks the text of each `uuid`, roughly.
/// struct Uuids;
///
/// impl LiteralValidator for Uuids {
///     fn check(&self, literal: &Literal<'_>) -> LiteralVerdict {
///         if literal.ty != literal.catalog.builtin(Builtin::Uuid) {
///             return LiteralVerdict::NotChecked;
///         }
///         if literal.text.chars().all(|c| c.is_ascii_hexdigit() || "{-}".contains(c)) {
///             return LiteralVerdict::Accepted;
///         }
///         LiteralVerdict::Rejected(LiteralError::new(
///             "22P02",
///             format!("invalid input syntax for type uuid: \"{}\"", literal.text),
///         ))
///     }
/// }
///
/// let catalog = pgtk_catalog::fixture::pg17();
/// let settings = Settings::new(&catalog, GRAMMAR_VERSION, ["public"])?;
/// let analyzer = Analyzer::new(&catalog, settings).with_literal_validator(&Uuids);
///
/// let answer = analyzer.analyze_sql("SELECT 'xyz'::uuid", &[], &Session::new());
/// let Err(AnalyzeError::Diagnostic(diagnostic)) = answer else {
///     panic!("PostgreSQL rejects it");
/// };
/// assert_eq!(diagnostic.sqlstate, "22P02");
/// assert_eq!(diagnostic.position, Some(8));
/// # Ok::<(), pgtk_analyze::TargetVersionError>(())
/// ```
pub trait LiteralValidator: Sync {
    /// Check one literal. Analysis asks in the order in which it gives the
    /// literals their types, and it stops at the first one that is rejected.
    /// It can ask about the same literal more than once.
    fn check(&self, literal: &Literal<'_>) -> LiteralVerdict;
}
