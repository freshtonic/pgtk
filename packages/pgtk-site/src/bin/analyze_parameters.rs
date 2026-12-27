//! The types of parameters, on the pgtk-analyze page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: sample
    use pgtk_analyze::{Analyzer, Session, Settings, TargetVersion};

    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])?;
    let analyzer = Analyzer::new(&catalog, settings);
    let session = Session::new();

    let sql = "SELECT * FROM pg_sequence WHERE seqrelid = $1 AND seqmax > $2";
    let analysis = analyzer.analyze_sql(sql, &[], &session)?;

    for ty in &analysis.result.params {
        println!("{}", catalog[*ty].name);
    }
    println!("{} columns", analysis.result.columns.len());
    // ANCHOR_END: sample
    Ok(())
}
