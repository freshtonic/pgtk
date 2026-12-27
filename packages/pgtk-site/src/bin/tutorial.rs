//! The program of the Getting started page.
// ANCHOR: program
use pgtk_analyze::{AnalyzeError, Analyzer, Session, Settings, TargetVersion};

const QUERIES: [&str; 3] = [
    "SELECT relname, relpages * 8192 AS bytes FROM pg_class",
    "SELECT relnmae FROM pg_class",
    "SELECT relname, FROM pg_class",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // ANCHOR: analyzer
    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])?;
    let analyzer = Analyzer::new(&catalog, settings);
    let session = Session::new();
    // ANCHOR_END: analyzer

    for sql in QUERIES {
        println!("{sql}");
        // ANCHOR: match
        match analyzer.analyze_sql(sql, &[], &session) {
            Ok(analysis) => {
                for column in &analysis.result.columns {
                    println!("  {}: {}", column.name, catalog[column.ty].name);
                }
            }
            Err(AnalyzeError::Diagnostic(error)) => {
                println!("  {}: {}", error.sqlstate, error.message);
                for help in &error.explanation.help {
                    println!("  {help}");
                }
            }
            Err(AnalyzeError::Rejected(error)) => {
                println!("  {}: {}", error.sqlstate(), error.message());
            }
            Err(AnalyzeError::Unsupported(gap)) => {
                println!("  pgtk can't check this yet: {}", gap.what);
            }
        }
        // ANCHOR_END: match
    }
    Ok(())
}
// ANCHOR_END: program
