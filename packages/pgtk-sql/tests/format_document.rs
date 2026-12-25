#![cfg(feature = "spans")]

//! Provenance-aware formatting of SQL documents (issue #11).
//!
//! Every case goes through the public seam, `formatter::format_sql`, and
//! checks the contract on its output: each source comment once, in order and
//! mapped to its exact bytes; the output parses to the same statements; and a
//! second formatting writes the same bytes.

use pgtk_sql::document::parse_sql;
use pgtk_sql::formatter::{
    CommaPosition, FormatError, FormatStyle, KeywordCase, SourceOrigin, UnsupportedStyle,
    format_sql, format_tokens_sql,
};
use recursa::{Pretty, PrettyConfig, PrettyConflictKind};

const WIDE: FormatStyle = FormatStyle::new(100, 2);
const NARROW: FormatStyle = FormatStyle::new(20, 2);

/// The comments of `source` as `--` and `/* */` texts, in order, without the line ending of a
/// line comment.
fn comments(source: &str) -> Vec<&str> {
    let lexed = pgtk_sql::lex(source);
    let mut spans = Vec::new();
    for gap in lexed.trivia_gaps() {
        for record in gap.trivia() {
            if record.kind().comment_style().is_some() {
                spans.push(record.span().range());
            }
        }
    }
    spans
        .into_iter()
        .map(|range| source[range].trim_end_matches(['\r', '\n']))
        .collect()
}

/// The statements of a document, rendered canonically.
fn statements(source: &str) -> Vec<String> {
    parse_sql(source)
        .expect("a strict document")
        .statements()
        .into_iter()
        .map(|statement| statement.render())
        .collect()
}

