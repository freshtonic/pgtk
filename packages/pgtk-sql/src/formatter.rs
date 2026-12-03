//! PostgreSQL rendering through Recursa's structured Pretty capability.
//!
//! There are two kinds of formatting, and the boundary between them is
//! explicit:
//!
//! - **Source-preserving formatting** ([`format_sql`], with the `spans`
//!   feature) formats a complete, successfully parsed SQL document. It keeps
//!   every `--` and `/* */` comment exactly once, in source order, at its
//!   comment anchor; regenerates all other whitespace with LF line endings;
//!   and checks the candidate before it returns it. A comment that the layout
//!   cannot keep in place is an error, never a guess.
//! - **Canonical formatting** ([`format_tokens_sql`]) renders an AST value. A
//!   value built in code, or taken out of its parse, has no source and so no
//!   comments: it renders canonically, without them. Taking the AST out of a
//!   parse is the lossy step.

use recursa::{Pretty, PrettyConfig};

#[cfg(feature = "spans")]
pub use document_format::*;

/// Renders an AST node canonically, with caller-selected width and
/// indentation.
///
/// The rendering writes no source comments: a parsed value's comments belong
/// to its parse, and the value alone does not carry them. Use [`format_sql`]
/// (with the `spans` feature) to format a document with its comments.
pub fn format_tokens_sql(root: &impl Pretty, config: PrettyConfig) -> String {
    root.render_with(config)
}

/// The layout settings of a formatting.
///
/// Only keywords as written and trailing commas are supported. The other
/// settings exist so that a caller that asks for them gets
/// [`UnsupportedStyle`], not a silently different layout.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FormatStyle {
    layout: PrettyConfig,
    keyword_case: KeywordCase,
    comma_position: CommaPosition,
}

impl FormatStyle {
    /// A style with the given maximum line width and indentation width, keywords as written
    /// and trailing commas.
    pub const fn new(max_width: usize, indent: usize) -> Self {
        Self {
            layout: PrettyConfig::new(max_width, indent),
            keyword_case: KeywordCase::AsWritten,
            comma_position: CommaPosition::Trailing,
        }
    }

    /// Sets the case of keywords.
    pub const fn with_keyword_case(mut self, keyword_case: KeywordCase) -> Self {
        self.keyword_case = keyword_case;
        self
    }

    /// Sets the position of list commas.
    pub const fn with_comma_position(mut self, comma_position: CommaPosition) -> Self {
        self.comma_position = comma_position;
        self
    }

    /// The width and indentation.
    pub const fn layout(&self) -> PrettyConfig {
        self.layout
    }

    /// The case of keywords.
    pub const fn keyword_case(&self) -> KeywordCase {
        self.keyword_case
    }

    /// The position of list commas.
    pub const fn comma_position(&self) -> CommaPosition {
        self.comma_position
    }

    /// Checks that the formatter supports every setting of this style.
    ///
    /// # Errors
    ///
    /// Returns the first setting that the formatter does not support.
    pub const fn check(&self) -> Result<PrettyConfig, UnsupportedStyle> {
        match self.keyword_case {
            KeywordCase::AsWritten => {}
            KeywordCase::Upper => return Err(UnsupportedStyle::UppercaseKeywords),
            KeywordCase::Lower => return Err(UnsupportedStyle::LowercaseKeywords),
        }
        if let CommaPosition::Leading = self.comma_position {
            return Err(UnsupportedStyle::LeadingCommas);
        }
        Ok(self.layout)
    }
}

/// The case in which keywords are written.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum KeywordCase {
    /// Each keyword as the source spells it. The only supported case. A value
    /// with no source, which [`format_tokens_sql`] renders, writes upper case.
    #[default]
    AsWritten,
    /// Every keyword `SELECT`. Not supported.
    Upper,
    /// Every keyword `select`. Not supported.
    Lower,
}

/// Where the comma of a broken list goes.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum CommaPosition {
    /// At the end of the line. The only supported position.
    #[default]
    Trailing,
    /// At the start of the next line. Not supported.
    Leading,
}

/// A style setting that the formatter does not support.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum UnsupportedStyle {
    /// [`KeywordCase::Upper`].
    UppercaseKeywords,
    /// [`KeywordCase::Lower`].
    LowercaseKeywords,
    /// [`CommaPosition::Leading`].
    LeadingCommas,
}

