//! Names in a schema change, on the "Handle an error" page.
use pgtk_analyze::{Analyzer, Settings, TargetVersion};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])?;
    let analyzer = Analyzer::new(&catalog, settings);

    // ANCHOR: sample
    let sql = "ALTER DOMAIN token DROP DEFAULT";
    if let Some(error) = analyzer.check_utility_sql(sql) {
        println!("{}: {}", error.sqlstate, error.message);
    }
    // ANCHOR_END: sample
    Ok(())
}
