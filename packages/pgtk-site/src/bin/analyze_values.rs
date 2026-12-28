//! The check of the values in a query, on the page about errors.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use pgtk_analyze::{Analyzer, Session, Settings, TargetVersion};

    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])?;
    // ANCHOR: sample
    use pgtk_analyze::BuiltinLiterals;

    let analyzer = Analyzer::new(&catalog, settings).with_literal_validator(&BuiltinLiterals);

    for sql in ["SELECT 'abc'::int", "SELECT '{\"a\": 1'::jsonb"] {
        if let Err(error) = analyzer.analyze_sql(sql, &[], &Session::new()) {
            println!("{error}");
        }
    }
    // ANCHOR_END: sample
    Ok(())
}