impl std::fmt::Display for UnsupportedStyle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::UppercaseKeywords => "upper-case keyword rendering is not supported",
            Self::LowercaseKeywords => "lower-case keyword rendering is not supported",
            Self::LeadingCommas => "leading comma rendering is not supported",
        })
    }
}

impl std::error::Error for UnsupportedStyle {}

#[cfg(feature = "spans")]
mod document_format {
    use std::fmt;
    use std::ops::Range;

    use recursa::{Pretty, PrettyConfig, PrettyConflict, Span};

    use super::{FormatStyle, UnsupportedStyle};
    use crate::CompletePart;
    use crate::document::{SqlDocument, SqlParseError, parse_sql};

    /// Where one region of formatted output comes from.
    #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
    #[non_exhaustive]
    pub enum SourceOrigin {
        /// A token of the source. The token may be written in another spelling, such as an
        /// upper-case keyword.
        Token(Span),
        /// A retained comment, written with exactly the bytes of this source span.
        Comment(Span),
        /// Source copied byte for byte, such as a psql directive or COPY data
        /// (`pgtk-psql` formatting).
        Copied(Span),
        /// Layout that the formatter wrote: whitespace, line breaks, or a token with no
        /// source.
        Synthetic,
    }

    /// One region of formatted output and where it comes from.
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct MappedRegion {
        output: Range<usize>,
        origin: SourceOrigin,
    }

    impl MappedRegion {
        /// A region of `output` bytes with its origin.
        pub const fn new(output: Range<usize>, origin: SourceOrigin) -> Self {
            Self { output, origin }
        }

        /// The byte range of the output.
        pub fn output(&self) -> Range<usize> {
            self.output.clone()
        }

        /// Where the region comes from.
        pub const fn origin(&self) -> SourceOrigin {
            self.origin
        }
    }

    /// The result of a successful formatting: the text, and the origin of each of its bytes.
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct Formatted {
        text: String,
        regions: Vec<MappedRegion>,
    }

    impl Formatted {
        /// Builds a result from its text and the regions that partition it.
        ///
        /// # Panics
        ///
        /// When the regions do not cover `text` exactly once, in order.
        pub fn from_parts(text: String, regions: Vec<MappedRegion>) -> Self {
            let mut end = 0;
            for region in &regions {
                assert_eq!(region.output.start, end, "regions partition the output");
                assert!(
                    region.output.end > region.output.start,
                    "regions are not empty"
                );
                end = region.output.end;
            }
            assert_eq!(end, text.len(), "regions partition the output");
            Self { text, regions }
        }

        /// The formatted text.
        pub fn text(&self) -> &str {
            &self.text
        }

        /// The formatted text, taken out of the result.
        pub fn into_text(self) -> String {
            self.text
        }

        /// The regions of the output in order. They cover every output byte exactly once.
        pub fn regions(&self) -> &[MappedRegion] {
            &self.regions
        }

        /// The origin of the output byte at `offset`, or `None` past the end.
        pub fn origin_at(&self, offset: usize) -> Option<SourceOrigin> {
            let index = self
                .regions
                .partition_point(|region| region.output.end <= offset);
            self.regions
                .get(index)
                .filter(|region| region.output.contains(&offset))
                .map(MappedRegion::origin)
        }

        /// Splits the result into its text and regions.
        pub fn into_parts(self) -> (String, Vec<MappedRegion>) {
            (self.text, self.regions)
        }
    }

    /// Why a formatting returned no output.
    #[non_exhaustive]
    pub enum FormatError<'input> {
        /// The source is not a strict SQL document. Invalid source is never formatted.
        Rejected(SqlParseError<'input>),
        /// The style asks for a setting that the formatter does not support.
        UnsupportedStyle(UnsupportedStyle),
        /// The layout cannot keep a comment at its anchor without moving, duplicating,
        /// dropping or commenting out syntax.
        Conflict(PrettyConflict),
        /// The candidate output failed its check, so it was not returned.
        Invalid(ValidationError),
    }

