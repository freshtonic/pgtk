//! What Analysis reports when it cannot analyse a Statement.

use std::borrow::Cow;
use std::fmt;
use std::ops::Range;

/// The location of a node that has none, as PostgreSQL's `-1`: a
/// diagnostic placed there reports no position.
pub(crate) const NO_LOCATION: usize = usize::MAX;

/// The severity PostgreSQL would use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// An error: Analysis stopped here, as PostgreSQL stops.
    Error,
}

pub use pgtk_sql::explanation::{Explanation, Label};

/// The error PostgreSQL would raise for a Statement, with the same SQLSTATE,
/// message and cursor position (the PostgreSQL part), plus an Explanation
/// that PostgreSQL does not give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The five-character SQLSTATE, such as `42703`.
    pub sqlstate: Cow<'static, str>,
    /// PostgreSQL's primary message, byte for byte.
    pub message: String,
    /// PostgreSQL's cursor position: the 1-based character index into the
    /// statement text, when PostgreSQL reports one.
    pub position: Option<u32>,
    /// PostgreSQL's DETAIL line, when it has one.
    pub detail: Option<String>,
    /// PostgreSQL's HINT line, when it has one.
    pub hint: Option<String>,
    /// The severity.
    pub severity: Severity,
    /// The primary span, as a byte range in the statement text, when known.
    pub span: Option<Range<usize>>,
    /// What PostgreSQL does not say: labels, notes and help. Its spans are
    /// byte ranges in the statement text. PostgreSQL has no equivalent, so
    /// an Explanation is never compared with an Oracle.
    pub explanation: Explanation,
    /// The byte offset PostgreSQL would report as the cursor, before it is
    /// turned into `position` against the statement text.
    pub(crate) location: Option<usize>,
    /// Labels on the name at a byte offset, with their text and whether
    /// each is primary, which `resolve` turns into labels of the
    /// Explanation against the statement text.
    pub(crate) name_labels: Vec<(usize, String, bool)>,
}

impl Diagnostic {
    /// A new error with a message and no position yet.
    pub(crate) fn new(sqlstate: impl Into<Cow<'static, str>>, message: impl Into<String>) -> Self {
        Self {
            sqlstate: sqlstate.into(),
            message: message.into(),
            position: None,
            detail: None,
            hint: None,
            severity: Severity::Error,
            span: None,
            explanation: Explanation::default(),
            location: None,
            name_labels: Vec::new(),
        }
    }

    /// Set the cursor to a byte offset in the statement text.
    pub(crate) fn at(mut self, location: usize) -> Self {
        if location != NO_LOCATION {
            self.location = Some(location);
        }
        self
    }

    /// Turn the byte location into PostgreSQL's 1-based character position
    /// and a span, against the statement text.
    pub(crate) fn resolve(&mut self, text: &str) {
        if let Some(location) = self.location
            && self.position.is_none()
        {
            let chars = text
                .get(..location)
                .map_or(0, |prefix| prefix.chars().count());
            self.position = Some(chars as u32 + 1);
            if self.span.is_none() {
                self.span = Some(location..location);
            }
        }
        let labels = std::mem::take(&mut self.name_labels)
            .into_iter()
            .filter_map(|(location, label, primary)| {
                let span = name_extent(text, location)?;
                Some(if primary {
                    Label::primary(span, label)
                } else {
                    Label::secondary(span, label)
                })
            });
        let rest = std::mem::take(&mut self.explanation.labels);
        let (primary, secondary): (Vec<Label>, Vec<Label>) =
            labels.chain(rest).partition(|label| label.primary);
        self.explanation.labels = primary.into_iter().chain(secondary).collect();
    }

    /// The Diagnostic with a primary label on the name at the byte offset
    /// `location` of the statement text: the token there, with the `.` and
    /// names that qualify it.
    pub(crate) fn label_name_at(mut self, location: usize, text: impl Into<String>) -> Self {
        if location != NO_LOCATION {
            self.name_labels.push((location, text.into(), true));
        }
        self
    }

