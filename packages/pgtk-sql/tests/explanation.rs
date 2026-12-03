#![cfg(feature = "spans")]

//! The Explanation of a Rejection (issue #78): what PostgreSQL does not say.
//!
//! A syntax error has a primary label on the token at the error, which names
//! the tokens that the grammar expects there in words. The PostgreSQL part
//! does not change.

use pgtk_sql::document::{SqlParseError, parse_sql};
use pgtk_sql::explanation::{Explanation, Label};
use pgtk_sql::rejection::Rejection;

/// The Rejection of the strict document parse of `source`.
fn rejection(source: &str) -> Rejection {
    let Err(SqlParseError::Rejected(rejection)) = parse_sql(source) else {
        panic!("pgtk-sql must reject {source:?}");
    };
    rejection.rejection()
}

/// The primary label of the Rejection of `source`: the text it covers and
/// what it says.
fn primary(source: &str) -> (String, String) {
    let rejection = rejection(source);
    let label = rejection
        .explanation()
        .primary_label()
        .unwrap_or_else(|| panic!("{source:?} has no primary label"));
    (source[label.span.clone()].to_owned(), label.text.clone())
}

#[test]
fn a_missing_expression_is_expected_in_words() {
    assert_eq!(
        primary("SELECT a, FROM t"),
        (
            "FROM".to_owned(),
            "expected an expression or `*`".to_owned()
        )
    );
    assert_eq!(
        primary("SELECT * FROM t WHERE"),
        (String::new(), "expected an expression".to_owned())
    );
}

#[test]
fn the_label_at_end_of_input_is_empty_and_at_the_end() {
    let source = "SELECT 1 +";
    let rejection = rejection(source);
    let label = rejection.explanation().primary_label().expect("a label");
    assert_eq!(label.span, source.len()..source.len());
}

#[test]
fn a_single_expected_keyword_is_named() {
    assert_eq!(
        primary("SELECT a FROM t GROUP x"),
        ("x".to_owned(), "expected `BY`".to_owned())
    );
}

#[test]
fn a_missing_name_is_expected() {
    assert_eq!(
        primary("CREATE TABLE (a int)"),
        ("(".to_owned(), "expected a name".to_owned())
    );
}

#[test]
fn many_keywords_go_in_a_note() {
    let rejection = rejection("SELECT 1 FROM WHERE");
    let explanation = rejection.explanation();
    let label = explanation.primary_label().expect("a label");
    assert_eq!(label.text, "expected a name, `(` or a keyword");
    assert!(
        explanation.notes[0].contains("`LATERAL`"),
        "{:?}",
        explanation.notes
    );
}

#[test]
fn a_misspelled_keyword_gets_help() {
    let explanation = rejection("SELEC 1").explanation().clone();
    assert_eq!(explanation.help, ["did you mean `SELECT`?"]);
    let explanation = rejection("DELET FROM t").explanation().clone();
    assert_eq!(explanation.help, ["did you mean `DELETE`?"]);
    // A keyword is not misspelled.
    assert!(rejection("SELECT a, FROM t").explanation().help.is_empty());
}

#[test]
fn an_unterminated_string_is_labelled_to_the_end() {
    let source = "SELECT 'abc";
    let rejection = rejection(source);
    assert_eq!(
        rejection.message(),
        r#"unterminated quoted string at or near "'abc""#
    );
    let label = rejection.explanation().primary_label().expect("a label");
    assert_eq!(&source[label.span.clone()], "'abc");
    assert_eq!(label.text, "not closed before the end of input");
}

#[test]
fn the_label_of_a_later_statement_is_in_the_complete_source() {
    let source = "SELECT 1; SELECT a, FROM t";
    let rejection = rejection(source);
    assert_eq!(rejection.position(), Some(21));
    let label = rejection.explanation().primary_label().expect("a label");
    assert_eq!(label.span, 20..24);
}

#[test]
fn the_statement_parse_gives_the_same_explanation() {
    let source = "SELECT a, FROM t";
    let lexed = pgtk_sql::lex(source);
    let error = pgtk_sql::ast::Statement::parse(&mut lexed.input()).expect_err("rejected");
    let statement = Rejection::of(source, &error);
    assert_eq!(statement, rejection(source));
}

#[test]
fn the_explanation_never_changes_the_postgres_part() {
    for source in ["SELECT a, FROM t", "SELEC 1", "SELECT 'abc", "SELECT 1 +"] {
        let Err(SqlParseError::Rejected(document)) = parse_sql(source) else {
            panic!("pgtk-sql must reject {source:?}");
        };
        assert_eq!(*rejection(source).postgres(), document.postgres());
    }
}

#[test]
fn an_explanation_is_built_from_parts() {
    let explanation = Explanation::default()
        .with_label(Label::secondary(0..1, "context"))
        .with_label(Label::primary(2..3, "here"))
        .with_note("a note")
        .with_help("a change");
    assert_eq!(
        explanation.primary_label().map(|l| l.span.clone()),
        Some(2..3)
    );
    assert!(!explanation.is_empty());
    assert!(Explanation::default().is_empty());
}
