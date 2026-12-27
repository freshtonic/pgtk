//! An error with its explanation, on the pgtk-analyze page.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use pgtk_analyze::{AnalyzeError, Analyzer, Session, Settings, TargetVersion};

    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])?;
    let analyzer = Analyzer::new(&catalog, settings);
    let session = Session::new();
    // ANCHOR: sample
    let sql = "SELECT upper(relpages) FROM pg_class";
    let result = analyzer.analyze_sql(sql, &[], &session);

    if let Err(AnalyzeError::Diagnostic(error)) = result {
        println!("{}: {}", error.sqlstate, error.message);

        for label in &error.explanation.labels {
            println!("`{}` {}", &sql[label.span.clone()], label.text);
        }
        for note in &error.explanation.notes {
            println!("{note}");
        }
    }
    // ANCHOR_END: sample
    Ok(())
}
