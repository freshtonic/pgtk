//! Source-preserving formatting of psql documents (issue #11).
//!
//! The SQL that psql sends unchanged is formatted with its comments; every
//! client-only region is copied byte for byte, and psql sends the same query
//! buffers before and after.

use pgtk_psql::format::{PsqlFormatError, format};
use pgtk_psql::{Variables, render};
use pgtk_sql::formatter::{FormatStyle, KeywordCase, SourceOrigin, UnsupportedStyle};

const WIDE: FormatStyle = FormatStyle::new(100, 2);
const NARROW: FormatStyle = FormatStyle::new(20, 2);

/// The text of each query buffer that psql sends with no variables set.
fn submissions(source: &str) -> Vec<String> {
    let rendered = render(source, &Variables::new()).expect("renders");
    rendered
        .submissions()
        .into_iter()
        .map(|submission| rendered.sql()[submission.rendered].to_owned())
        .collect()
}

/// Formats `source` and checks the contract of a successful formatting.
fn check(source: &str, style: FormatStyle) -> String {
    let formatted = format(source, style).unwrap_or_else(|error| panic!("{source:?}: {error}"));
    let output = formatted.text();
    // Copied regions and comments are their exact source bytes, in source order.
    let mut previous = 0;
    let mut end = 0;
    for region in formatted.regions() {
        assert_eq!(region.output().start, end, "{source:?}: regions partition");
        end = region.output().end;
        if let SourceOrigin::Copied(span) | SourceOrigin::Comment(span) = region.origin() {
            assert_eq!(
                &output[region.output()],
                &source[span.range()],
                "{source:?}"
            );
            assert!(span.start() as usize >= previous, "{source:?}: monotone");
            previous = span.end() as usize;
        }
    }
    assert_eq!(end, output.len());
    // The same number of buffers.
    assert_eq!(
        submissions(output).len(),
        submissions(source).len(),
        "{source:?}: submissions"
    );
    // Idempotence.
    let again = format(output, style).expect("the output formats");
    assert_eq!(again.text(), output, "{source:?}: second pass");
    output.to_owned()
}

#[test]
fn sql_buffers_are_formatted_and_directives_copied() {
    let source = "\\set ON_ERROR_STOP on\n\\pset   format   aligned\nselect a, -- the key\n b from t;\n\\echo   done\n";
    // Before 15 psql does not send a `--` comment, so the text it sends is
    // not the source of the buffer and the buffer is copied.
    #[cfg(feature = "since-pg15")]
    let expected = "\\set ON_ERROR_STOP on\n\\pset   format   aligned\nselect\n  a,\n  -- the key\n  b\nfrom t;\n\\echo   done\n";
    #[cfg(not(feature = "since-pg15"))]
    let expected = source;
    assert_eq!(check(source, WIDE), expected);
}

#[test]
fn a_buffer_with_an_interpolation_is_copied() {
    let source =
        "\\set id 1\nselect  a  from t where id = :id;\nselect :'name' ,  1;\nselect   2 ;\n";
    assert_eq!(
        check(source, WIDE),
        "\\set id 1\nselect  a  from t where id = :id;\nselect :'name' ,  1;\nselect 2;\n"
    );
}

#[test]
fn send_commands_and_their_buffers_are_copied() {
    // `\g` ends the first buffer and `\gx` the second; `\;` joins two
    // statements into one buffer. Each is copied exactly.
    let source = "select  1 \\g\nselect  2\n\\gx\nselect 3 \\; select 4;\nselect  5 ;\n";
    assert_eq!(
        check(source, NARROW),
        "select  1 \\g\nselect  2\n\\gx\nselect 3 \\; select 4;\nselect 5;\n"
    );
}

#[test]
fn copy_data_and_its_control_line_are_copied() {
    let source = "copy  t  from stdin;\n1\t-- not a comment\n2\t;\n\\.\nselect   1;\n\\copy t from stdin\na\tb\n\\.\n";
    assert_eq!(
        check(source, WIDE),
        "copy t from stdin;\n1\t-- not a comment\n2\t;\n\\.\nselect 1;\n\\copy t from stdin\na\tb\n\\.\n"
    );
}

#[test]
fn an_inactive_branch_is_copied() {
    let source = "\\if false\nselect   1;\n\\else\nselect   2;\n\\endif\n";
    assert_eq!(
        check(source, WIDE),
        "\\if false\nselect   1;\n\\else\nselect 2;\n\\endif\n"
    );
}

#[test]
fn crlf_outside_the_formatted_sql_is_kept() {
    let source = "\\echo a\r\nselect  1 ;\r\n-- between\r\nselect  2 ;\r\n";
    assert_eq!(
        check(source, WIDE),
        "\\echo a\r\nselect 1;\r\n-- between\r\nselect 2;\r\n"
    );
}

#[test]
fn the_submissions_send_the_same_statements() {
    let source =
        "-- head\nselect a,b from t where a=1;\n/* lead */ insert into t values (1),(2);\nselect 3";
    let output = check(source, NARROW);
    let before = submissions(source);
    let after = submissions(&output);
    for (old, new) in before.iter().zip(&after) {
        let statements = |sql: &str| {
            pgtk_sql::document::parse_sql(sql)
                .expect("strict")
                .statements()
                .into_iter()
                .map(recursa::Pretty::render)
                .collect::<Vec<_>>()
        };
        assert_eq!(statements(old), statements(new));
    }
}

#[test]
fn invalid_sql_in_a_sent_buffer_is_an_error() {
    let source = "\\echo x\nselect from where;\n";
    let Err(PsqlFormatError::Sql { submission, .. }) = format(source, WIDE) else {
        panic!("invalid SQL is not formatted");
    };
    assert_eq!(&source[submission], "select from where;");
}

#[test]
fn unsupported_style_settings_are_errors() {
    let style = WIDE.with_keyword_case(KeywordCase::Lower);
    assert!(matches!(
        format("select 1;", style),
        Err(PsqlFormatError::UnsupportedStyle(
            UnsupportedStyle::LowercaseKeywords
        ))
    ));
}

/// Every PostgreSQL regression script formats, or names the query buffer
/// whose SQL is not strict SQL: the scripts test errors on purpose. No script
/// fails its check or meets a comment conflict, and each output is stable on a
/// second pass.
#[test]
fn every_regression_script_formats_or_names_its_invalid_sql() {
    let directory = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../vendor/postgres/src/test/regress/sql"
    );
    let mut paths: Vec<_> = std::fs::read_dir(directory)
        .expect("the vendored PostgreSQL submodule must be checked out")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "sql"))
        .collect();
    paths.sort();
    let mut formatted = 0;
    for path in &paths {
        let Ok(source) = std::fs::read_to_string(path) else {
            continue;
        };
        match format(&source, FormatStyle::default()) {
            Ok(output) => {
                formatted += 1;
                let again = format(output.text(), FormatStyle::default())
                    .unwrap_or_else(|error| panic!("{path:?}: second pass: {error}"));
                assert_eq!(again.text(), output.text(), "{path:?}: second pass");
            }
            Err(PsqlFormatError::Sql {
                error: pgtk_sql::formatter::FormatError::Rejected(_),
                ..
            }) => {}
            Err(error) => panic!("{path:?}: {error}"),
        }
    }
    assert!(
        formatted > paths.len() / 2,
        "{formatted} of {} formatted",
        paths.len()
    );
}
