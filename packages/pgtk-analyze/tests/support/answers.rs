//! The error that a server and the Analyzer give for one statement, in the same
//! form, for a test that compares the two.

use pgtk_analyze::{AnalyzeError, Analyzer, Session};
use postgres::Client;

/// An answer in one line, to compare.
fn line(
    sqlstate: &str,
    message: &str,
    position: Option<u32>,
    detail: Option<&str>,
    hint: Option<&str>,
) -> String {
    format!("{sqlstate} {message} / {position:?} / {detail:?} / {hint:?}")
}

/// The answer of the server to a Parse.
pub fn server_answer(client: &mut Client, sql: &str) -> String {
    let Err(error) = client.prepare(sql) else {
        return "ok".to_owned();
    };
    let error = error
        .as_db_error()
        .unwrap_or_else(|| panic!("{sql}: {error}"));
    let position = match error.position() {
        Some(postgres::error::ErrorPosition::Original(at)) => Some(*at),
        _ => None,
    };
    line(
        error.code().code(),
        error.message(),
        position,
        error.detail(),
        error.hint(),
    )
}

/// The answer of the Analyzer.
pub fn pgtk_answer(analyzer: &Analyzer<'_>, sql: &str) -> String {
    match analyzer.analyze_sql(sql, &[], &Session::new()) {
        Ok(_) => "ok".to_owned(),
        Err(AnalyzeError::Diagnostic(d)) => line(
            &d.sqlstate,
            &d.message,
            d.position,
            d.detail.as_deref(),
            d.hint.as_deref(),
        ),
        Err(other) => panic!("{sql}: {other}"),
    }
}