    impl fmt::Display for FormatError<'_> {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::Rejected(error) => write!(formatter, "cannot format: {error}"),
                Self::UnsupportedStyle(style) => style.fmt(formatter),
                Self::Conflict(conflict) => conflict.fmt(formatter),
                Self::Invalid(error) => error.fmt(formatter),
            }
        }
    }

    impl fmt::Debug for FormatError<'_> {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::Rejected(error) => formatter.debug_tuple("Rejected").field(error).finish(),
                Self::UnsupportedStyle(style) => formatter
                    .debug_tuple("UnsupportedStyle")
                    .field(style)
                    .finish(),
                Self::Conflict(conflict) => {
                    formatter.debug_tuple("Conflict").field(conflict).finish()
                }
                Self::Invalid(error) => formatter.debug_tuple("Invalid").field(error).finish(),
            }
        }
    }

    impl std::error::Error for FormatError<'_> {}

    /// The check of a formatted candidate that failed.
    #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
    #[non_exhaustive]
    pub enum ValidationErrorKind {
        /// The candidate is not a strict document.
        Reparse,
        /// The candidate has a different number of statements, or a statement that parses to
        /// a different statement.
        Semantics,
        /// The candidate does not hold exactly the source comments, in source order.
        Comments,
        /// A comment or copied region does not map to exactly its source bytes, or the mapped
        /// regions are out of source order.
        SourceMap,
        /// A psql candidate frames into different directives, payloads or query buffers
        /// (`pgtk-psql` formatting).
        Structure,
    }

    /// A formatted candidate that failed its check.
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub struct ValidationError {
        kind: ValidationErrorKind,
        detail: String,
    }

    impl ValidationError {
        /// A failed check and a description of it.
        pub fn new(kind: ValidationErrorKind, detail: impl Into<String>) -> Self {
            Self {
                kind,
                detail: detail.into(),
            }
        }

        /// The check that failed.
        pub const fn kind(&self) -> ValidationErrorKind {
            self.kind
        }

        /// A description of the failure, for people. Its text is not stable.
        pub fn detail(&self) -> &str {
            &self.detail
        }
    }

    impl fmt::Display for ValidationError {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                formatter,
                "formatted output failed its {:?} check: {}",
                self.kind, self.detail
            )
        }
    }

    impl std::error::Error for ValidationError {}

    /// Formats a complete PostgreSQL SQL document and keeps its comments.
    ///
    /// The source must be a strict document ([`parse_sql`]). Each statement is
    /// rendered by its Pretty layout with its retained comments at their anchors, and ends
    /// with its `;` when the source has one. Statements start on a new line, and one blank
    /// line between two statements is kept. A comment between two statements stays on the
    /// line of the text before it when the source has it there. Every other whitespace is
    /// regenerated, with LF line endings, and the output ends with one LF.
    ///
    /// The candidate is then checked: it must parse as a strict document, with the same
    /// statements, the same comments in the same order, and a source map that writes each
    /// comment with its exact source bytes. Nothing is returned unless every check passes.
    ///
    /// # Errors
    ///
    /// [`FormatError::Rejected`] for a source that is not a strict document,
    /// [`FormatError::UnsupportedStyle`] for a style setting that is not supported,
    /// [`FormatError::Conflict`] when a comment cannot keep its place, and
    /// [`FormatError::Invalid`] when the candidate fails its check.
    ///
    /// # Examples
    ///
    /// ```
    /// use pgtk_sql::formatter::{FormatStyle, format_sql};
    ///
    /// let source = "select a, -- the key\n b from t; /* done */";
    /// let formatted = format_sql(source, FormatStyle::new(20, 2)).expect("formats");
    /// assert_eq!(
    ///     formatted.text(),
    ///     "select\n  a,\n  -- the key\n  b\nfrom t; /* done */\n",
    /// );
    /// ```
    pub fn format_sql(source: &str, style: FormatStyle) -> Result<Formatted, FormatError<'_>> {
        let layout = style.check().map_err(FormatError::UnsupportedStyle)?;
        let document = parse_sql(source).map_err(FormatError::Rejected)?;
        let formatted = render_document(&document, layout).map_err(FormatError::Conflict)?;
        validate(source, &document, &formatted).map_err(FormatError::Invalid)?;
        Ok(formatted)
    }

    /// One retained comment of a source.
    struct SourceComment<'source> {
        /// The comment without the line ending of a line comment.
        text: &'source str,
        span: Span,
        line: bool,
    }

    /// The retained comments of a strictly lexed source, in order.
    fn comments(source: &str) -> Vec<SourceComment<'_>> {
        let lexed = crate::lex(source);
        let mut comments = Vec::new();
        for gap in lexed.trivia_gaps() {
            for record in gap.trivia() {
                let Some(style) = record.kind().comment_style() else {
                    continue;
                };
                let line = style == recursa::CommentStyle::Line;
                let text = &source[record.span().range()];
                let text = if line {
                    let text = text.strip_suffix('\n').unwrap_or(text);
                    text.strip_suffix('\r').unwrap_or(text)
                } else {
                    text
                };
                let start = record.span().start() as usize;
                comments.push(SourceComment {
                    text,
                    span: span(start, start + text.len()),
                    line,
                });
            }
        }
        comments
    }

    fn span(start: usize, end: usize) -> Span {
        Span::new(start, end).expect("a span inside a checked source span")
    }

    /// Formatted output under construction, with its regions.
    #[derive(Default)]
    struct Output {
        text: String,
        regions: Vec<MappedRegion>,
        /// Whether the current output line holds a statement.
        line_has_statement: bool,
    }

    impl Output {
        fn push(&mut self, text: &str, origin: SourceOrigin) {
            if text.is_empty() {
                return;
            }
            let start = self.text.len();
            self.text.push_str(text);
            match (self.regions.last_mut(), origin) {
                (Some(last), SourceOrigin::Synthetic) if last.origin == SourceOrigin::Synthetic => {
                    last.output.end = self.text.len();
                }
                _ => self
                    .regions
                    .push(MappedRegion::new(start..self.text.len(), origin)),
            }
            if text.contains('\n') {
                self.line_has_statement = false;
            }
        }

        fn at_line_start(&self) -> bool {
            self.text.is_empty() || self.text.ends_with('\n')
        }

        /// Separates the next text from the output, given the line breaks of the source
        /// whitespace before it. One blank line is kept; more are not.
        fn separate(&mut self, source_newlines: usize, force_line: bool) {
            if self.text.is_empty() {
                return;
            }
            if source_newlines == 0 && !force_line {
                if !self.at_line_start() {
                    self.push(" ", SourceOrigin::Synthetic);
                }
                return;
            }
            if !self.at_line_start() {
                self.push("\n", SourceOrigin::Synthetic);
            }
            if source_newlines >= 2 && !self.text.ends_with("\n\n") {
                self.push("\n", SourceOrigin::Synthetic);
            }
        }

        fn finish(mut self) -> Formatted {
            if !self.at_line_start() {
                self.push("\n", SourceOrigin::Synthetic);
            }
            Formatted::from_parts(self.text, self.regions)
        }
    }

    /// Renders the document with its comments: the layout half of [`format_sql`].
    fn render_document(
        document: &SqlDocument<'_>,
        layout: PrettyConfig,
    ) -> Result<Formatted, PrettyConflict> {
        let source = document.source();
        let comments = comments(source);
        let mut output = Output::default();
        // The source offset after the last text written, to count the line breaks before the
        // next one.
        let mut cursor = 0;
        // The end of the last comment that a statement's rendering wrote.
        let mut written = 0;
        for part in document.parts() {
            match part {
                CompletePart::Island(island) => {
                    let span = island.span();
                    let newlines = source[cursor..span.start() as usize].matches('\n').count();
                    output.separate(newlines, output.line_has_statement);
                    let (text, map) = island.parsed().try_render_mapped_with(layout)?;
                    push_rendering(&mut output, &text, map.entries());
                    // A final island with no `;` owns the comments after it as the end trivia
                    // of its parse, and the end gap of the frame holds the same comments:
                    // write each once.
                    written = map
                        .entries()
                        .iter()
                        .filter(|entry| entry.is_comment())
                        .map(|entry| entry.source().end() as usize)
                        .fold(written, usize::max);
                    let range = span.range();
                    if source[range.clone()].ends_with(';') {
                        output.push(
                            ";",
                            SourceOrigin::Token(self::span(range.end - 1, range.end)),
                        );
                    }
                    output.line_has_statement = true;
                    cursor = range.end;
                }
                CompletePart::Gap(gap) => {
                    let range = gap.span().range();
                    for comment in comments.iter().filter(|comment| {
                        let start = comment.span.start() as usize;
                        range.contains(&start) && start >= written
                    }) {
                        let start = comment.span.start() as usize;
                        let newlines = source[cursor..start].matches('\n').count();
                        output.separate(newlines, false);
                        output.push(comment.text, SourceOrigin::Comment(comment.span));
                        if comment.line {
                            output.push("\n", SourceOrigin::Synthetic);
                        }
                        cursor = comment.span.end() as usize;
                    }
                }
                CompletePart::Line(region) | CompletePart::Delimited(region) => {
                    unreachable!(
                        "the SQL document grammar frames no line or delimited region ({:?})",
                        region.span()
                    )
                }
                CompletePart::Payload(payload) => {
                    unreachable!(
                        "the SQL document grammar frames no payload ({:?})",
                        payload.span()
                    )
                }
            }
        }
        Ok(output.finish())
    }

    /// Appends one Pretty rendering, mapping its tokens and comments and the layout between.
    fn push_rendering(output: &mut Output, text: &str, entries: &[recursa::SourceMapEntry]) {
        let mut written = 0;
        for entry in entries {
            let range = entry.output();
            if range.start < written || range.is_empty() {
                continue;
            }
            output.push(&text[written..range.start], SourceOrigin::Synthetic);
            let source = entry.source();
            let origin = if entry.is_comment() {
                SourceOrigin::Comment(source)
            } else if source.is_synthetic() {
                SourceOrigin::Synthetic
            } else {
                SourceOrigin::Token(source)
            };
            output.push(&text[range.clone()], origin);
            written = range.end;
        }
        output.push(&text[written..], SourceOrigin::Synthetic);
    }

    /// Checks a formatted candidate against its source: the transactional half of
    /// [`format_sql`].
    fn validate(
        source: &str,
        document: &SqlDocument<'_>,
        formatted: &Formatted,
    ) -> Result<(), ValidationError> {
        use ValidationErrorKind as Kind;
        let candidate = formatted.text();
        let reparsed = parse_sql(candidate)
            .map_err(|error| ValidationError::new(Kind::Reparse, error.to_string()))?;

        let before = fingerprints(document);
        let after = fingerprints(&reparsed);
        if before.len() != after.len() {
            return Err(ValidationError::new(
                Kind::Semantics,
                format!("{} items became {}", before.len(), after.len()),
            ));
        }
        if let Some(index) = (0..before.len()).find(|&index| before[index] != after[index]) {
            return Err(ValidationError::new(
                Kind::Semantics,
                format!("statement {index} changed"),
            ));
        }

        let expected = comments(source);
        let written = comments(candidate);
        let texts = |comments: &[SourceComment<'_>]| {
            comments
                .iter()
                .map(|comment| comment.text.to_owned())
                .collect::<Vec<_>>()
        };
        if texts(&expected) != texts(&written) {
            return Err(ValidationError::new(
                Kind::Comments,
                format!(
                    "{} source comments, {} in the output, or not in source order",
                    expected.len(),
                    written.len()
                ),
            ));
        }

        let mapped = formatted
            .regions()
            .iter()
            .filter_map(|region| match region.origin() {
                SourceOrigin::Comment(span) => Some((region.output(), span)),
                _ => None,
            })
            .collect::<Vec<_>>();
        if mapped.len() != expected.len() {
            return Err(ValidationError::new(
                Kind::SourceMap,
                format!(
                    "{} comments mapped for {} source comments",
                    mapped.len(),
                    expected.len()
                ),
            ));
        }
        for ((output, span), comment) in mapped.iter().zip(&expected) {
            if *span != comment.span || candidate[output.clone()] != *comment.text {
                return Err(ValidationError::new(
                    Kind::SourceMap,
                    format!(
                        "the comment at {}..{} is not mapped to its exact bytes",
                        comment.span.start(),
                        comment.span.end()
                    ),
                ));
            }
        }
        Ok(())
    }

    /// The canonical rendering of each item of a document, without comments: two documents
    /// with equal fingerprints hold the same statements.
    fn fingerprints(document: &SqlDocument<'_>) -> Vec<Option<String>> {
        document
            .items()
            .map(|item| {
                item.ast()
                    .statement
                    .as_ref()
                    .map(|statement| statement.render())
            })
            .collect()
    }
}
