//! All the parts of a rejection, on the "Handle a rejection" page.
fn main() {
    // ANCHOR: sample
    use pgtk_sql::document::{SqlParseError, parse_sql};

    let sql = "SELEC id FROM orders";
    let Err(SqlParseError::Rejected(rejection)) = parse_sql(sql) else {
        return println!("accepted");
    };

    let error = rejection.postgres();
    println!("code: {}", error.sqlstate());
    println!("message: {}", error.message());
    println!("position: {:?}", error.position());

    let explanation = rejection.explanation();
    for label in &explanation.labels {
        println!("label: `{}` {}", &sql[label.span.clone()], label.text);
    }
    for help in &explanation.help {
        println!("help: {help}");
    }
    // ANCHOR_END: sample
}
