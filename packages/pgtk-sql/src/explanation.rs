//! The Explanation of a Rejection: what PostgreSQL does not say.
//!
//! PostgreSQL reports an error with a SQLSTATE, a message and a cursor
//! position (the PostgreSQL part, [`crate::PostgresError`]). An
//! [`Explanation`] adds to that report, in the style of rustc and miette:
//!
//! - **labels**: a span of the source with a short text, for example the
//!   token at the error with "expected an expression";
//! - **notes**: facts about the error, for example the tables in scope;
//! - **help**: a suggested change, for example a column name that is near a
//!   misspelled one.
//!
//! An Explanation holds only data: no colours and no terminal codes. A
//! renderer draws it. It never changes the PostgreSQL part.
//!
//! `pgtk-analyze` uses the same model for the Explanation of its
//! Diagnostics.

use std::ops::Range;

/// A span of the source with a short text about it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Label {
    /// The byte range in the source text. It is empty at the end of input.
    pub span: Range<usize>,
    /// What to say about the span, for example `expected an expression`.
    pub text: String,
    /// Whether the label is at the error itself. A renderer draws the
    /// primary label differently from the labels that give context.
    pub primary: bool,
}

impl Label {
    /// A label at the error itself.
    pub fn primary(span: Range<usize>, text: impl Into<String>) -> Self {
        Self {
            span,
            text: text.into(),
            primary: true,
        }
    }

    /// A label that gives context to the error.
    pub fn secondary(span: Range<usize>, text: impl Into<String>) -> Self {
        Self {
            span,
            text: text.into(),
            primary: false,
        }
    }
}

/// The part of an error that PostgreSQL does not give: labels, notes and
/// help.
///
/// # Examples
///
/// ```
/// use pgtk_sql::explanation::{Explanation, Label};
///
/// let explanation = Explanation::default()
///     .with_label(Label::primary(7..14, "no column of this name"))
///     .with_note("the tables in scope are: t")
///     .with_help("did you mean `relname`?");
/// assert_eq!(explanation.labels.len(), 1);
/// assert!(!explanation.is_empty());
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Explanation {
    /// The labels, the primary label first.
    pub labels: Vec<Label>,
    /// The notes, each one sentence without a final full stop.
    pub notes: Vec<String>,
    /// The suggested changes, each one sentence without a final full stop.
    pub help: Vec<String>,
}

impl Explanation {
    /// Whether the Explanation says nothing.
    pub fn is_empty(&self) -> bool {
        self.labels.is_empty() && self.notes.is_empty() && self.help.is_empty()
    }

    /// The Explanation with one more label.
    #[must_use]
    pub fn with_label(mut self, label: Label) -> Self {
        self.labels.push(label);
        self
    }

    /// The Explanation with one more note.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// The Explanation with one more suggested change.
    #[must_use]
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help.push(help.into());
        self
    }

    /// The primary label, when the Explanation has one.
    pub fn primary_label(&self) -> Option<&Label> {
        self.labels.iter().find(|label| label.primary)
    }

    /// The Explanation with each span moved `offset` bytes later, for an
    /// error in a text that starts `offset` bytes into a larger source.
    #[must_use]
    pub fn shifted(mut self, offset: usize) -> Self {
        for label in &mut self.labels {
            label.span = label.span.start + offset..label.span.end + offset;
        }
        self
    }
}

/// A list of words joined as English joins them: `a`, `a or b`,
/// `a, b or c`.
pub(crate) fn disjunction(words: &[String]) -> String {
    match words {
        [] => String::new(),
        [only] => only.clone(),
        [init @ .., last] => format!("{} or {last}", init.join(", ")),
    }
}

/// The atoms that the grammar expects, in words.
pub(crate) fn expected_in_words(expected: &[&str]) -> Vec<String> {
    expected.iter().map(|atom| (*atom).to_owned()).collect()
}
