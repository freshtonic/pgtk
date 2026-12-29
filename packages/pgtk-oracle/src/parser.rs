use std::ffi::CString;
use std::os::raw::{c_char, c_int, c_void};
use std::sync::Mutex;

extern "C" {
    fn pgo_raw_parse_check(sql: *const c_char, errmsg: *mut *mut c_char) -> c_int;
    fn pgo_raw_parse_report(
        sql: *const c_char,
        errmsg: *mut *mut c_char,
        sqlstate: *mut c_char,
        cursorpos: *mut c_int,
    ) -> c_int;
    fn pgo_raw_parse_equal(a: *const c_char, b: *const c_char) -> c_int;
    fn pgo_node_to_string(sql: *const c_char) -> *mut c_char;
    fn pgo_free(p: *mut c_void);
    fn pgo_keyword(n: c_int) -> *const c_char;
}

/// PostgreSQL's parser holds global state; serialise every call.
static LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, PartialEq, Eq)]
pub enum Equal {
    Equal,
    Differ,
    ErrorLeft,
    ErrorRight,
}

/// True iff the raw parser of the pinned PostgreSQL release accepts `sql`.
pub fn parse_ok(sql: &str) -> bool {
    let c = CString::new(sql).expect("NUL in SQL");
    let _guard = LOCK.lock().unwrap();
    unsafe { pgo_raw_parse_check(c.as_ptr(), std::ptr::null_mut()) == 0 }
}

/// The error message of the raw parser of the pinned PostgreSQL release, for
/// example `syntax error at or near "("`. `None` if the parser accepts `sql`.
pub fn parse_error(sql: &str) -> Option<String> {
    let c = CString::new(sql).expect("NUL in SQL");
    let _guard = LOCK.lock().unwrap();
    unsafe {
        let mut errmsg: *mut c_char = std::ptr::null_mut();
        if pgo_raw_parse_check(c.as_ptr(), &mut errmsg) == 0 {
            return None;
        }
        if errmsg.is_null() {
            return Some(String::new());
        }
        let s = std::ffi::CStr::from_ptr(errmsg)
            .to_string_lossy()
            .into_owned();
        pgo_free(errmsg as *mut c_void);
        Some(s)
    }
}

/// The keywords of the pinned PostgreSQL release (`kwlist.h`), in lower case.
pub fn keywords() -> Vec<String> {
    (0..)
        .map_while(|n| {
            // The strings and the table are constants of the C library.
            let word = unsafe { pgo_keyword(n) };
            (!word.is_null()).then(|| {
                unsafe { std::ffi::CStr::from_ptr(word) }
                    .to_string_lossy()
                    .into_owned()
            })
        })
        .collect()
}

/// The error of the raw parser of the pinned PostgreSQL release: what a
/// server reports when it refuses a query string at parse time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseReport {
    /// The five-character SQLSTATE, for example `42601`.
    pub sqlstate: String,
    /// The primary message, for example `syntax error at or near "("`.
    pub message: String,
    /// The cursor position: the 1-based character index into the query
    /// string, when the error reports one.
    pub position: Option<u32>,
}

/// The SQLSTATE, message and cursor position of the raw parser of the pinned
/// PostgreSQL release. `None` if the parser accepts `sql`.
pub fn parse_report(sql: &str) -> Option<ParseReport> {
    let c = CString::new(sql).expect("NUL in SQL");
    let _guard = LOCK.lock().unwrap();
    unsafe {
        let mut errmsg: *mut c_char = std::ptr::null_mut();
        let mut sqlstate = [0 as c_char; 6];
        let mut cursorpos: c_int = 0;
        if pgo_raw_parse_report(
            c.as_ptr(),
            &mut errmsg,
            sqlstate.as_mut_ptr(),
            &mut cursorpos,
        ) == 0
        {
            return None;
        }
        let message = if errmsg.is_null() {
            String::new()
        } else {
            let s = std::ffi::CStr::from_ptr(errmsg)
                .to_string_lossy()
                .into_owned();
            pgo_free(errmsg as *mut c_void);
            s
        };
        let sqlstate = std::ffi::CStr::from_ptr(sqlstate.as_ptr())
            .to_string_lossy()
            .into_owned();
        Some(ParseReport {
            sqlstate,
            message,
            position: u32::try_from(cursorpos).ok().filter(|&p| p > 0),
        })
    }
}

