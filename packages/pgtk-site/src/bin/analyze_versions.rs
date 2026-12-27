//! One query on several server versions, on the pgtk-analyze page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use pgtk_analyze::{Analyzer, Session, Settings, TargetVersion};

    let catalog = pgtk_catalog::fixture::pg17();
    let session = Session::new();
    // ANCHOR: sample
    let sql = "SELECT * FROM (SELECT 1)";

    for version in [TargetVersion::Pg15, TargetVersion::Pg16] {
        let settings = Settings::new(&catalog, version, ["public"])?;
        let analyzer = Analyzer::new(&catalog, settings);

        match analyzer.analyze_sql(sql, &[], &session) {
            Ok(_) => println!("{version:?}: valid"),
            Err(error) => println!("{version:?}: {error}"),
        }
    }
    // ANCHOR_END: sample
    Ok(())
}