    /// The Diagnostic with a label on the name at the byte offset
    /// `location`, as [`Self::label_name_at`] places it, primary or not.
    pub(crate) fn label_token_at(
        mut self,
        location: usize,
        text: impl Into<String>,
        primary: bool,
    ) -> Self {
        if location != NO_LOCATION {
            self.name_labels.push((location, text.into(), primary));
        }
        self
    }

    /// The Diagnostic with one more label on a byte range of the statement
    /// text. An empty range at 0, which a node has when spans are off, adds
    /// nothing.
    pub(crate) fn label_span(
        mut self,
        span: Range<usize>,
        text: impl Into<String>,
        primary: bool,
    ) -> Self {
        if span != (0..0) {
            let text = text.into();
            self.explanation.labels.push(if primary {
                Label::primary(span, text)
            } else {
                Label::secondary(span, text)
            });
        }
        self
    }

    pub(crate) fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The Diagnostic with the labels, notes and help of this Explanation
    /// added to its own.
    pub(crate) fn explained(mut self, explanation: Explanation) -> Self {
        let Explanation {
            labels,
            notes,
            help,
        } = explanation;
        self.explanation.labels.extend(labels);
        self.explanation.notes.extend(notes);
        self.explanation.help.extend(help);
        self
    }

    /// The hint of a call of `what` that more than one candidate matches.
    /// PostgreSQL 19 gives its first sentence as the detail.
    pub(crate) fn ambiguous(self, what: &str, target: pgtk_sql::TargetVersion) -> Self {
        let choice = format!("Could not choose a best candidate {what}.");
        let casts = "You might need to add explicit type casts.";
        if target >= pgtk_sql::TargetVersion::Pg19 {
            self.detail(choice).hint(casts)
        } else {
            self.hint(format!("{choice} {casts}"))
        }
    }

    pub(crate) fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// The byte range of the name that starts at the byte offset `location` of
/// `text`: a token, and each `.` and token after it.
fn name_extent(text: &str, location: usize) -> Option<Range<usize>> {
    use pgtk_sql::TokenKind;
    let lexed = pgtk_sql::lex(text);
    let mut tokens = lexed
        .tokens()
        .skip_while(|token| (token.span().start() as usize) < location)
        .peekable();
    let first = tokens
        .next()
        .filter(|token| token.span().start() as usize == location)?;
    let mut end = first.span().end() as usize;
    while let Some(dot) = tokens.next_if(|token| token.kind() == TokenKind::DOT) {
        let Some(next) = tokens.next() else {
            end = dot.span().end() as usize;
            break;
        };
        end = next.span().end() as usize;
    }
    Some(location..end)
}

/// PostgreSQL's primary message, byte for byte. The SQLSTATE and the cursor
/// position are fields of their own.
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Diagnostic {}

/// A Diagnostic as a miette Diagnostic, with the `miette` feature: the
/// SQLSTATE is the code, PostgreSQL's message is the message, and the labels,
/// notes and help are the Explanation's. PostgreSQL's HINT and DETAIL lines
/// follow the help. The spans are byte ranges in the statement text, so give
/// the report the statement text (`miette::Report::with_source_code`).
#[cfg(feature = "miette")]
impl miette::Diagnostic for Diagnostic {
    fn code<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new(self.sqlstate.as_ref()))
    }

    fn severity(&self) -> Option<miette::Severity> {
        match self.severity {
            Severity::Error => Some(miette::Severity::Error),
        }
    }

    /// PostgreSQL's HINT, the help of the Explanation and PostgreSQL's
    /// DETAIL, one on each line.
    fn help<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        let lines: Vec<&str> = self
            .hint
            .as_deref()
            .into_iter()
            .chain(self.explanation.help.iter().map(String::as_str))
            .chain(self.detail.as_deref())
            .collect();
        (!lines.is_empty()).then(|| Box::new(lines.join("\n")) as Box<dyn fmt::Display>)
    }

    /// The labels of the Explanation, or the primary span with no text when
    /// the Explanation has none.
    fn labels(&self) -> Option<Box<dyn Iterator<Item = miette::LabeledSpan> + '_>> {
        if self.explanation.labels.is_empty() {
            let span = self.span.clone()?;
            return Some(Box::new(std::iter::once(
                miette::LabeledSpan::new_primary_with_span(None, span),
            )));
        }
        Some(Box::new(self.explanation.labeled_spans()))
    }

    fn related<'a>(&'a self) -> Option<Box<dyn Iterator<Item = &'a dyn miette::Diagnostic> + 'a>> {
        let advice = self.explanation.notes_advice()?;
        Some(Box::new(std::iter::once(advice)))
    }
}

