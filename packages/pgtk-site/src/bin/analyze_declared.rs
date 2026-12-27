//! Parameter types that the caller declares, on the "Describe a query" page.
use pgtk_analyze::{Analyzer, Session, Settings, TargetVersion};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])?;
    let analyzer = Analyzer::new(&catalog, settings);
    let session = Session::new();

    // ANCHOR: sample
    use pgtk_catalog::Builtin;

    let sql = "SELECT $1 + $2 AS total";
    if let Err(error) = analyzer.analyze_sql(sql, &[], &session) {
        println!("without types: {error}");
    }

    let numeric = catalog.builtin(Builtin::Numeric);
    let analysis = analyzer.analyze_sql(sql, &[Some(numeric), None], &session)?;
    for ty in &analysis.result.params {
        println!("{}", catalog[*ty].name);
    }
    // ANCHOR_END: sample
    Ok(())
}
