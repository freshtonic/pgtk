//! A rejected statement, on the pgtk-sql page.
fn main() {
    // ANCHOR: sample
    use pgtk_sql::document::{SqlParseError, parse_sql};

    let result = parse_sql("SELECT a, FROM t");
    if let Err(SqlParseError::Rejected(rejection)) = result {
        let error = rejection.postgres();
        println!("{}: {}", error.sqlstate(), error.message());

        let explanation = rejection.explanation();
        if let Some(label) = explanation.primary_label() {
            println!("{}", label.text);
        }
    }
    // ANCHOR_END: sample
}
