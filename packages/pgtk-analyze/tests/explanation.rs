//! The Explanation of a Diagnostic (issue #78): what PostgreSQL does not
//! say. The PostgreSQL part does not change.

use pgtk_analyze::{
    AnalyzeError, Analyzer, Diagnostic, Explanation, GRAMMAR_VERSION, Session, Settings,
    TargetVersion,
};
use pgtk_catalog::Catalog;

fn catalog() -> Catalog {
    pgtk_catalog::fixture::pg17()
}

fn error_for(catalog: &Catalog, target: TargetVersion, sql: &str) -> AnalyzeError {
    let settings = Settings::new(catalog, target, ["public"]).unwrap();
    let analyzer = Analyzer::new(catalog, settings);
    match analyzer.analyze_sql(sql, &[], &Session::new()) {
        Ok(_) => panic!("PostgreSQL rejects {sql:?}"),
        Err(error) => error,
    }
}

fn diagnostic_for(catalog: &Catalog, target: TargetVersion, sql: &str) -> Diagnostic {
    match error_for(catalog, target, sql) {
        AnalyzeError::Diagnostic(d) => *d,
        other => panic!("{sql:?} must be a Diagnostic, not {other:?}"),
    }
}

fn diagnostic(sql: &str) -> Diagnostic {
    diagnostic_for(&catalog(), GRAMMAR_VERSION, sql)
}

/// The text under the primary label of `explanation` in `sql`, and the
/// text of the label.
fn primary(sql: &str, explanation: &Explanation) -> (String, String) {
    let label = explanation.primary_label().expect("a primary label");
    (sql[label.span.clone()].to_owned(), label.text.clone())
}

#[test]
fn an_undefined_column_suggests_the_nearest_column() {
    let sql = "SELECT relnmae FROM pg_class";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42703");
    assert_eq!(d.message, r#"column "relnmae" does not exist"#);
    assert_eq!(d.position, Some(8));
    assert_eq!(d.explanation.help, ["did you mean `relname`?"]);
    assert_eq!(
        d.explanation.notes,
        ["the only table in scope is `pg_class`"]
    );
    assert_eq!(
        primary(sql, &d.explanation),
        (
            "relnmae".to_owned(),
            "no table in scope has a column of this name".to_owned()
        )
    );
}

#[test]
fn an_undefined_column_lists_the_tables_in_scope() {
    let sql = "SELECT nothing_like_it FROM pg_class c, pg_namespace n";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42703");
    assert!(d.explanation.help.is_empty());
    assert_eq!(d.explanation.notes, ["the tables in scope are `c` and `n`"]);
}

#[test]
fn a_qualified_undefined_column_suggests_a_column_of_its_table() {
    let sql = "SELECT c.relnmae FROM pg_class c";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42703");
    assert_eq!(d.message, "column c.relnmae does not exist");
    assert_eq!(d.explanation.help, ["did you mean `relname`?"]);
    assert_eq!(
        primary(sql, &d.explanation),
        (
            "c.relnmae".to_owned(),
            "`c` has no column of this name".to_owned()
        )
    );
}

#[test]
fn an_undefined_table_suggests_the_nearest_table() {
    let sql = "SELECT * FROM pg_clas";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42P01");
    assert_eq!(d.message, r#"relation "pg_clas" does not exist"#);
    assert_eq!(d.explanation.help, ["did you mean `pg_class`?"]);
    assert_eq!(
        primary(sql, &d.explanation),
        (
            "pg_clas".to_owned(),
            "no relation of this name is in the search path".to_owned()
        )
    );
}

#[test]
fn a_qualified_undefined_table_suggests_a_table_of_its_schema() {
    let sql = "SELECT * FROM pg_catalog.pg_clas";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42P01");
    assert_eq!(d.explanation.help, ["did you mean `pg_catalog.pg_class`?"]);
    assert_eq!(
        primary(sql, &d.explanation).0,
        "pg_catalog.pg_clas".to_owned()
    );
}

#[cfg(feature = "since-pg16")]
#[test]
fn a_construct_newer_than_the_target_version_is_labelled() {
    let sql = "SELECT * FROM (SELECT 1 AS a)";
    let d = diagnostic_for(&catalog(), TargetVersion::Pg15, sql);
    assert_eq!(d.sqlstate, "42601");
    assert_eq!(d.message, "subquery in FROM must have an alias");
    let label = d.explanation.primary_label().expect("a label");
    assert_eq!(label.text, "needs PostgreSQL 16");
    assert_eq!(
        d.explanation.notes,
        ["the target version is PostgreSQL 15, and this needs PostgreSQL 16 or later"]
    );
}

#[test]
fn a_rejection_carries_its_explanation() {
    let sql = "SELECT a, FROM t";
    let AnalyzeError::Rejected(rejection) = error_for(&catalog(), GRAMMAR_VERSION, sql) else {
        panic!("PostgreSQL's parser rejects {sql:?}");
    };
    assert_eq!(rejection.sqlstate(), "42601");
    assert_eq!(rejection.message(), r#"syntax error at or near "FROM""#);
    assert_eq!(
        primary(sql, rejection.explanation()),
        (
            "FROM".to_owned(),
            "expected an expression or `*`".to_owned()
        )
    );
}
