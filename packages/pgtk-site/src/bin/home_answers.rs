//! The answers in the picture at the top of the home page and of the pgtk-analyze page.
use pgtk_analyze::{AnalyzeError, Analyzer, Session, Settings, TargetVersion};

const TYPES: &str = "\
SELECT c.relname,
       c.relpages * 8192 AS bytes,
       now() - s.last_seq_scan AS idle
FROM pg_class c
JOIN pg_stat_user_tables s ON s.relid = c.oid
WHERE c.relkind = $1";

fn main() {
    let catalog = pgtk_catalog::fixture::pg17();
    let answer = |sql: &str, version| {
        let settings = Settings::new(&catalog, version, ["public"]).expect("a supported version");
        match Analyzer::new(&catalog, settings).analyze_sql(sql, &[], &Session::new()) {
            Ok(analysis) => {
                for column in &analysis.result.columns {
                    let source =
                        column
                            .origin
                            .map_or("computed".to_owned(), |(table, position)| {
                                let table = &catalog[table];
                                let column =
                                    table.column_at(position).expect("a column of the table");
                                format!("{}.{}", table.name, column.name)
                            });
                    println!("{}: {}, {source}", column.name, catalog[column.ty].name);
                }
                for (index, ty) in analysis.result.params.iter().enumerate() {
                    println!("${}: {}, parameter", index + 1, catalog[*ty].name);
                }
            }
            Err(AnalyzeError::Diagnostic(error)) => {
                println!("{}: {}", error.sqlstate, error.message);
            }
            Err(error) => println!("{error}"),
        }
    };
    answer(TYPES, TargetVersion::Pg17);
    println!();
    answer("SELECT relnmae FROM pg_class", TargetVersion::Pg17);
    for version in [
        TargetVersion::Pg14,
        TargetVersion::Pg15,
        TargetVersion::Pg16,
        TargetVersion::Pg17,
        TargetVersion::Pg18,
        TargetVersion::Pg19,
    ] {
        println!("\n{version:?}");
        answer("SELECT * FROM (SELECT 1)", version);
    }
}
