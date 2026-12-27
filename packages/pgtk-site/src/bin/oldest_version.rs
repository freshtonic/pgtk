//! The oldest version that accepts a statement, on the pgtk-sql page.
fn main() {
    // ANCHOR: sample
    use pgtk_sql::{MinimumVersion, TargetVersion, document::parse_sql};

    let sql = "MERGE INTO stock s USING orders o ON s.sku = o.sku
               WHEN MATCHED THEN DO NOTHING
               RETURNING s.sku";
    let document = parse_sql(sql).expect("PostgreSQL 19 accepts it");

    for item in document.items() {
        // Our server runs PostgreSQL 16.
        if let Some(found) = item.minimum_version_above(TargetVersion::Pg16) {
            println!("needs {:?}", found.version());
            println!("because of: {}", &sql[found.span().unwrap().range()]);
        }
    }
    // ANCHOR_END: sample
}
