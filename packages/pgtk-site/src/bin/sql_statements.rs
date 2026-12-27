//! Every statement of a file with its kind, on the "Parse a statement" page.
fn main() {
    // ANCHOR: sample
    use pgtk_sql::{ast::Statement, document::parse_sql};

    let sql = "DELETE FROM app.orders;\nSELECT 1;";
    let document = parse_sql(sql).expect("PostgreSQL accepts it");

    for item in document.items() {
        let text = &sql[item.source_bounds().unwrap().range()];
        match &item.ast().statement {
            Some(Statement::Delete(delete)) => {
                println!("{text}  deletes from {:?}", delete.relation.name().parts());
            }
            Some(_) => println!("{text}  something else"),
            // Two semicolons in a row.
            None => println!("empty"),
        }
    }
    // ANCHOR_END: sample
}
