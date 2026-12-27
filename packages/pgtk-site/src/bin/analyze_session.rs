//! A prepared statement, on the "Settings and sessions" page.
use pgtk_analyze::{Analyzer, Session, Settings, TargetVersion};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])?;
    let analyzer = Analyzer::new(&catalog, settings);

    // ANCHOR: sample
    let mut session = Session::new();

    for sql in [
        "PREPARE by_name AS SELECT oid FROM pg_class WHERE relname = $1",
        "EXECUTE by_name('pg_type')",
    ] {
        let analysis = analyzer.analyze_sql(sql, &[], &session)?;
        for column in &analysis.result.columns {
            println!("{}: {}", column.name, catalog[column.ty].name);
        }
        if let Some(effect) = &analysis.session_effect {
            session.apply(effect);
        }
    }
    // ANCHOR_END: sample
    Ok(())
}
