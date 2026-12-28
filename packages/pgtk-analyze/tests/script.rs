//! What the Oracle harness makes psql send, when it depends on the server's
//! answers (`support::script`). This needs no server.

mod support;

use pgtk_psql::Variables;
use support::corpus::ItemKind;
use support::oracle::Executed;
use support::script::Script;

/// The submissions of `source`, when `answers` holds the server's answers in
/// order.
fn sent(source: &str, answers: &[Executed]) -> Vec<(ItemKind, String)> {
    let mut script = Script::new("test", source.to_owned(), Variables::new());
    let mut answers = answers.iter();
    let mut sent = Vec::new();
    while let Some(item) = script.submission() {
        sent.push((item.kind, item.text));
        script.executed(answers.next().unwrap_or(&Executed::Accepted(Vec::new())));
    }
    sent
}

fn row(columns: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
    columns
        .iter()
        .map(|(name, value)| ((*name).to_owned(), value.map(str::to_owned)))
        .collect()
}

fn statement(text: &str) -> (ItemKind, String) {
    (ItemKind::Statement, text.to_owned())
}

#[test]
fn gset_puts_the_row_into_variables() {
    let source = "SELECT 1 AS x, 2 AS y \\gset p_\nSELECT :p_x, :'p_y';\n";
    let answer = Executed::Accepted(vec![row(&[
        ("x", Some("1")),
        ("y", Some("it's \\ a\nline")),
    ])]);
    assert_eq!(
        sent(source, &[answer]),
        [
            statement("SELECT 1 AS x, 2 AS y ;"),
            statement("SELECT 1,  E'it''s \\\\ a\nline';"),
        ]
    );
}

#[test]
fn gset_leaves_the_rest_of_its_line() {
    let source = "SELECT 1 AS x \\gset \\\\ SELECT :x;\nSELECT :x + 1;";
    let answer = Executed::Accepted(vec![row(&[("x", Some("7"))])]);
    assert_eq!(
        sent(source, &[answer]),
        [
            statement("SELECT 1 AS x ;"),
            statement("SELECT 7;"),
            statement("SELECT 7 + 1;"),
        ]
    );
}

#[test]
fn a_null_unsets_the_variable_and_two_rows_change_none() {
    let source = "\\set x 5\nSELECT 1 AS x \\gset\nSELECT :x;";
    let one = row(&[("x", Some("1"))]);
    let two = Executed::Accepted(vec![one.clone(), one]);
    assert_eq!(sent(source, &[two])[1], statement("SELECT 5;"));
    let null = Executed::Accepted(vec![row(&[("x", None)])]);
    // psql sends the interpolation of an unset variable as it is.
    assert_eq!(sent(source, &[null])[1], statement("SELECT :x;"));
}

#[test]
fn gset_decides_a_branch() {
    let source =
        "SELECT true AS big \\gset\n\\if :big\nSELECT 1;\n\\else\nSELECT 2;\n\\endif\nSELECT 3;";
    for (value, chosen) in [("t", "SELECT 1;"), ("f", "SELECT 2;")] {
        let answer = Executed::Accepted(vec![row(&[("big", Some(value))])]);
        assert_eq!(
            sent(source, &[answer])[1..],
            [statement(chosen), statement("SELECT 3;")]
        );
    }
}

#[test]
fn an_error_sets_the_last_error_message() {
    let source = "SELECT nope; -- fails\nSELECT :'LAST_ERROR_MESSAGE';";
    let answer = Executed::Rejected("column \"nope\" does not exist".to_owned());
    assert_eq!(
        sent(source, &[answer])[1],
        statement("SELECT 'column \"nope\" does not exist';")
    );
}

/// `\lo_import` is a command of psql itself, so what it sets is not known.
#[test]
fn the_oid_of_an_imported_large_object_is_not_known() {
    let source = "\\lo_import file\nSELECT lo_get(:LASTOID);";
    assert_eq!(
        sent(source, &[]),
        [(ItemKind::Unset, "SELECT lo_get(:LASTOID);".to_owned())]
    );
}
