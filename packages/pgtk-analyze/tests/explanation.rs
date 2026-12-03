//! The Explanation of a Diagnostic (issues #78 and #83): what PostgreSQL
//! does not say. The PostgreSQL part does not change.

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

/// Each label of `explanation` as the text under it, its text, and whether
/// it is primary.
fn labels(sql: &str, explanation: &Explanation) -> Vec<(String, String, bool)> {
    explanation
        .labels
        .iter()
        .map(|label| {
            (
                sql[label.span.clone()].to_owned(),
                label.text.clone(),
                label.primary,
            )
        })
        .collect()
}

fn label(under: &str, text: &str, primary: bool) -> (String, String, bool) {
    (under.to_owned(), text.to_owned(), primary)
}

#[test]
fn an_undefined_function_gives_the_argument_types_and_the_nearest_signatures() {
    let sql = "SELECT lower(1)";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42883");
    assert_eq!(d.message, "function lower(integer) does not exist");
    assert_eq!(d.position, Some(8));
    assert_eq!(
        labels(sql, &d.explanation),
        [
            label(
                "lower",
                "no function of this name takes these argument types",
                true
            ),
            label("1", "has type `integer`", false),
        ]
    );
    assert_eq!(
        d.explanation.notes,
        ["the signatures are `lower(text)`, `lower(anyrange)` and `lower(anymultirange)`"]
    );
}

#[test]
fn an_undefined_function_with_many_overloads_shows_the_nearest_three() {
    let sql = "SELECT substr(1, 'a', true, 4)";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42883");
    assert_eq!(
        d.explanation.notes,
        [
            "the nearest 3 of the 4 signatures are `substr(text, integer, integer)`, \
             `substr(bytea, integer, integer)` and `substr(text, integer)`"
        ]
    );
    assert_eq!(labels(sql, &d.explanation).len(), 5);
}

#[test]
fn an_undefined_function_name_suggests_the_nearest_name() {
    let sql = "SELECT lowr('a')";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42883");
    assert_eq!(d.message, "function lowr(unknown) does not exist");
    assert_eq!(d.explanation.help, ["did you mean `lower`?"]);
    assert_eq!(
        labels(sql, &d.explanation),
        [
            label(
                "lowr",
                "no function of this name is in the search path",
                true
            ),
            label("'a'", "has type `unknown`", false),
        ]
    );
}

#[test]
fn a_qualified_undefined_function_name_suggests_a_name_of_its_schema() {
    let sql = "SELECT pg_catalog.lowr('a')";
    let d = diagnostic(sql);
    assert_eq!(d.explanation.help, ["did you mean `pg_catalog.lower`?"]);
    assert_eq!(
        primary(sql, &d.explanation),
        (
            "pg_catalog.lowr".to_owned(),
            "no function of this name is in schema `pg_catalog`".to_owned()
        )
    );
}

#[test]
fn an_undefined_procedure_suggests_only_procedures() {
    let sql = "CALL nope(1)";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42883");
    assert_eq!(d.message, "procedure nope(integer) does not exist");
    assert!(d.explanation.help.is_empty());
    assert_eq!(
        primary(sql, &d.explanation).1,
        "no procedure of this name is in the search path"
    );
}

#[test]
fn a_union_type_mismatch_labels_each_side_with_its_type() {
    let sql = "SELECT 1 UNION SELECT 'a'::text";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42804");
    assert_eq!(d.message, "UNION types integer and text cannot be matched");
    assert_eq!(
        labels(sql, &d.explanation),
        [
            label("'a'", "has type `text`", true),
            label("1", "has type `integer`", false),
        ]
    );
    assert_eq!(
        d.explanation.notes,
        [
            "`integer` is a numeric type and `text` is a string type, and a common type must be of one category"
        ]
    );
    assert_eq!(
        d.explanation.help,
        ["cast one of them to the type of the other"]
    );
}

#[test]
fn a_case_type_mismatch_labels_each_side_with_its_type() {
    let sql = "SELECT CASE WHEN true THEN 1 ELSE 'a'::text END";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42804");
    assert_eq!(d.message, "CASE types text and integer cannot be matched");
    assert_eq!(
        labels(sql, &d.explanation),
        [
            label("1", "has type `integer`", true),
            label("'a'::text", "has type `text`", false),
        ]
    );
}

#[test]
fn common_type_mismatches_label_each_side_with_its_type() {
    for (sql, message) in [
        (
            "SELECT coalesce(1, now())",
            "COALESCE types integer and timestamp with time zone cannot be matched",
        ),
        (
            "SELECT ARRAY[1, now()]",
            "ARRAY types integer and timestamp with time zone cannot be matched",
        ),
        (
            "VALUES (1), (now())",
            "VALUES types integer and timestamp with time zone cannot be matched",
        ),
    ] {
        let d = diagnostic(sql);
        assert_eq!(d.sqlstate, "42804", "{sql}");
        assert_eq!(d.message, message, "{sql}");
        assert_eq!(
            labels(sql, &d.explanation),
            [
                label("now()", "has type `timestamp with time zone`", true),
                label("1", "has type `integer`", false),
            ],
            "{sql}"
        );
    }
}

#[test]
fn an_impossible_cast_labels_the_operand_and_the_target_type() {
    let sql = "SELECT 1::int4::date";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42846");
    assert_eq!(d.message, "cannot cast type integer to date");
    assert_eq!(
        labels(sql, &d.explanation),
        [
            label("1::int4", "has type `integer`", true),
            label("date", "is the type `date`", false),
        ]
    );
    assert_eq!(
        d.explanation.notes,
        ["no cast from `integer` to `date` is in the catalog"]
    );
}

#[test]
fn an_assignment_type_mismatch_labels_the_value_and_the_column() {
    let sql = "INSERT INTO pg_class (relpages) VALUES (now())";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42804");
    assert_eq!(
        d.message,
        r#"column "relpages" is of type integer but expression is of type timestamp with time zone"#
    );
    assert_eq!(
        labels(sql, &d.explanation),
        [
            label("now()", "has type `timestamp with time zone`", true),
            label("relpages", "is of type `integer`", false),
        ]
    );
    assert_eq!(d.explanation.help, ["cast the expression to `integer`"]);
}

#[test]
fn a_condition_of_the_wrong_type_is_labelled_with_its_type() {
    let sql = "SELECT 1 WHERE 1";
    let d = diagnostic(sql);
    assert_eq!(d.sqlstate, "42804");
    assert_eq!(
        d.message,
        "argument of WHERE must be type boolean, not type integer"
    );
    assert_eq!(
        labels(sql, &d.explanation),
        [label("1", "has type `integer`", true)]
    );
    assert_eq!(d.explanation.notes, ["WHERE needs a `boolean` value"]);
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
