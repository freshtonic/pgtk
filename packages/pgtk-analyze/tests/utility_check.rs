//! The Utility Check against the Oracle: each statement runs on a PostgreSQL
//! 17 server and goes through `Analyzer::check_utility_sql`. When the check
//! reports a Diagnostic, the server must raise the same SQLSTATE and message,
//! with no cursor position. The check must report the statements this file
//! expects it to, and say nothing for the others.
//!
//! The server is the pinned PostgreSQL 17 release (`pgtk-test-server`); the
//! first run on a machine builds it.

#![cfg(feature = "since-pg17")]

use pgtk_analyze::{Analyzer, Settings, TargetVersion};

/// The objects the statements name.
const SETUP: &str = "
CREATE SCHEMA s;
CREATE DOMAIN posint AS int CHECK (VALUE > 0);
CREATE DOMAIN s.code AS text;
CREATE TYPE mood AS ENUM ('sad', 'happy');
CREATE TYPE pair AS (a int, b int);
CREATE TABLE employees (id int, name text);
CREATE TABLE parted (a int) PARTITION BY RANGE (a);
CREATE VIEW v AS SELECT 1 AS x;
CREATE INDEX employees_idx ON employees (id);
";

/// `(statement, whether the check reports its error)`.
const CASES: &[(&str, bool)] = &[
    // ALTER DOMAIN: a missing type, a missing schema, a type that is not a
    // domain (named by `format_type_be`).
    ("ALTER DOMAIN token DROP DEFAULT", true),
    ("ALTER DOMAIN token SET DEFAULT nosuch", true),
    ("ALTER DOMAIN token SET NOT NULL", true),
    ("ALTER DOMAIN token DROP NOT NULL", true),
    ("ALTER DOMAIN token ADD CHECK (VALUE > 0)", true),
    ("ALTER DOMAIN token ADD CHECK (nosuch > 0)", true),
    ("ALTER DOMAIN token DROP CONSTRAINT c", true),
    ("ALTER DOMAIN token VALIDATE CONSTRAINT c", true),
    ("ALTER DOMAIN token RENAME CONSTRAINT c TO d", true),
    ("ALTER DOMAIN token RENAME TO t2", true),
    ("ALTER DOMAIN token OWNER TO postgres", true),
    ("ALTER DOMAIN token SET SCHEMA s", true),
    ("ALTER DOMAIN \"Token\" DROP DEFAULT", true),
    ("ALTER DOMAIN s.token DROP DEFAULT", true),
    ("ALTER DOMAIN nosuch.token DROP DEFAULT", true),
    ("ALTER DOMAIN pg_temp.token DROP DEFAULT", true),
    ("ALTER DOMAIN code DROP DEFAULT", true),
    ("ALTER DOMAIN mood DROP DEFAULT", true),
    ("ALTER DOMAIN mood RENAME TO m2", true),
    ("ALTER DOMAIN mood OWNER TO postgres", true),
    ("ALTER DOMAIN mood SET SCHEMA s", true),
    ("ALTER DOMAIN pair SET NOT NULL", true),
    ("ALTER DOMAIN employees SET NOT NULL", true),
    ("ALTER DOMAIN int4 DROP DEFAULT", true),
    ("ALTER DOMAIN pg_catalog.int4 DROP DEFAULT", true),
    ("ALTER DOMAIN timestamptz SET NOT NULL", true),
    ("ALTER DOMAIN posint DROP DEFAULT", false),
    ("ALTER DOMAIN s.code SET NOT NULL", false),
    ("ALTER DOMAIN posint ADD CHECK (nosuch > 0)", false),
    ("ALTER DOMAIN a.b.c DROP DEFAULT", false),
    // DROP DOMAIN and DROP TYPE: each name in order; DROP DOMAIN names a
    // type that is not a domain by `TypeNameToString`.
    ("DROP DOMAIN token", true),
    ("DROP DOMAIN posint, token", true),
    ("DROP DOMAIN token, posint", true),
    ("DROP DOMAIN mood", true),
    ("DROP DOMAIN mood, token", true),
    ("DROP DOMAIN int4", true),
    ("DROP DOMAIN pg_catalog.int4", true),
    ("DROP DOMAIN bool", true),
    ("DROP DOMAIN text", true),
    ("DROP DOMAIN double precision", true),
    ("DROP DOMAIN posint[]", true),
    ("DROP DOMAIN token[]", true),
    ("DROP DOMAIN s.nope", true),
    ("DROP DOMAIN nosuch.nope", true),
    ("DROP DOMAIN posint", false),
    ("DROP DOMAIN IF EXISTS token", false),
    ("DROP DOMAIN posint(3)", false),
    ("DROP DOMAIN varchar(3)", false),
    ("DROP TYPE token", true),
    ("DROP TYPE \"Token\"", true),
    ("DROP TYPE s.token", true),
    ("DROP TYPE nosuch.token", true),
    ("DROP TYPE pg_temp.token", true),
    ("DROP TYPE token[]", true),
    ("DROP TYPE token[3]", true),
    ("DROP TYPE token ARRAY", true),
    ("DROP TYPE token(3)", true),
    ("DROP TYPE mood, token", true),
    ("DROP TYPE token, mood", true),
    ("DROP TYPE void[]", true),
    ("DROP TYPE mood", false),
    ("DROP TYPE mood, posint, pair", false),
    ("DROP TYPE IF EXISTS token", false),
    ("DROP TYPE int4(3)", false),
    // ALTER TABLE: the column of one command on a table the Catalog finds.
    ("ALTER TABLE employees DROP COLUMN nosuch", true),
    ("ALTER TABLE employees DROP nosuch CASCADE", true),
    ("ALTER TABLE ONLY employees DROP COLUMN nosuch", true),
    ("ALTER TABLE employees* DROP COLUMN nosuch", true),
    ("ALTER TABLE IF EXISTS employees DROP COLUMN nosuch", true),
    ("ALTER TABLE public.employees DROP COLUMN \"ID\"", true),
    ("ALTER TABLE parted DROP COLUMN nosuch", true),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch SET DEFAULT nosuchcol",
        true,
    ),
    ("ALTER TABLE employees ALTER nosuch DROP DEFAULT", true),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch SET NOT NULL",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch DROP NOT NULL",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch TYPE nosuchtype",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch SET DATA TYPE int",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch SET STORAGE PLAIN",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch SET COMPRESSION pglz",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch SET (n_distinct = 1)",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch RESET (n_distinct)",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch ADD GENERATED ALWAYS AS IDENTITY",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch SET GENERATED ALWAYS",
        true,
    ),
    ("ALTER TABLE employees ALTER COLUMN nosuch RESTART", true),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch DROP IDENTITY",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch DROP EXPRESSION",
        true,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch SET EXPRESSION AS (1)",
        true,
    ),
    ("ALTER TABLE parted ALTER COLUMN nosuch SET DEFAULT 1", true),
    ("ALTER TABLE employees RENAME COLUMN nosuch TO x", true),
    ("ALTER TABLE employees RENAME nosuch TO id", true),
    ("ALTER TABLE parted RENAME COLUMN nosuch TO x", true),
    ("ALTER TABLE employees DROP COLUMN name", false),
    ("ALTER TABLE employees ALTER COLUMN id SET NOT NULL", false),
    ("ALTER TABLE employees DROP COLUMN ctid", false),
    (
        "ALTER TABLE employees ALTER COLUMN ctid SET DEFAULT 1",
        false,
    ),
    ("ALTER TABLE employees RENAME COLUMN xmin TO x", false),
    ("ALTER TABLE employees DROP COLUMN IF EXISTS nosuch", false),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch TYPE int USING nosuch2",
        false,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch SET STATISTICS -5",
        false,
    ),
    (
        "ALTER TABLE employees ALTER COLUMN nosuch OPTIONS (a 'b')",
        false,
    ),
    (
        "ALTER TABLE employees DROP COLUMN nosuch, DROP COLUMN name",
        false,
    ),
    ("ALTER TABLE v DROP COLUMN nosuch", false),
    ("ALTER TABLE pg_class DROP COLUMN nosuch", false),
    ("ALTER TABLE pair DROP COLUMN nosuch", false),
    ("ALTER TABLE employees_idx DROP COLUMN nosuch", false),
    ("ALTER TABLE nosuch DROP COLUMN nosuch", false),
    // Statements the check does not read.
    ("DROP TABLE nosuch", false),
    ("SELECT 1", false),
];

