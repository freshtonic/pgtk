//! The PostgreSQL part of a Rejection agrees with the raw parser of the
//! target version: the same SQLSTATE, message and cursor position (issue
//! #76).
//!
//! `differential.rs` checks the rejections of the frozen corpus, and
//! `plausible_roundtrip.rs` the declared rejections of the sampled
//! statements. This suite checks the forms that neither meets: each lexical
//! error of `scan.l`, the Unicode escapes, the end of input, and the
//! statement parse that `pgtk-analyze` uses.

#![cfg(feature = "spans")]

use pgtk_sql::document::{SqlParseError, parse_sql};

/// The PostgreSQL part of the strict document parse of `source`.
fn ours(source: &str) -> (String, String, Option<u32>) {
    let Err(SqlParseError::Rejected(rejection)) = parse_sql(source) else {
        panic!("pgtk-sql must reject {source:?}");
    };
    let postgres = rejection.postgres();
    (
        postgres.sqlstate().to_owned(),
        postgres.message().to_owned(),
        postgres.position(),
    )
}

fn theirs(source: &str) -> (String, String, Option<u32>) {
    let report = pgtk_oracle::parse_report(source)
        .unwrap_or_else(|| panic!("PostgreSQL must reject {source:?}"));
    (report.sqlstate, report.message, report.position)
}

