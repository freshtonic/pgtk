//! Show the errors of statements in a terminal, with miette: the SQLSTATE, PostgreSQL's message,
//! and the labels, notes and help of the Explanation, in colour.
//!
//! With no argument, the example shows a Rejection (a syntax error that pgtk-sql reports) and a
//! Diagnostic (an undefined column that the analysis reports), against the built-in PostgreSQL 17
//! catalog. Give statements to see their errors instead.
//!
//! ```sh
//! cargo run -p pgtk-analyze --features miette --example report
//! cargo run -p pgtk-analyze --features miette --example report -- "SELECT relnmae FROM pg_class"
//! ```
//!
//! The output, without the colours:
//!
//! ```text
//! 42601
//!
//!   × syntax error at or near "FROM"
//!    ╭────
//!  1 │ SELECT relname, FROM pg_class
//!    ·                 ──┬─
//!    ·                   ╰── expected an expression or `*`
//!    ╰────
//!
//! 42703
//!
//!   × column "relnmae" does not exist
//!    ╭────
//!  1 │ SELECT relnmae FROM pg_class
//!    ·        ───┬───
//!    ·           ╰── no table in scope has a column of this name
//!    ╰────
//!   help: did you mean `relname`?
//!
//! Advice:
//!   ☞ the only table in scope is `pg_class`
//! ```

use std::process::ExitCode;

use pgtk_analyze::{Analyzer, GRAMMAR_VERSION, Session, Settings};

fn main() -> ExitCode {
    let mut statements: Vec<String> = std::env::args().skip(1).collect();
    if statements.is_empty() {
        statements = vec![
            // A Rejection: PostgreSQL's parser refuses the text.
            "SELECT relname, FROM pg_class".to_owned(),
            // A Diagnostic: the parse analysis refuses the statement.
            "SELECT relnmae FROM pg_class".to_owned(),
        ];
    }

    let catalog = pgtk_catalog::fixture::pg17();
    let search_path = catalog.metadata().search_path.clone();
    let settings = Settings::new(
        &catalog,
        GRAMMAR_VERSION,
        search_path.iter().map(|name| name.as_str()),
    )
    .expect("the Grammar Version is never newer than itself");
    let analyzer = Analyzer::new(&catalog, settings);

    let mut status = ExitCode::SUCCESS;
    for sql in statements {
        match analyzer.analyze_sql(&sql, &[], &Session::new()) {
            Ok(_) => println!("{sql}\n  PostgreSQL accepts the statement\n"),
            Err(error) => {
                // The spans of the Explanation are byte ranges in the statement text, so the
                // report needs the text to draw them.
                let report = miette::Report::new(error).with_source_code(sql);
                eprintln!("{report:?}");
                status = ExitCode::FAILURE;
            }
        }
    }
    status
}
