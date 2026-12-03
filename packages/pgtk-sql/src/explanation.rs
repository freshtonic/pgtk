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
///
/// An atom is `fixed:<name>`, a keyword or a punctuation token, or
/// `content:<pattern>...`, a token class such as an identifier, or
/// `end of input`. The words group them:
///
/// - an identifier, a constant and an operator together are `an
///   expression`, which stands for every keyword too;
/// - an identifier is `a name`, which stands for every keyword that `gram.y`
///   takes as a `ColId`;
/// - the keywords that start a statement are `a statement`.
///
/// Each keyword and punctuation token that is left is in backticks.
pub(crate) fn expected_in_words(expected: &[&str]) -> Expected {
    let mut classes = Classes::default();
    let mut keywords: Vec<&str> = Vec::new();
    let mut punctuation: Vec<&str> = Vec::new();
    for atom in expected {
        if let Some(fixed) = atom.strip_prefix("fixed:") {
            if fixed.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                keywords.push(fixed);
            } else if fixed.len() > 1 && fixed.chars().all(|c| "+-*/<>=~!@#%^&|?".contains(c))
                || matches!(
                    fixed,
                    "+" | "-"
                        | "/"
                        | "<"
                        | ">"
                        | "="
                        | "~"
                        | "!"
                        | "@"
                        | "#"
                        | "%"
                        | "^"
                        | "&"
                        | "|"
                        | "?"
                )
            {
                // An operator that is a token of its own.
                classes.operator = true;
            } else {
                punctuation.push(fixed);
            }
        } else if let Some(content) = atom.strip_prefix("content:") {
            classes.add(content);
        } else if *atom == "end of input" {
            classes.end = true;
        }
    }
    let expression = classes.name && (classes.number || classes.string);
    let mut words = Vec::new();
    if expression {
        words.push("an expression".to_owned());
        keywords.clear();
        // A parenthesized expression is an expression.
        punctuation.retain(|token| *token != "(");
    } else {
        if classes.name {
            words.push("a name".to_owned());
            keywords.retain(|keyword| !is_col_id(keyword));
        }
        if classes.number {
            words.push("a number".to_owned());
        }
        if classes.string {
            words.push("a string".to_owned());
        }
        if classes.parameter {
            words.push("a parameter".to_owned());
        }
    }
    let statement = ["SELECT", "INSERT", "UPDATE", "DELETE", "CREATE"]
        .iter()
        .all(|keyword| keywords.contains(keyword));
    if statement {
        words.push("a statement".to_owned());
        keywords.clear();
    }
    words.extend(punctuation.iter().map(|token| format!("`{token}`")));
    if classes.operator && !expression {
        words.push("an operator".to_owned());
    }
    if classes.end {
        words.push("the end of the statement".to_owned());
    }
    Expected {
        words,
        keywords: keywords
            .iter()
            .map(|keyword| format!("`{keyword}`"))
            .collect(),
    }
}

/// The tokens that the grammar expects, in words.
pub(crate) struct Expected {
    /// The token classes and the punctuation, for example `an expression`
    /// and `` `(` ``.
    pub words: Vec<String>,
    /// The keywords that no class stands for, each in backticks.
    pub keywords: Vec<String>,
}

/// The token classes among the expected atoms.
#[derive(Default)]
struct Classes {
    name: bool,
    number: bool,
    string: bool,
    parameter: bool,
    operator: bool,
    end: bool,
}

impl Classes {
    /// Adds the class of a `content:` atom, which names the pattern of its
    /// token.
    fn add(&mut self, content: &str) {
        if content.contains("OperatorRun") {
            self.operator = true;
        } else if content.starts_with(r#""\\$0*"#) {
            self.parameter = true;
        } else if content.starts_with(r#""\\$"#) || content.contains('\'') {
            // A dollar-quoted string, or a quoted string of any kind.
            self.string = true;
        } else if content.contains("[0-9]") && !content.contains("A-Za-z") {
            self.number = true;
        } else if content.contains("A-Za-z") || content.contains("&\\\"") {
            self.name = true;
        }
    }
}

