//! Source-preserving formatting of psql documents.
//!
//! [`format()`] formats the SQL that psql sends and copies everything else byte
//! for byte: meta-commands and their arguments, send commands, interpolations,
//! COPY data and its `\.` line, the text of inactive `\if` branches, and the
//! whitespace and comments between query buffers. It is
//! [`pgtk_sql::formatter::format_sql`] applied to each query buffer that psql
//! sends unchanged, with the source map of the whole document.

use std::fmt;
use std::ops::Range;

use pgtk_sql::formatter::{
    FormatError, FormatStyle, Formatted, MappedRegion, SourceOrigin, UnsupportedStyle,
    ValidationError, ValidationErrorKind, format_sql,
};
use recursa::{Pretty, Span};

use crate::substitution::span_of;
use crate::{BoundaryKind, PsqlDocument, PsqlError, PsqlItem, Rendered, Terminator, Variables};

/// Why a psql formatting returned no output.
#[non_exhaustive]
pub enum PsqlFormatError<'input> {
    /// The source is not a psql document.
    Parse(PsqlError),
    /// The style asks for a setting that the formatter does not support.
    UnsupportedStyle(UnsupportedStyle),
    /// The SQL of one query buffer could not be formatted: it is not a strict
    /// SQL document, or a comment in it cannot keep its place.
    Sql {
        /// The source extent of the query buffer.
        submission: Range<usize>,
        /// Why its SQL could not be formatted, in the coordinates of the
        /// buffer's text.
        error: FormatError<'input>,
    },
    /// The candidate output failed its check, so it was not returned.
    Invalid(ValidationError),
}

impl fmt::Display for PsqlFormatError<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => write!(formatter, "cannot format: {error}"),
            Self::UnsupportedStyle(style) => style.fmt(formatter),
            Self::Sql { submission, error } => write!(
                formatter,
                "cannot format the query buffer at {}..{}: {error}",
                submission.start, submission.end
            ),
            Self::Invalid(error) => error.fmt(formatter),
        }
    }
}

impl fmt::Debug for PsqlFormatError<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => formatter.debug_tuple("Parse").field(error).finish(),
            Self::UnsupportedStyle(style) => formatter
                .debug_tuple("UnsupportedStyle")
                .field(style)
                .finish(),
            Self::Sql { submission, error } => formatter
                .debug_struct("Sql")
                .field("submission", submission)
                .field("error", error)
                .finish(),
            Self::Invalid(error) => formatter.debug_tuple("Invalid").field(error).finish(),
        }
    }
}

impl std::error::Error for PsqlFormatError<'_> {}

