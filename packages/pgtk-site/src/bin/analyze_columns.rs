//! The columns of a result, on the "Describe a query" page.
use pgtk_analyze::{Analyzer, Session, Settings, TargetVersion};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])?;
    let analyzer = Analyzer::new(&catalog, settings);

    // ANCHOR: sample
    let sql = "SELECT c.relname, c.reltuples / 2 AS half FROM pg_class c";
    let analysis = analyzer.analyze_sql(sql, &[], &Session::new())?;

    for column in &analysis.result.columns {
        let ty = &catalog[column.ty].name;
        match column.origin {
            Some((table, number)) => {
                let table = &catalog[table].name;
                println!("{}: {ty}, column {number} of {table}", column.name);
            }
            None => println!("{}: {ty}, computed", column.name),
        }
    }
    // ANCHOR_END: sample
    Ok(())
}
