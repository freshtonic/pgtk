//! The sample on the home page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: sample
    use pgtk_analyze::{Analyzer, Session, Settings, TargetVersion};

    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])?;
    let analyzer = Analyzer::new(&catalog, settings);

    let sql = "SELECT relname, relpages * 8192 AS bytes FROM pg_class";
    let analysis = analyzer.analyze_sql(sql, &[], &Session::new())?;

    for column in &analysis.result.columns {
        println!("{}: {}", column.name, catalog[column.ty].name);
    }
    // ANCHOR_END: sample
    Ok(())
}