/// Formats a psql document: the SQL that psql sends, with its comments, and
/// every client-only region copied exactly.
///
/// A query buffer is formatted when psql sends its source text unchanged and
/// it ends at a `;` or at the end of the input. A buffer that holds an
/// interpolation, a `\;`, or a meta-command, or that a send command such as
/// `\g` ends, is copied byte for byte, as is everything outside the buffers.
/// The buffers are found as [`render`](crate::render) finds them with no
/// variables set, so the text of an inactive `\if` branch is copied.
///
/// The candidate is then checked: it must parse as a psql document with the
/// same meta-commands, interpolations, send commands and COPY data, in the
/// same order; psql must send the same number of buffers, each ending the
/// same way and holding the same statements; and each copied region and
/// comment must map to exactly its source bytes. Nothing is returned unless
/// every check passes.
///
/// # Errors
///
/// [`PsqlFormatError::Parse`] for a source that is not a psql document,
/// [`PsqlFormatError::UnsupportedStyle`] for an unsupported style setting,
/// [`PsqlFormatError::Sql`] for a query buffer whose SQL cannot be formatted,
/// and [`PsqlFormatError::Invalid`] when the candidate fails its check.
///
/// # Examples
///
/// ```
/// use pgtk_sql::formatter::FormatStyle;
///
/// let source = "\\set id 1\nselect a, b -- two\n from t where id = :id;\nselect 1 ;\n";
/// let formatted = pgtk_psql::format::format(source, FormatStyle::default()).expect("formats");
/// // The buffer with an interpolation is copied; the other one is formatted.
/// assert_eq!(
///     formatted.text(),
///     "\\set id 1\nselect a, b -- two\n from t where id = :id;\nselect 1;\n",
/// );
/// ```
pub fn format(source: &str, style: FormatStyle) -> Result<Formatted, PsqlFormatError<'_>> {
    style.check().map_err(PsqlFormatError::UnsupportedStyle)?;
    let document = crate::parse(source).map_err(PsqlFormatError::Parse)?;
    let rendered = crate::render(source, &Variables::new()).map_err(PsqlFormatError::Parse)?;
    let mut text = String::new();
    let mut regions = Vec::new();
    let client = client_items(source, &document)
        .into_iter()
        .map(|text| span_of(source, text))
        .collect::<Vec<_>>();
    let mut copied_from = 0;
    for submission in formattable(source, &rendered, &client) {
        let range = submission.source.clone();
        let formatted =
            format_sql(&source[range.clone()], style).map_err(|error| PsqlFormatError::Sql {
                submission: range.clone(),
                error,
            })?;
        copy(&mut text, &mut regions, source, copied_from..range.start);
        let (sql, sql_regions) = formatted.into_parts();
        // The line break that ends a formatted document is not part of the
        // buffer: the copied source after it has its own.
        let kept = sql.strip_suffix('\n').unwrap_or(&sql);
        let base = text.len();
        text.push_str(kept);
        for region in sql_regions {
            let output = region.output();
            let output = output.start..output.end.min(kept.len());
            if output.is_empty() {
                continue;
            }
            let origin = match region.origin() {
                SourceOrigin::Token(span) => SourceOrigin::Token(shift(span, range.start)),
                SourceOrigin::Comment(span) => SourceOrigin::Comment(shift(span, range.start)),
                SourceOrigin::Copied(span) => SourceOrigin::Copied(shift(span, range.start)),
                other => other,
            };
            regions.push(MappedRegion::new(
                base + output.start..base + output.end,
                origin,
            ));
        }
        copied_from = range.end;
    }
    copy(&mut text, &mut regions, source, copied_from..source.len());
    let formatted = Formatted::from_parts(text, regions);
    validate(source, &document, &rendered, &formatted).map_err(PsqlFormatError::Invalid)?;
    Ok(formatted)
}

/// The submissions whose source psql sends unchanged, that hold no client-only
/// item, and that end at a `;` or at the end of the input.
///
/// An interpolation of a variable that is not set renders as its own text, so
/// the rendered text alone does not find every one.
fn formattable<'a>(
    source: &'a str,
    rendered: &'a Rendered,
    client: &'a [Range<usize>],
) -> impl Iterator<Item = crate::Submission> + 'a {
    rendered
        .submissions()
        .into_iter()
        .filter(move |submission| {
            let range = &submission.source;
            matches!(submission.end, None | Some(BoundaryKind::Semicolon))
                && rendered.sql()[submission.rendered.clone()] == source[range.clone()]
                && !client
                    .iter()
                    .any(|item| item.start < range.end && range.start < item.end)
        })
}

fn shift(span: Span, by: usize) -> Span {
    if span.is_synthetic() {
        return span;
    }
    Span::new(span.start() as usize + by, span.end() as usize + by)
        .expect("a span inside the psql source")
}

/// Copies `range` of the source to the output, byte for byte.
fn copy(text: &mut String, regions: &mut Vec<MappedRegion>, source: &str, range: Range<usize>) {
    if range.is_empty() {
        return;
    }
    let start = text.len();
    text.push_str(&source[range.clone()]);
    regions.push(MappedRegion::new(
        start..text.len(),
        SourceOrigin::Copied(
            Span::new(range.start, range.end).expect("a range of the psql source"),
        ),
    ));
}

