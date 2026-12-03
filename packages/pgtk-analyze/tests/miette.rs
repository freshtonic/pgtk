//! The miette Diagnostics of a Rejection and a Diagnostic (issue #79): the
//! SQLSTATE is the code, PostgreSQL's message is the message, and the labels,
//! notes and help are the Explanation's, with no text added.

use miette::{Diagnostic as _, GraphicalReportHandler, GraphicalTheme, Report};
use pgtk_analyze::{AnalyzeError, Analyzer, GRAMMAR_VERSION, Session, Settings};

fn error(sql: &str) -> AnalyzeError {
    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, GRAMMAR_VERSION, ["public"]).unwrap();
    let analyzer = Analyzer::new(&catalog, settings);
    match analyzer.analyze_sql(sql, &[], &Session::new()) {
        Ok(_) => panic!("PostgreSQL rejects {sql:?}"),
        Err(error) => error,
    }
}

/// The report of `sql`, drawn with no colours.
fn render(sql: &str) -> String {
    let report = Report::new(error(sql)).with_source_code(sql.to_owned());
    let mut out = String::new();
    GraphicalReportHandler::new_themed(GraphicalTheme::unicode_nocolor())
        .with_width(100)
        .render_report(&mut out, report.as_ref())
        .unwrap();
    out
}

#[test]
fn a_rejection_is_its_sqlstate_message_and_labels() {
    let sql = "SELECT relname, FROM pg_class";
    let error = error(sql);
    let AnalyzeError::Rejected(rejection) = &error else {
        panic!("a Rejection, not {error:?}");
    };
    assert_eq!(rejection.code().unwrap().to_string(), "42601");
    assert_eq!(rejection.to_string(), r#"syntax error at or near "FROM""#);
    let labels: Vec<_> = rejection.labels().unwrap().collect();
    assert_eq!(labels.len(), rejection.explanation().labels.len());
    assert!(labels[0].primary());
    assert_eq!(
        &sql[labels[0].offset()..labels[0].offset() + labels[0].len()],
        "FROM"
    );
    assert_eq!(
        labels[0].label(),
        Some(rejection.explanation().labels[0].text.as_str())
    );
    // The AnalyzeError is the same miette Diagnostic.
    assert_eq!(error.code().unwrap().to_string(), "42601");
    assert_eq!(error.to_string(), rejection.to_string());
}

#[test]
fn a_diagnostic_is_its_sqlstate_message_labels_notes_and_help() {
    let sql = "SELECT relnmae FROM pg_class";
    let error = error(sql);
    let AnalyzeError::Diagnostic(diagnostic) = &error else {
        panic!("a Diagnostic, not {error:?}");
    };
    assert_eq!(diagnostic.code().unwrap().to_string(), "42703");
    assert_eq!(diagnostic.to_string(), r#"column "relnmae" does not exist"#);
    assert_eq!(
        diagnostic.help().unwrap().to_string(),
        diagnostic.explanation.help.join("\n")
    );
    let related: Vec<String> = diagnostic
        .related()
        .unwrap()
        .map(|related| related.to_string())
        .collect();
    assert_eq!(related, [diagnostic.explanation.notes.join("\n")]);
    assert_eq!(
        render(sql),
        "\
42703

  × column \"relnmae\" does not exist
   ╭────
 1 │ SELECT relnmae FROM pg_class
   ·        ───┬───
   ·           ╰── no table in scope has a column of this name
   ╰────
  help: did you mean `relname`?

Advice: 
  ☞ the only table in scope is `pg_class`
"
    );
}

#[test]
fn an_unsupported_outcome_has_no_code() {
    let error = AnalyzeError::from(pgtk_analyze::Unsupported {
        what: "a test".to_owned(),
        span: Some(0..6),
    });
    assert!(error.code().is_none());
    assert_eq!(error.labels().unwrap().count(), 1);
}
