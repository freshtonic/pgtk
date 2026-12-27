//! Parsing past an error, on the "Parse a statement" page.
fn main() {
    // ANCHOR: sample
    use pgtk_sql::document::{RecoveredItem, parse_sql_recovering};

    let sql = "SELECT 1; SELECT FROM WHERE; SELECT 2;";
    let document = parse_sql_recovering(sql).expect("the text can be divided");

    for item in document.items() {
        let text = &sql[item.span().range()];
        match item {
            RecoveredItem::Statement { .. } => println!("ok: {text}"),
            RecoveredItem::Rejected(item) => {
                let error = item.rejection().postgres();
                println!("rejected: {text}");
                println!("  {}", error.message());
            }
        }
    }
    // ANCHOR_END: sample
}