/// Compare two SQL strings by PostgreSQL's `equal()` over their raw parse
/// trees (location-insensitive).
pub fn parse_equal(a: &str, b: &str) -> Equal {
    let ca = CString::new(a).expect("NUL in SQL");
    let cb = CString::new(b).expect("NUL in SQL");
    let _guard = LOCK.lock().unwrap();
    match unsafe { pgo_raw_parse_equal(ca.as_ptr(), cb.as_ptr()) } {
        0 => Equal::Equal,
        1 => Equal::Differ,
        2 => Equal::ErrorLeft,
        3 => Equal::ErrorRight,
        n => panic!("unexpected pgo_raw_parse_equal code {n}"),
    }
}

/// `nodeToString` of the raw parse tree, for human-readable failure diffs.
/// `None` if `sql` does not parse.
pub fn node_to_string(sql: &str) -> Option<String> {
    let c = CString::new(sql).expect("NUL in SQL");
    let _guard = LOCK.lock().unwrap();
    unsafe {
        let p = pgo_node_to_string(c.as_ptr());
        if p.is_null() {
            return None;
        }
        let s = std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned();
        pgo_free(p as *mut c_void);
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_outcomes() {
        assert_eq!(parse_equal("SELECT 1", "SELECT  1"), Equal::Equal);
        assert_eq!(parse_equal("SELECT 1", "SELECT 2"), Equal::Differ);
        assert_eq!(parse_equal("SELECT $$", "SELECT 1"), Equal::ErrorLeft);
    }

    #[test]
    fn statement_length_is_not_compared() {
        // Before 17, RawStmt.stmt_len is a field that equal() compares.
        assert_eq!(parse_equal("BEGIN;", "BEGIN"), Equal::Equal);
        assert_eq!(parse_equal("SELECT 1;", "SELECT  1"), Equal::Equal);
    }

    #[test]
    fn parse_check_outcomes() {
        assert!(parse_ok("SELECT 1"));
        assert!(!parse_ok("SELECT FROM FROM"));
    }

    #[test]
    fn parse_report_outcomes() {
        assert_eq!(parse_report("SELECT 1"), None);
        assert_eq!(
            parse_report("SELECT a, FROM t"),
            Some(ParseReport {
                sqlstate: "42601".to_owned(),
                message: "syntax error at or near \"FROM\"".to_owned(),
                position: Some(11),
            })
        );
        assert_eq!(
            parse_report("SELECT (").map(|r| (r.message, r.position)),
            Some(("syntax error at end of input".to_owned(), Some(9)))
        );
        // A gram.y ereport carries its own SQLSTATE.
        assert_eq!(
            parse_report("SELECT 1::float(0)").map(|r| r.sqlstate),
            Some("22023".to_owned())
        );
    }

    #[test]
    fn parse_error_outcomes() {
        assert_eq!(parse_error("SELECT 1"), None);
        assert_eq!(
            parse_error("SELECT FROM FROM").as_deref(),
            Some("syntax error at or near \"FROM\"")
        );
    }

    // Added in 15: trailing junk after a numeric literal is a lexical error
    // (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 15,
    // "Lexical and literal syntax"; commit 2549f0661).
    #[cfg(feature = "since-pg15")]
    #[test]
    fn over_permissive_numeric_junk_is_rejected_by_pg() {
        // PostgreSQL rejects trailing junk after a numeric literal.
        assert!(!parse_ok("SELECT 123abc"));
    }

    // Before 15, `123abc` is `123 AS abc` (the same research entry).
    #[cfg(not(feature = "since-pg15"))]
    #[test]
    fn numeric_junk_is_a_column_label_before_15() {
        assert!(parse_ok("SELECT 123abc"));
    }
}