/// Formats `source` and checks every contract of a successful formatting.
fn format(source: &str, style: FormatStyle) -> String {
    let formatted = format_sql(source, style).unwrap_or_else(|error| panic!("{source:?}: {error}"));
    let output = formatted.text();

    // Comments: each once, in source order.
    assert_eq!(comments(output), comments(source), "{source:?}: comments");
    // Every comment region writes its exact source bytes, in source order.
    let mapped = formatted
        .regions()
        .iter()
        .filter_map(|region| match region.origin() {
            SourceOrigin::Comment(span) => Some((region.output(), span)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        mapped.len(),
        comments(source).len(),
        "{source:?}: comment map"
    );
    for window in mapped.windows(2) {
        assert!(
            window[0].1.end() <= window[1].1.start(),
            "{source:?}: map order"
        );
    }
    for (output_range, span) in &mapped {
        assert_eq!(&output[output_range.clone()], &source[span.range()]);
    }
    // The regions cover the output exactly once; layout is synthetic.
    let mut end = 0;
    for region in formatted.regions() {
        assert_eq!(region.output().start, end, "{source:?}: regions partition");
        end = region.output().end;
        if region.origin() == SourceOrigin::Synthetic {
            let text = &output[region.output()];
            assert!(
                text.chars().all(char::is_whitespace),
                "{source:?}: synthetic region {text:?} is layout"
            );
        }
    }
    assert_eq!(end, output.len());

    // Whitespace is LF only, and the output reparses to the same statements.
    assert!(!output.contains('\r'), "{source:?}: LF line endings");
    assert_eq!(
        statements(output),
        statements(source),
        "{source:?}: meaning"
    );
    #[cfg(feature = "postgres-oracle")]
    assert!(
        pgtk_oracle::parse_ok(output),
        "{source:?}: PostgreSQL accepts {output:?}"
    );

    // Idempotence.
    let again = format_sql(output, style).expect("the output formats");
    assert_eq!(again.text(), output, "{source:?}: second pass");
    output.to_owned()
}

#[test]
fn leading_comments_stay_before_the_first_statement() {
    let source = "-- leading\n/* block */ SELECT 1;";
    assert_eq!(format(source, WIDE), "-- leading\n/* block */ SELECT 1;\n");
}

#[test]
fn trailing_comments_stay_after_the_last_statement() {
    assert_eq!(
        format("SELECT 1; -- trailing", WIDE),
        "SELECT 1; -- trailing\n"
    );
    assert_eq!(
        format("SELECT 1\n/* after, with no semicolon */", WIDE),
        "SELECT 1 /* after, with no semicolon */\n"
    );
}

#[test]
fn a_comment_before_a_separator_stays_before_it() {
    // The statement separator.
    assert_eq!(
        format("SELECT 1 -- one\n;\nSELECT 2 /* two */ ;", WIDE),
        "SELECT 1 -- one\n;\nSELECT 2 /* two */;\n"
    );
    // A list separator, wide and narrow.
    let source = "SELECT a, b /* before the comma */ , c FROM t";
    assert_eq!(
        format(source, WIDE),
        "SELECT a, b /* before the comma */, c FROM t\n"
    );
    assert_eq!(
        format(source, NARROW),
        "SELECT\n  a,\n  b /* before the comma */,\n  c\nFROM t\n"
    );
}

#[test]
fn a_line_comment_forces_a_line_break() {
    let source = "select a, -- the key\n b from t";
    assert_eq!(
        format(source, WIDE),
        "select\n  a,\n  -- the key\n  b\nfrom t\n"
    );
    assert_eq!(
        format("SELECT f(-- argument\n1)", WIDE),
        "SELECT\n  f(\n    -- argument\n    1\n  )\n"
    );
}

#[test]
fn comments_around_optional_clauses_keep_their_anchor() {
    let source = "SELECT a FROM t /* before where */ WHERE a = 1";
    assert_eq!(
        format(source, WIDE),
        "SELECT a FROM t /* before where */ WHERE a = 1\n"
    );
    assert_eq!(
        format(source, NARROW),
        "SELECT a\nFROM t\n/* before where */ WHERE a = 1\n"
    );
    // The WHERE clause is absent, so the comment belongs to ORDER BY.
    assert_eq!(
        format("SELECT a FROM t /* no where */ ORDER BY a", WIDE),
        "SELECT a FROM t /* no where */ ORDER BY a\n"
    );
}

#[test]
fn a_comment_only_document_keeps_its_comments() {
    assert_eq!(
        format("-- only a comment\r\n\r\n/* and another */", WIDE),
        "-- only a comment\n\n/* and another */\n"
    );
    assert_eq!(format("", WIDE), "");
    assert_eq!(format("  \n\t", WIDE), "");
    assert_eq!(
        format("/* nested /* inner */ outer */", WIDE),
        "/* nested /* inner */ outer */\n"
    );
}

#[test]
fn adjacent_strings_keep_their_continuation() {
    // A line comment can join two fragments through its line break, and the
    // continued literal is one token, written exactly.
    let source = "SELECT 'a' -- between fragments\n'b'";
    assert_eq!(
        format(source, WIDE),
        "SELECT\n  'a' -- between fragments\n'b'\n"
    );
    // A block comment does not join fragments, so PostgreSQL rejects this,
    // and so does the formatter.
    assert!(matches!(
        format_sql("SELECT 'a' /* c */\n'b'", WIDE),
        Err(FormatError::Rejected(_))
    ));
}

#[test]
fn whitespace_is_canonical_and_one_blank_line_is_kept() {
    assert_eq!(
        format("SELECT 1;\r\n\r\n\r\n\r\nSELECT 2;SELECT 3;;", WIDE),
        "SELECT 1;\n\nSELECT 2;\nSELECT 3;\n;\n"
    );
    assert_eq!(
        format("SELECT a\r\n  -- crlf\r\n  , b FROM t;\r\n", WIDE),
        "SELECT\n  a -- crlf\n  ,\n  b\nFROM t;\n"
    );
}

#[test]
fn wide_and_narrow_layouts_keep_every_comment() {
    let source = "select employee_id, first_name, /* names */ last_name, salary \
                  from employees -- the table\n where salary > 1000 -- rich\n \
                  and department = 'x' order by salary desc; -- done";
    assert_eq!(
        format(source, WIDE),
        "select employee_id, first_name, /* names */ last_name, salary\nfrom employees\n\
         -- the table\nwhere salary > 1000\n  -- rich\n  and department = 'x'\n\
         order by salary desc; -- done\n"
    );
    assert_eq!(
        format(source, NARROW),
        "select\n  employee_id,\n  first_name,\n  /* names */ last_name,\n  salary\n\
         from employees\n-- the table\nwhere salary > 1000\n  -- rich\n  and department = 'x'\n\
         order by salary desc; -- done\n"
    );
}

#[test]
fn a_comment_that_no_layout_can_keep_is_a_conflict() {
    // A line comment inside the tight `.` of a qualified name: its line break
    // would split a boundary that the layout never breaks.
    let Err(FormatError::Conflict(conflict)) = format_sql("SELECT a.-- c\nb FROM t", WIDE) else {
        panic!("a line comment in a tight boundary is a conflict");
    };
    assert_eq!(
        conflict.kind(),
        PrettyConflictKind::LineCommentInTightBoundary
    );
    assert_eq!(conflict.comment().range(), 9..13);
    // A block comment there stays tight.
    assert_eq!(
        format("SELECT a. /* c */ b FROM t", WIDE),
        "SELECT a./* c */b FROM t\n"
    );
}

#[test]
fn the_source_map_names_each_token_and_comment() {
    let source = "select a -- c\nfrom t";
    let formatted = format_sql(source, WIDE).expect("formats");
    let output = formatted.text();
    let at = |needle: &str| output.find(needle).expect("in the output");
    let SourceOrigin::Token(select) = formatted.origin_at(at("select")).unwrap() else {
        panic!("a token");
    };
    assert_eq!(&source[select.range()], "select");
    let SourceOrigin::Comment(comment) = formatted.origin_at(at("-- c")).unwrap() else {
        panic!("a comment");
    };
    assert_eq!(&source[comment.range()], "-- c");
    assert_eq!(
        formatted.origin_at(at("\nfrom")),
        Some(SourceOrigin::Synthetic)
    );
    assert_eq!(formatted.origin_at(output.len()), None);
}

#[test]
fn invalid_source_is_not_formatted() {
    let Err(FormatError::Rejected(_)) = format_sql("SELECT FROM WHERE;", WIDE) else {
        panic!("invalid source is rejected");
    };
    // psql syntax is not SQL.
    assert!(matches!(
        format_sql("\\set x 1\nSELECT :x;", WIDE),
        Err(FormatError::Rejected(_))
    ));
}

#[test]
fn unsupported_style_settings_are_errors() {
    let cases = [
        (
            WIDE.with_keyword_case(KeywordCase::Upper),
            UnsupportedStyle::UppercaseKeywords,
        ),
        (
            WIDE.with_keyword_case(KeywordCase::Lower),
            UnsupportedStyle::LowercaseKeywords,
        ),
        (
            WIDE.with_comma_position(CommaPosition::Leading),
            UnsupportedStyle::LeadingCommas,
        ),
    ];
    for (style, expected) in cases {
        let Err(FormatError::UnsupportedStyle(unsupported)) = format_sql("SELECT 1", style) else {
            panic!("{style:?} is not supported");
        };
        assert_eq!(unsupported, expected);
    }
}

#[test]
fn a_detached_ast_formats_canonically_without_comments() {
    let source = "select a, -- c\n b from t";
    let document = parse_sql(source).expect("parses");
    let statement = document.statements()[0];
    // The AST alone carries no source: it renders canonically, keywords in
    // upper case and with no comment.
    assert_eq!(
        format_tokens_sql(statement, PrettyConfig::new(100, 2)),
        "SELECT a, b FROM t"
    );
    // The parsed item keeps them.
    let item = document.items().next().expect("one item");
    assert!(item.try_render().expect("renders").contains("-- c"));
}