/// Whether `gram.y` takes the keyword `keyword` as a `ColId`: whether it is
/// an unreserved or a column-name keyword, so a name stands for it.
fn is_col_id(keyword: &str) -> bool {
    let source = format!("CREATE TABLE {keyword} ()");
    let lexed = crate::lex(&source);
    let mut input = lexed.input();
    crate::ast::Statement::parse(&mut input).is_ok() && input.is_eof()
}

/// The candidates nearest to `name`: at most three edits and at most half
/// the characters of `name` from it, as PostgreSQL's
/// `updateFuzzyAttrMatchState` decides, and nearer than every other.
///
/// Each is kept once, in the order of `candidates`, and `name` itself is
/// never one.
///
/// ```
/// use pgtk_sql::explanation::nearest;
///
/// let columns = ["relname", "relnamespace", "relkind"];
/// assert_eq!(nearest("relnmae", columns), ["relname"]);
/// assert!(nearest("xyz", columns).is_empty());
/// ```
pub fn nearest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    const MAX_DISTANCE: usize = 3;
    let limit = MAX_DISTANCE.min(name.chars().count() / 2);
    let mut best = limit + 1;
    let mut found: Vec<&'a str> = Vec::new();
    for candidate in candidates {
        if candidate.is_empty() || candidate == name {
            continue;
        }
        let d = distance(name, candidate);
        if d < best {
            best = d;
            found.clear();
        }
        if d == best && !found.contains(&candidate) {
            found.push(candidate);
        }
    }
    found
}

/// The Levenshtein distance between two names, in characters.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; b.len() + 1];
    for (i, ca) in a.chars().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != *cb);
            current[j + 1] = substitution.min(previous[j + 1] + 1).min(current[j] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

/// Names, each in backticks, joined with `conjunction` as English joins
/// them: `` `a` ``, `` `a` or `b` ``, `` `a`, `b` or `c` ``.
///
/// ```
/// use pgtk_sql::explanation::quoted_list;
///
/// assert_eq!(quoted_list(&["a", "b", "c"], "or"), "`a`, `b` or `c`");
/// ```
pub fn quoted_list(names: &[&str], conjunction: &str) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [init @ .., last] => format!("{} {conjunction} {last}", init.join(", ")),
    }
}

/// The Explanation as [`miette`] data, with the `miette` feature.
///
/// The conversion adds no text: the terminal shows the labels, notes and
/// help that the Explanation has, and nothing else.
#[cfg(feature = "miette")]
mod miette_support {
    use std::fmt;

    use super::Explanation;

    impl Explanation {
        /// The labels as miette labeled spans, in order. A primary label is
        /// a primary span.
        pub fn labeled_spans(&self) -> impl Iterator<Item = miette::LabeledSpan> + '_ {
            self.labels.iter().map(|label| {
                let text = (!label.text.is_empty()).then(|| label.text.clone());
                if label.primary {
                    miette::LabeledSpan::new_primary_with_span(text, label.span.clone())
                } else {
                    miette::LabeledSpan::new_with_span(text, label.span.clone())
                }
            })
        }

        /// The suggested changes, one on each line, when there are any: the
        /// help of a miette Diagnostic.
        pub fn help_lines(&self) -> Option<String> {
            (!self.help.is_empty()).then(|| self.help.join("\n"))
        }

        /// The Explanation as a related miette Diagnostic, when it has notes:
        /// an advice whose message is the notes, one on each line.
        pub fn notes_advice(&self) -> Option<&dyn miette::Diagnostic> {
            (!self.notes.is_empty()).then_some(self as &dyn miette::Diagnostic)
        }
    }

    /// The notes, one on each line: the message of the Explanation as a
    /// miette advice.
    impl fmt::Display for Explanation {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str(&self.notes.join("\n"))
        }
    }

    impl std::error::Error for Explanation {}

    /// An advice whose message is the notes. A Rejection or a Diagnostic
    /// gives it as a related Diagnostic, through
    /// [`Explanation::notes_advice`].
    impl miette::Diagnostic for Explanation {
        fn severity(&self) -> Option<miette::Severity> {
            Some(miette::Severity::Advice)
        }
    }
}