/// The outcome when Analysis meets something PostgreSQL would accept but this
/// crate cannot yet analyse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported {
    /// What was met, in a few words.
    pub what: String,
    /// Where, as a byte range in the statement text, when known.
    pub span: Option<Range<usize>>,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unsupported: {}", self.what)
    }
}

impl std::error::Error for Unsupported {}

/// Why an Analysis did not produce a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnalyzeError {
    /// PostgreSQL's parser would reject the text, and `pgtk-sql` rejects
    /// it: the `pgtk-sql` Rejection, its PostgreSQL part with no change and
    /// its Explanation.
    Rejected(Box<pgtk_sql::Rejection>),
    /// PostgreSQL would reject the Statement with this Diagnostic.
    Diagnostic(Box<Diagnostic>),
    /// This crate cannot analyse the Statement yet.
    Unsupported(Box<Unsupported>),
}

impl fmt::Display for AnalyzeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(r) => r.fmt(f),
            Self::Diagnostic(d) => d.fmt(f),
            Self::Unsupported(u) => u.fmt(f),
        }
    }
}

impl std::error::Error for AnalyzeError {}

/// With the `miette` feature, a Rejection and a Diagnostic are the miette
/// Diagnostics of their own. An Unsupported outcome is a plain error.
#[cfg(feature = "miette")]
impl miette::Diagnostic for AnalyzeError {
    fn code<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        self.inner()?.code()
    }

    fn severity(&self) -> Option<miette::Severity> {
        self.inner()?.severity()
    }

    fn help<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        self.inner()?.help()
    }

    /// The labels of a Rejection or a Diagnostic, or the span of an
    /// Unsupported outcome with no text.
    fn labels(&self) -> Option<Box<dyn Iterator<Item = miette::LabeledSpan> + '_>> {
        match self {
            Self::Unsupported(unsupported) => {
                let span = unsupported.span.clone()?;
                Some(Box::new(std::iter::once(
                    miette::LabeledSpan::new_primary_with_span(None, span),
                )))
            }
            _ => self.inner()?.labels(),
        }
    }

    fn related<'a>(&'a self) -> Option<Box<dyn Iterator<Item = &'a dyn miette::Diagnostic> + 'a>> {
        self.inner()?.related()
    }
}

#[cfg(feature = "miette")]
impl AnalyzeError {
    /// The miette Diagnostic of a Rejection or a Diagnostic.
    fn inner(&self) -> Option<&dyn miette::Diagnostic> {
        match self {
            Self::Rejected(rejection) => Some(rejection.as_ref()),
            Self::Diagnostic(diagnostic) => Some(diagnostic.as_ref()),
            Self::Unsupported(_) => None,
        }
    }
}

impl From<Diagnostic> for AnalyzeError {
    fn from(d: Diagnostic) -> Self {
        Self::Diagnostic(Box::new(d))
    }
}

impl From<pgtk_sql::Rejection> for AnalyzeError {
    fn from(r: pgtk_sql::Rejection) -> Self {
        Self::Rejected(Box::new(r))
    }
}

impl From<Unsupported> for AnalyzeError {
    fn from(u: Unsupported) -> Self {
        Self::Unsupported(Box::new(u))
    }
}

/// Shorthand for the crate's fallible functions.
pub(crate) type Result<T> = std::result::Result<T, AnalyzeError>;

/// Build an Unsupported outcome.
pub(crate) fn unsupported(what: impl Into<String>, span: Option<Range<usize>>) -> AnalyzeError {
    AnalyzeError::Unsupported(Box::new(Unsupported {
        what: what.into(),
        span,
    }))
}
