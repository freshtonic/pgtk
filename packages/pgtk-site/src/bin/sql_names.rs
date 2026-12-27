//! Names as they are written and as PostgreSQL reads them, on the "The syntax tree" page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: sample
    use pgtk_sql::ident::fold_identifier;

    println!("{}", fold_identifier("Orders")?.name);
    println!("{}", fold_identifier("\"Orders\"")?.name);
    // ANCHOR_END: sample
    Ok(())
}
