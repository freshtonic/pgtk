//! What psql sends to the server for one regression script of PostgreSQL.
//!
//! `pgtk-psql/tests/submissions.rs` freezes the submissions of the 17.9 corpus
//! with it, and the Oracle harness of `pgtk-analyze` reads the scripts of each
//! PostgreSQL release with it.

use std::ops::Range;

use pgtk_psql::{MetaCommand, PsqlItem, Variables};

/// The variables that pg_regress gives psql.
pub fn regression_variables() -> Variables {
    [("HIDE_TABLEAM", "on"), ("HIDE_TOAST_COMPRESSION", "on")]
        .into_iter()
        .collect()
}

/// The submissions of one script. The kind of a submission is one letter:
///
/// - `S`: server SQL.
/// - `E`: an empty query, with no SQL token but `;`.
/// - `U`: an interpolation of a variable that is not set. The value comes from
///   the execution.
/// - `C`: an unknown meta-command.
pub struct Derived {
    /// The extent of each submission in the script.
    pub ranges: Vec<Range<usize>>,
    /// One letter for each submission.
    pub kinds: String,
    /// `(submission index, source extent, rendered text)` of each rewrite
    /// inside a submission.
    pub rewrites: Vec<(usize, Range<usize>, String)>,
    /// The query string that psql sends for each submission.
    pub texts: Vec<String>,
}

fn span_of(source: &str, part: &str) -> Range<usize> {
    let start = part.as_ptr() as usize - source.as_ptr() as usize;
    start..start + part.len()
}

pub fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

/// Whether `text` holds no SQL token but `;`: psql sends it, and the
/// server has nothing to parse.
fn is_empty_query(text: &str) -> bool {
    let lexed = pgtk_sql::lex(text);
    lexed.errors().next().is_none()
        && lexed
            .tokens()
            .all(|token| token.kind() == pgtk_sql::TokenKind::SEMI)
}

/// Whether a substituted value holds the text of an interpolation, `:name`.
///
/// psql copies an interpolation of a variable that is not set into the value
/// of a `\set` (`\set filename :abs_srcdir '/data/x'`), so a variable can hold
/// the unresolved name of another one. Such a value comes from the execution
/// (`\getenv`, `\gset`, `LASTOID`) as much as the unbound variable does.
///
/// A `::name` is a type cast, which psql sends as the script writes it.
fn holds_an_interpolation(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(2).enumerate().any(|(index, pair)| {
        pair[0] == b':'
            && (pair[1].is_ascii_alphabetic() || pair[1] == b'_')
            && (index == 0 || bytes[index - 1] != b':')
    })
}

/// Whether an interpolation of a variable that is not set takes its value
/// from the execution.
///
/// psql reads the upper bound of an array slice, as in `a[1:5]`, as an
/// interpolation of the variable `5`. No script of the corpus sets a variable
/// whose name starts with a digit, so psql always sends the slice as the
/// script writes it.
fn comes_from_the_execution(variable: &pgtk_psql::Unbound) -> bool {
    !variable
        .name
        .starts_with(|first: char| first.is_ascii_digit())
}

/// The submissions of the regression script `name`, whose text is `source`,
/// when psql starts with `variables`.
pub fn derive(name: &str, source: &str, variables: &Variables) -> Derived {
    let rendered = pgtk_psql::render(source, variables)
        .unwrap_or_else(|error| panic!("{name}: not a psql document: {error}"));
    let document = pgtk_psql::parse(source)
        .unwrap_or_else(|error| panic!("{name}: not a psql document: {error}"));
    // psql reports an unknown command and sends none of it, but pgtk-psql
    // keeps it in the rendered text (ADR 0013).
    let unknown = document
        .items
        .iter()
        .filter_map(|item| match item {
            PsqlItem::Command(command @ MetaCommand::Unknown(_)) => {
                Some(span_of(source, command.text()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let sql = rendered.sql();
    let mut derived = Derived {
        ranges: Vec::new(),
        kinds: String::new(),
        rewrites: Vec::new(),
        texts: Vec::new(),
    };
    for (index, submission) in rendered.submissions().iter().enumerate() {
        let extent = submission.rendered.clone();
        let text = &sql[extent.clone()];
        // The rewrites inside the submission. An empty rewrite at either
        // end is outside its source extent.
        let mut rebuilt = String::new();
        let mut cursor = submission.source.start;
        for (place, origin) in rendered.map().regions() {
            // psql leaves the whitespace at the start of a value out of an
            // empty buffer, so the first rewrite can start before the
            // submission.
            let place = if place.start < extent.start && place.end > extent.start {
                extent.start..place.end
            } else {
                place
            };
            let inside = place.start >= extent.start
                && place.end <= extent.end
                && !(place.is_empty() && (place.start == extent.start || place.end == extent.end));
            if !inside {
                continue;
            }
            rebuilt.push_str(&source[cursor..origin.start]);
            rebuilt.push_str(&sql[place.clone()]);
            cursor = origin.end;
            derived
                .rewrites
                .push((index, origin, sql[place].to_owned()));
        }
        rebuilt.push_str(&source[cursor..submission.source.end]);
        assert_eq!(
            rebuilt, text,
            "{name}: submission {index} is not its source with its rewrites"
        );

        let first_rewrite = derived
            .rewrites
            .partition_point(|(rewrite, _, _)| *rewrite < index);
        let kind = if unknown
            .iter()
            .any(|command| overlaps(command, &submission.source))
        {
            'C'
        } else if rendered
            .unbound()
            .iter()
            .filter(|variable| comes_from_the_execution(variable))
            .any(|variable| overlaps(&variable.source, &submission.source))
            || derived.rewrites[first_rewrite..]
                .iter()
                .any(|(_, _, text)| holds_an_interpolation(text))
        {
            'U'
        } else if is_empty_query(text) {
            'E'
        } else {
            'S'
        };
        derived.ranges.push(submission.source.clone());
        derived.kinds.push(kind);
        derived.texts.push(text.to_owned());
    }
    derived
}