/// What the server says about a statement: `(sqlstate, message, position)`
/// of its error, or `None` when it runs.
fn run(client: &mut postgres::Client, sql: &str) -> Option<(String, String, Option<u32>)> {
    let mut tx = client.transaction().expect("begin");
    let outcome = tx.batch_execute(sql);
    let _ = tx.rollback();
    let error = outcome.err()?;
    let db = error.as_db_error().expect("a server error");
    let position = match db.position() {
        Some(postgres::error::ErrorPosition::Original(p)) => Some(*p),
        _ => None,
    };
    Some((
        db.code().code().to_owned(),
        db.message().to_owned(),
        position,
    ))
}

#[test]
fn the_utility_check_agrees_with_the_oracle() {
    let server = pgtk_test_server::Server::start();
    server.psql(SETUP);
    let mut client =
        postgres::Client::connect(&server.connection_string("postgres"), postgres::NoTls)
            .expect("connect");
    let catalog = pgtk_catalog::load(&mut client).expect("load").catalog;
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"]).expect("settings");
    let analyzer = Analyzer::new(&catalog, settings);

    let mut failures = Vec::new();
    for (sql, expected) in CASES {
        let oracle = run(&mut client, sql);
        let found = analyzer.check_utility_sql(sql);
        match (&found, &oracle) {
            (Some(d), Some((code, message, position))) => {
                if d.sqlstate != *code || &d.message != message || position.is_some() {
                    failures.push(format!(
                        "{sql}\n  check:  {} {}\n  oracle: {code} {message} @{position:?}",
                        d.sqlstate, d.message
                    ));
                }
                if d.position.is_some() || d.span.is_none() {
                    failures.push(format!(
                        "{sql}\n  check: position {:?}, span {:?}",
                        d.position, d.span
                    ));
                }
            }
            (Some(d), None) => failures.push(format!(
                "{sql}\n  check:  {} {}\n  oracle: no error",
                d.sqlstate, d.message
            )),
            (None, _) => {}
        }
        if found.is_some() != *expected {
            failures.push(format!(
                "{sql}\n  check reports: {}, expected: {expected}, oracle: {oracle:?}",
                found.is_some()
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_span_is_the_name() {
    let catalog = pgtk_catalog::fixture::pg17();
    let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"]).expect("settings");
    let analyzer = Analyzer::new(&catalog, settings);
    let span = |sql: &str| {
        let d = analyzer.check_utility_sql(sql).expect("a Diagnostic");
        let span = d.span.expect("a span");
        sql[span].to_owned()
    };
    assert_eq!(span("ALTER DOMAIN token DROP DEFAULT"), "token");
    assert_eq!(
        span("ALTER DOMAIN public.token DROP DEFAULT;"),
        "public.token"
    );
    assert_eq!(span("ALTER DOMAIN int4 SET NOT NULL"), "int4");
    assert_eq!(span("DROP DOMAIN int4, token"), "int4");
    assert_eq!(span("DROP TYPE int4, token[]"), "token[]");
    assert_eq!(
        span("ALTER TABLE information_schema.sql_features DROP COLUMN \"Nosuch\""),
        "\"Nosuch\""
    );
}