/// The client-only items of a document, in order, as their exact text.
fn client_items<'a>(source: &'a str, document: &PsqlDocument<'a>) -> Vec<&'a str> {
    let text = |part: &str| &source[span_of(source, part)];
    document
        .items
        .iter()
        .filter_map(|item| match item {
            PsqlItem::Sql(_) | PsqlItem::Terminator(Terminator::Semi) => None,
            PsqlItem::Interpolation(interpolation) => Some(text(interpolation.text())),
            PsqlItem::Command(command) => Some(text(command.text())),
            PsqlItem::Terminator(Terminator::Send(send)) => Some(text(send.text())),
            PsqlItem::Terminator(Terminator::Reset(reset)) => Some(text(reset.text())),
            #[cfg(feature = "since-pg18")]
            PsqlItem::Terminator(Terminator::Discard(discard)) => Some(text(discard.text())),
            PsqlItem::CopyData(data) => {
                let rows = span_of(source, data.rows.text());
                let end = data
                    .end
                    .as_ref()
                    .map_or(rows.end, |end| span_of(source, end.marker.text()).end);
                Some(&source[rows.start..end])
            }
        })
        .collect()
}

/// The statements of one submission, rendered canonically, or the exact text
/// when it is not a strict SQL document.
fn statements(sql: &str) -> Result<Vec<String>, &str> {
    match pgtk_sql::document::parse_sql(sql) {
        Ok(document) => Ok(document
            .statements()
            .into_iter()
            .map(|statement| statement.render())
            .collect()),
        Err(_) => Err(sql),
    }
}

/// Checks a formatted psql candidate against its source.
fn validate(
    source: &str,
    document: &PsqlDocument<'_>,
    rendered: &Rendered,
    formatted: &Formatted,
) -> Result<(), ValidationError> {
    use ValidationErrorKind as Kind;
    let candidate = formatted.text();
    let reparsed = crate::parse(candidate)
        .map_err(|error| ValidationError::new(Kind::Reparse, error.to_string()))?;
    if client_items(source, document) != client_items(candidate, &reparsed) {
        return Err(ValidationError::new(
            Kind::Structure,
            "the meta-commands, interpolations, send commands or COPY data changed",
        ));
    }

    let rerendered = crate::render(candidate, &Variables::new())
        .map_err(|error| ValidationError::new(Kind::Reparse, error.to_string()))?;
    let before = rendered.submissions();
    let after = rerendered.submissions();
    if before.len() != after.len() {
        return Err(ValidationError::new(
            Kind::Structure,
            format!("{} query buffers became {}", before.len(), after.len()),
        ));
    }
    for (index, (old, new)) in before.iter().zip(&after).enumerate() {
        let old_sql = &rendered.sql()[old.rendered.clone()];
        let new_sql = &rerendered.sql()[new.rendered.clone()];
        if old.end != new.end {
            return Err(ValidationError::new(
                Kind::Structure,
                format!("query buffer {index} ends differently"),
            ));
        }
        if old_sql != new_sql && statements(old_sql) != statements(new_sql) {
            return Err(ValidationError::new(
                Kind::Semantics,
                format!("query buffer {index} sends different statements"),
            ));
        }
    }

    let mut previous_end = 0;
    for region in formatted.regions() {
        let (span, exact) = match region.origin() {
            SourceOrigin::Copied(span) => (span, &source[span.range()]),
            SourceOrigin::Comment(span) => {
                let text = &source[span.range()];
                (span, text)
            }
            SourceOrigin::Token(span) => {
                if (span.start() as usize) < previous_end {
                    return Err(ValidationError::new(
                        Kind::SourceMap,
                        "a token is mapped out of source order",
                    ));
                }
                previous_end = span.end() as usize;
                continue;
            }
            _ => continue,
        };
        if (span.start() as usize) < previous_end || candidate[region.output()] != *exact {
            return Err(ValidationError::new(
                Kind::SourceMap,
                format!(
                    "the region at {}..{} is not mapped to its exact source bytes in order",
                    span.start(),
                    span.end()
                ),
            ));
        }
        previous_end = span.end() as usize;
    }
    Ok(())
}