fn assert_agrees(sources: &[&str]) {
    let failures = sources
        .iter()
        .filter_map(|source| {
            let (ours, theirs) = (ours(source), theirs(source));
            (ours != theirs)
                .then(|| format!("{source:?}\n  pgtk-sql:   {ours:?}\n  PostgreSQL: {theirs:?}"))
        })
        .collect::<Vec<_>>();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn syntax_errors() {
    assert_agrees(&[
        "SELECT a, FROM t",
        "SELECT (",
        "SELECT (   ",
        "SELECT ( -- a comment",
        "SELECT 1 +;",
        "SELECT 1; SELECT FROM WHERE;",
        "SELECT 1 SELECT 2",
        "SELECT ü FROM",
        "SELECT 'é' FROM FROM",
        "SELECT 'a' 'b'",
        "SELECT x NULLS FIRST",
        "SELECT a FROM t WITH ORDINALITY",
        "SELECT \\",
        "SELECT U&'x' UESCAPE 1",
        "SELECT U&'x' UESCAPE",
    ]);
}

#[test]
fn lexical_errors() {
    assert_agrees(&[
        "SELECT 'abc",
        "SELECT /* abc",
        "SELECT /* a /* b */",
        "SELECT \"\"",
        "SELECT \"abc",
        "SELECT $$abc",
        "SELECT $tag$abc$ta",
        "SELECT B'01",
        "SELECT x'0",
        "SELECT E'abc",
        "SELECT n'abc",
        "SELECT U&'abc",
        "SELECT U&\"\"",
        "SELECT u&\"abc",
        "SELECT 'a'\n'b",
        "SELECT 'a' -- c\n  'b",
    ]);
}

// Added in 15: trailing junk after a number or a parameter is a lexical
// error (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 15,
// "Lexical and literal syntax"; commit 2549f0661).
#[cfg(feature = "since-pg15")]
#[test]
fn trailing_junk() {
    assert_agrees(&[
        "SELECT 123abc",
        "SELECT 1.5abc",
        "SELECT 1e",
        "SELECT 1e+",
        "SELECT 1e5x",
        "SELECT $1abc",
    ]);
}

// Added in 16: non-decimal integers and `_` separators
// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 16,
// "Lexical and literal syntax"; commits 6fcda9aba, faff8f8e4).
#[cfg(feature = "since-pg16")]
#[test]
fn non_decimal_integers() {
    assert_agrees(&[
        "SELECT 0x",
        "SELECT 0o",
        "SELECT 0b_",
        "SELECT 0x1g",
        "SELECT $0_1",
    ]);
}

// Added in 18: "parameter number too large"
// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18, item
// 13; commit d35cd061998).
#[cfg(feature = "since-pg18")]
#[test]
fn parameter_number_too_large() {
    assert_agrees(&["SELECT $99999999999"]);
}

#[test]
fn unicode_escapes() {
    assert_agrees(&[
        "SELECT U&'\\d800'",
        "SELECT U&'wrong: \\061'",
        "SELECT U&'wrong: \\+2FFFFF'",
        "SELECT U&'wrong: \\db99xy'",
        "SELECT U&'it''s \\db99'",
        "SELECT U&'d!d800' UESCAPE '!'",
        "SELECT U&'wrong: +0061' UESCAPE '+'",
        "SELECT U&\"\\d800\"",
        "SELECT E'\\ud800'",
        "SELECT E'wrong: \\u061'",
        "SELECT E'wrong: \\udb99\\u0061'",
        "SELECT E'wrong: \\U002FFFFF'",
        "SELECT E'\\udc00'",
    ]);
}

#[test]
fn declared_rejections() {
    assert_agrees(&[
        "SELECT 1::float(0)",
        "SELECT 1::float(60)",
        "CREATE TRIGGER t BEFORE INSERT OR INSERT ON x FOR EACH ROW EXECUTE FUNCTION f()",
        "CREATE TRIGGER t BEFORE UPDATE OR DELETE OR UPDATE ON x FOR EACH ROW EXECUTE FUNCTION f()",
        "CREATE TRIGGER t BEFORE DELETE OR UPDATE OF a OR DELETE ON x FOR EACH ROW EXECUTE FUNCTION f()",
        "SELECT * FROM t FETCH FIRST 1 ROW WITH TIES",
    ]);
    // Before 16 the raw parser accepts a partitioning strategy of any name.
    #[cfg(feature = "since-pg16")]
    assert_agrees(&["CREATE TABLE p (a int) PARTITION BY MAGIC (a)"]);
}

/// The statement parse that `pgtk-analyze` uses gives the same PostgreSQL
/// part as the document parse.
#[test]
fn statement_parse() {
    for source in ["SELECT a, FROM t", "SELECT (", "SELECT 1::float(0)"] {
        let lexed = pgtk_sql::lex(source);
        let error =
            pgtk_sql::ast::Statement::parse(&mut lexed.input()).expect_err("PostgreSQL rejects it");
        let postgres = pgtk_sql::rejection::postgres_error(source, &error);
        assert_eq!(
            (
                postgres.sqlstate().to_owned(),
                postgres.message().to_owned(),
                postgres.position()
            ),
            theirs(source),
            "{source:?}"
        );
    }
}

/// The arms of gram.y that parse and whose action always refuses them (issue
/// #221). An older version refuses some of them as plain syntax errors.
#[test]
fn forms_that_an_action_refuses() {
    assert_agrees(&[
        "COPY x TO stdout WHERE a = 1",
        "COPY x (a) TO stdout WITH (FORMAT csv) WHERE a = 1",
        "DROP OPERATOR === (int4)",
        "DROP OPERATOR s.= (timestamp with time zone[], int4), = (nonesuch)",
        "CREATE SCHEMA IF NOT EXISTS s CREATE TABLE t (a int)",
        "CREATE SCHEMA IF NOT EXISTS s AUTHORIZATION joe GRANT SELECT ON t TO joe CREATE TABLE t (a int)",
        "CREATE TABLE t (a int, FOREIGN KEY (a) REFERENCES p ON UPDATE SET NULL (a))",
        "CREATE TABLE t (a int, FOREIGN KEY (a) REFERENCES p ON DELETE CASCADE ON UPDATE SET DEFAULT (a, b))",
        "ALTER TABLE t ALTER CONSTRAINT c DEFERRABLE NOT VALID",
        "CREATE TABLE t (a int, b int GENERATED BY DEFAULT AS (a * 2) STORED)",
        "CREATE TABLE t (a int, b int GENERATED BY DEFAULT AS (a * 2))",
        "ALTER DOMAIN d ADD CHECK (value > 0) NOT VALID DEFERRABLE",
        "ALTER DOMAIN d ADD CHECK (value > 0) INITIALLY DEFERRED",
        "ALTER DOMAIN d ADD CHECK (value > 0) ENFORCED",
        "ALTER DOMAIN d ADD CONSTRAINT c CHECK (value > 0) NOT VALID NOT ENFORCED",
        "ALTER DOMAIN d ADD NOT NULL NOT VALID",
        "ALTER DOMAIN d ADD NOT NULL DEFERRABLE",
        "ALTER DOMAIN d ADD NOT NULL NOT ENFORCED",
        "CREATE CONSTRAINT TRIGGER g AFTER INSERT ON t NOT VALID FOR EACH ROW EXECUTE FUNCTION f()",
        "CREATE CONSTRAINT TRIGGER g AFTER INSERT ON t DEFERRABLE NO INHERIT FOR EACH ROW EXECUTE FUNCTION f()",
        "CREATE CONSTRAINT TRIGGER g AFTER INSERT ON t NOT ENFORCED FOR EACH ROW EXECUTE FUNCTION f()",
        "CREATE PUBLICATION p FOR a, b (c) WHERE (d), TABLE e, TABLES IN SCHEMA s",
        "CREATE PUBLICATION p FOR CURRENT_SCHEMA",
        "CREATE PUBLICATION p FOR ONLY a",
        "CREATE PUBLICATION p FOR a *",
        "ALTER PUBLICATION p ADD a.b (c)",
        "ALTER PUBLICATION p DROP a, CURRENT_SCHEMA",
        "ALTER PUBLICATION p SET a",
        "CREATE PUBLICATION p FOR TABLE a, CURRENT_SCHEMA",
        "CREATE PUBLICATION p FOR TABLE a, b (c), CURRENT_SCHEMA, d",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA a, b.c",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA a, b, b.c.d *, e",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA a, ONLY b",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA a, b *",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA a, b WHERE (c = 1)",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA a, b (c) WHERE (c = 1)",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA a, b (c)",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA CURRENT_SCHEMA, ONLY b (c, d)",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA a, TABLE b (c), CURRENT_SCHEMA",
        "CREATE PUBLICATION p FOR ALL TABLES, ALL TABLES",
        "CREATE PUBLICATION p FOR ALL TABLES EXCEPT (TABLE a, b), ALL SEQUENCES, ALL SEQUENCES",
        "CREATE PUBLICATION p FOR ALL SEQUENCES, ALL TABLES, ALL TABLES EXCEPT (TABLE a)",
        "CREATE PUBLICATION p FOR ALL SEQUENCES, ALL SEQUENCES, ALL TABLES",
        "ALTER PUBLICATION p SET ALL TABLES, ALL TABLES",
        "CREATE TABLE t (a int, CHECK (a > 0) DEFERRABLE)",
        "CREATE TABLE t (a int, CONSTRAINT c CHECK (a > 0) NO INHERIT INITIALLY DEFERRED)",
        "CREATE TABLE t (a int, NOT NULL a DEFERRABLE)",
        "CREATE TABLE t (a int, NOT NULL a NO INHERIT ENFORCED)",
        "CREATE TABLE t (a int, FOREIGN KEY (a) REFERENCES p NOT VALID NO INHERIT)",
    ]);
    // 19 accepts it.
    #[cfg(not(feature = "since-pg19"))]
    assert_agrees(&[
        "CREATE CONSTRAINT TRIGGER g AFTER INSERT ON t FROM u ENFORCED FOR EACH ROW EXECUTE FUNCTION f()",
    ]);
    // 18 accepts it.
    #[cfg(not(feature = "since-pg18"))]
    assert_agrees(&["ALTER TABLE t ALTER CONSTRAINT c NO INHERIT"]);
    // 17 accepts it.
    #[cfg(any(not(feature = "since-pg17"), feature = "since-pg18"))]
    assert_agrees(&["ALTER DOMAIN d ADD NOT NULL NO INHERIT"]);
}

/// The path of `JSON_TABLE` is an `a_expr`, and the action refuses each one
/// that is not a string constant (issue #247). The action runs at the end of
/// the `JSON_TABLE`, so a syntax error inside it comes first. PostgreSQL 16 has
/// no `JSON_TABLE`.
#[cfg(feature = "since-pg17")]
#[test]
fn json_table_path_that_is_no_string_constant() {
    let table = |path: &str| format!("SELECT * FROM JSON_TABLE(j, {path} COLUMNS (a int)) AS t");
    for path in [
        "'$' || '.' || 'a'",
        "('$' || 'a')",
        "(('$' || 'a'))",
        "('$') || 'a'",
        "('$').a",
        "('$')[1]",
        "'$'::text",
        "'$'::jsonpath",
        "jsonpath '$'",
        "N'$'",
        "'$' COLLATE \"C\"",
        "B'1'",
        "X'1F'",
        "1",
        "-1",
        "NULL",
        "TRUE",
        "p",
        "f('$')",
        "(SELECT '$')",
        "('$', '$')",
        "1 + 1 AS root PASSING 1 AS x",
    ] {
        assert_agrees(&[&table(path)]);
    }
    assert_agrees(&[
        "SELECT * FROM t, LATERAL JSON_TABLE(j FORMAT JSON, a || 'é' COLUMNS (a int) ERROR ON ERROR)",
        "SELECT 'é', * FROM JSON_TABLE(j, p COLUMNS (a int)) WHERE",
        "SELECT * FROM JSON_TABLE(j, p COLUMNS (a int)",
        "SELECT * FROM JSON_TABLE(j, p COLUMNS ())",
        "SELECT * FROM JSON_TABLE(j, p)",
        "SELECT * FROM JSON_TABLE(j, COLUMNS (a int))",
    ]);
    for path in [
        "'$'",
        "('$')",
        "(('$'))",
        "$$strict $.a$$",
        "E'$'",
        "U&'\\0024'",
        "U&'!0024' UESCAPE '!'",
        "'$'\n'.a'",
        "'$' AS root",
    ] {
        let source = table(path);
        let lexed = pgtk_sql::lex(&source);
        pgtk_sql::ast::Statement::parse(&mut lexed.input())
            .unwrap_or_else(|error| panic!("{source:?}: {error}"));
    }
}

/// A row of `OVERLAPS` with any number of values but two. The left row goes first.
#[test]
fn rows_of_overlaps() {
    assert_agrees(&[
        "SELECT ROW() OVERLAPS (1, 2)",
        "SELECT ROW(1) OVERLAPS (1, 2)",
        "SELECT (1, 2, 3) OVERLAPS (1, 2)",
        "SELECT ROW(1, 2, 3) OVERLAPS (1, 2, 3)",
        "SELECT (1, 2) OVERLAPS ROW()",
        "SELECT (1, 2) OVERLAPS ROW(1)",
        "SELECT ROW(1, 2) OVERLAPS (1, 2, 3, 4)",
        "SELECT (1) OVERLAPS (1, 2)",
        "SELECT (1, 2, 3) OVERLAPS (1, 2",
    ]);
}

/// The first argument of a `RETURNS TABLE` function with an output mode.
#[test]
fn output_arguments_of_a_table_function() {
    assert_agrees(&[
        "CREATE FUNCTION f(OUT a int) RETURNS TABLE(b int) LANGUAGE sql",
        "CREATE FUNCTION f(a INOUT int) RETURNS TABLE(b int) LANGUAGE sql",
        "CREATE FUNCTION f(IN OUT a int) RETURNS TABLE(b int) LANGUAGE sql",
        "CREATE FUNCTION f(a IN OUT int) RETURNS TABLE(b int) LANGUAGE sql",
        "CREATE FUNCTION f(int DEFAULT out, a IN OUT int) RETURNS TABLE(b int) LANGUAGE sql",
        "CREATE FUNCTION f(int, text, OUT a int, int) RETURNS TABLE(b int) LANGUAGE sql",
        "CREATE OR REPLACE FUNCTION f(OUT a int, OUT b int) RETURNS TABLE(c int) RETURN 1",
        // The check runs at the end of the statement, so a syntax error after the table wins.
        "CREATE FUNCTION f(OUT a int) RETURNS TABLE(b int) LANGUAGE sql nonsense",
    ]);
}

/// The first aggregated argument of an ordered-set aggregate that does not
/// repeat the `VARIADIC` argument.
#[test]
fn aggregated_arguments_after_a_variadic_argument() {
    assert_agrees(&[
        "DROP AGGREGATE a(VARIADIC int ORDER BY text)",
        "DROP AGGREGATE a(VARIADIC int ORDER BY SETOF text)",
        "DROP AGGREGATE a(VARIADIC int ORDER BY b SETOF text)",
        "DROP AGGREGATE a(VARIADIC int ORDER BY IN b SETOF text)",
        "DROP AGGREGATE a(VARIADIC int ORDER BY b VARIADIC SETOF text)",
        "DROP AGGREGATE a(VARIADIC int ORDER BY b IN SETOF c.d%TYPE)",
        "DROP AGGREGATE a(VARIADIC int ORDER BY SETOF c.d%TYPE)",
        "DROP AGGREGATE a(text, VARIADIC int ORDER BY VARIADIC text)",
        "DROP AGGREGATE a(text, b int, VARIADIC int ORDER BY VARIADIC int, text)",
        "DROP AGGREGATE a(VARIADIC int ORDER BY int, VARIADIC int)",
    ]);
}

/// gram.y `insertSelectOptions` reports a second `ORDER BY` at its first
/// expression, and the parentheses around the expression do not count.
#[test]
fn second_order_by() {
    assert_agrees(&[
        "(TABLE a ORDER BY 1) ORDER BY b",
        "(TABLE a ORDER BY 1) ORDER BY CURRENT_USER NULLS FIRST",
        "(TABLE a ORDER BY 1) ORDER BY 1 + 2 DESC, 3",
        "(TABLE a ORDER BY 1) ORDER BY ((b))",
        "(TABLE a ORDER BY 1) ORDER BY (b) + 1",
        "(TABLE a ORDER BY 1) ORDER BY (f(1, 2))",
        "(TABLE a ORDER BY 1) ORDER BY (1, 2)",
        "(TABLE a ORDER BY 1) ORDER BY ((1, 2))",
        "(TABLE a ORDER BY 1) ORDER BY (SELECT 1)",
        "(TABLE a ORDER BY 1) ORDER BY ((SELECT 1))",
        "(TABLE a ORDER BY 1) ORDER BY ((SELECT 1) + 1)",
        "(TABLE a ORDER BY 1) ORDER BY ((SELECT 1) UNION SELECT 2)",
        "(TABLE a LIMIT 1) LIMIT ((SELECT 1))",
        "(TABLE a OFFSET 1) OFFSET (1) ROWS",
    ]);
}
