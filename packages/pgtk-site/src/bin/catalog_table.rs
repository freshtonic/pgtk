//! The columns of a table, on the pgtk-catalog page.
fn main() {
    // ANCHOR: sample
    use pgtk_catalog::SearchPath;

    let catalog = pgtk_catalog::fixture::pg17();
    let path = SearchPath::new(&catalog, ["public"]);

    let table = catalog.relation_visible(&path, "pg_sequence").unwrap();
    for column in &catalog[table].columns {
        println!("{}: {}", column.name, catalog[column.ty].name);
    }
    // ANCHOR_END: sample
}
