<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/freshtonic/pgtk/main/site/logos/pgtk-analyze-dark.svg">
    <img src="https://raw.githubusercontent.com/freshtonic/pgtk/main/site/logos/pgtk-analyze.svg" alt="pgtk-analyze" height="64">
  </picture>
</h1>

**Know what your SQL means before the server sees it.**

[![crates.io](https://img.shields.io/crates/v/pgtk-analyze.svg)](https://crates.io/crates/pgtk-analyze)
[![docs.rs](https://img.shields.io/docsrs/pgtk-analyze)](https://docs.rs/pgtk-analyze)
[![MIT licence](https://img.shields.io/badge/licence-MIT-blue.svg)](https://github.com/freshtonic/pgtk/blob/main/LICENSE)

[Website and guides](https://freshtonic.github.io/pgtk/pgtk-analyze/)

pgtk-analyze is PostgreSQL parse analysis in Rust: the type checker of PostgreSQL, without
PostgreSQL. It takes one statement from [`pgtk-sql`](https://crates.io/crates/pgtk-sql) and one
catalog from [`pgtk-catalog`](https://crates.io/crates/pgtk-catalog). Then it resolves each name,
operator, function and type as PostgreSQL's `parse_analyze` does.

It tells you what a live server would tell you:

- the type of each expression,
- the columns that each `*` expands to,
- the Result Descriptor that a Describe would return: the name, type and source column of each
  result column, and the type of each parameter,
- the error that PostgreSQL would raise, with the same SQLSTATE, message and cursor position.

pgtk-analyze is part of [pgtk](https://github.com/freshtonic/pgtk), the PostgreSQL toolkit for
Rust.

## Why pgtk-analyze?

- **Server answers, no server.** No container in CI, no database to migrate, no connection pool.
  Analysis is a function call.
- **Bug-for-bug fidelity.** The goal is not "close to PostgreSQL". The goal is the same answer
  as PostgreSQL, for each statement, including the strange cases.
- **Tested on PostgreSQL's own tests.** The Oracle harness replays the regression suite of each
  release from PostgreSQL 14 to 19 against a live server and against this crate. About **98 of
  every 100** statements get the same answer on each version. The others are known divergences,
  each pinned with its cause. In most of them a literal is not valid input for its type, as in
  `'abc'::int`, which this crate checks only when you ask for it. The parser is
  `pgtk-sql`, which has
  [no known gap](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-sql#known-gaps).
- **Errors that users understand.** A typo in a column name gives the same `42703 column
  "relnmae" does not exist` as the server, at the same position.
- **Version aware.** Analyse for the server that the SQL will run on, from PostgreSQL 14.

## What it does

- Resolves column references, whole-row references, subqueries, WITH queries
  (recursive ones included), joins, VALUES, set operations, window
  definitions, grouping sets and locking clauses.
- Resolves operators and functions with PostgreSQL's overload rules:
  implicit coercions, polymorphism, named arguments, defaults, VARIADIC,
  aggregates with ORDER BY, DISTINCT, FILTER and WITHIN GROUP, window
  functions and set-returning functions.
- Analyses INSERT, UPDATE, DELETE and MERGE, with RETURNING and ON CONFLICT,
  and reproduces the part of the rewriter that runs before a Describe: a
  data-modifying Statement on a view, generated and identity columns, and
  rules with RETURNING.
- Reports the errors of row-level security policies, such as a policy that
  leads back to its own table, when `Settings::role` names the current role.
- Analyses the SQL/JSON functions, JSON_TABLE, XMLTABLE, the XML expressions,
  CALL, SHOW and the utility statements PostgreSQL transforms, such as
  EXPLAIN, DECLARE and CREATE TABLE AS.
- Assigns collations as `parse_collate.c` does and reports collation
  mismatches at the points where PostgreSQL reports them.
- Checks the text of literals such as `'abc'::int` when you ask for it: `BuiltinLiterals` has
  the rules of most built-in types, dates and times included, and `LiteralValidator` lets you add your own.
- Answers EXECUTE, FETCH and SHOW of a custom parameter from the Session the
  caller supplies, and reports what a Statement would add to that Session or
  remove from it.

What it leaves unanalysed is what PostgreSQL leaves unanalysed at Parse time:
the query inside CREATE VIEW, CREATE RULE, PREPARE and COPY.

## Use

```rust
use pgtk_analyze::{AnalyzeError, Analyzer, Session, Settings, TargetVersion};

let catalog = pgtk_catalog::fixture::pg17(); // or load one from a server
// The Target Version is the server the SQL will run on. It must not be
// newer than the Grammar Version this build parses with.
let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])
    .expect("the build parses PostgreSQL 17 or newer");
let analyzer = Analyzer::new(&catalog, settings);
let mut session = Session::new(); // empty: no prepared statement, no cursor

let sql = "SELECT relname, length(relname) FROM pg_class";
match analyzer.analyze_sql(sql, &[], &session) {
    Ok(analysis) => {
        for column in &analysis.result.columns {
            println!("{} {}", column.name, catalog[column.ty].name);
        }
        // What the Statement would change in the session, for the caller
        // to fold in before it analyses the next one.
        if let Some(effect) = &analysis.session_effect {
            session.apply(effect);
        }
    }
    Err(AnalyzeError::Rejected(r)) => println!("{} {}", r.sqlstate(), r.message()),
    Err(AnalyzeError::Diagnostic(d)) => println!("{} {}", d.sqlstate, d.message),
    Err(AnalyzeError::Unsupported(u)) => println!("unsupported: {}", u.what),
}
```

`analyze` takes a Statement already parsed by `pgtk-sql`; `analyze_sql` parses
the text first. The result is an `Analysis`: Annotation Tables keyed by the
Statement's own node handles (expression types, coercions, resolved columns,
operators and functions, star expansions, range tables and target lists),
the Result Descriptor and the Session Effect. An error is `Rejected` when
PostgreSQL's parser would reject the text (`pgtk-sql`'s Rejection: the
SQLSTATE, message and cursor position, and an Explanation), a `Diagnostic`
when PostgreSQL would reject the Statement, or an `Unsupported` when this
crate cannot analyse it yet; an Unsupported is never a wrong answer. No statement of the
regression suites gives one.

A Rejection and a Diagnostic each have a PostgreSQL part, which agrees with
PostgreSQL exactly, and an Explanation, which adds what PostgreSQL does not
say: labels on spans of the text, notes and help. The Explanation of an
undefined column suggests the nearest column in scope and names the tables in
scope; that of an undefined table suggests the nearest table in the Search
Path. An undefined function labels each argument with its type and gives the
signatures of the name nearest to them, or the function names near it. A type
mismatch (`42804` or `42846`) labels each side with its type.

```rust
use pgtk_analyze::{AnalyzeError, Analyzer, Session, Settings, TargetVersion};

let catalog = pgtk_catalog::fixture::pg17();
let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])
    .expect("the build parses PostgreSQL 17 or newer");
let analyzer = Analyzer::new(&catalog, settings);

let sql = "SELECT relnmae FROM pg_class";
let Err(AnalyzeError::Diagnostic(error)) = analyzer.analyze_sql(sql, &[], &Session::new()) else {
    panic!("PostgreSQL rejects it");
};
assert_eq!(error.message, r#"column "relnmae" does not exist"#);
assert_eq!(error.explanation.help, ["did you mean `relname`?"]);
assert_eq!(error.explanation.notes, ["the only table in scope is `pg_class`"]);
```

The `Session` is the state a Describe reads: the prepared statements, the
open cursors, the custom configuration placeholders a SET made, and whether
the transaction has failed. EXECUTE
answers with the prepared statement's Result Descriptor, analysing the
prepared query again as PostgreSQL's plan cache does; FETCH answers with the
cursor's descriptor, and SHOW of a placeholder with its name. A prepared
statement or a cursor the Session does not hold answers with an empty Result
Descriptor, as PostgreSQL's Describe does; PostgreSQL raises the error when
the Statement runs. A configuration parameter that does not exist is the
Diagnostic PostgreSQL raises for it. Analysis never changes the Session:
PREPARE, DECLARE, SET, DEALLOCATE, CLOSE, the savepoint statements and the end
of a transaction report a Session Effect, and the caller applies it.

When a Statement fails inside a transaction block, the caller records that with
`Session::fail_transaction`. Analysis then answers each Statement with the
`25P02` that PostgreSQL raises, until the Session Effect of a ROLLBACK, a
COMMIT or a ROLLBACK TO ends that state.

The crate depends on `pgtk-sql`, `pgtk-catalog` and `recursa`.
To make the build of `pgtk-sql` faster, you can set the build-override profile
in your workspace (see "Build time" in the
[`pgtk-sql` README](https://crates.io/crates/pgtk-sql)).

### Check the names in a utility statement

Analysis leaves a utility statement such as DDL unanalysed, as PostgreSQL's
`parse_analyze` does: PostgreSQL looks up the objects it names only when it
runs, and then its error has no position. The Utility Check does that lookup
before the statement runs, and gives the error PostgreSQL would raise with the
span of the name:

```rust
use pgtk_analyze::{Analyzer, Settings, TargetVersion};

let catalog = pgtk_catalog::fixture::pg17();
let settings = Settings::new(&catalog, TargetVersion::Pg17, ["public"])
    .expect("the build parses PostgreSQL 17 or newer");
let analyzer = Analyzer::new(&catalog, settings);

let sql = "ALTER DOMAIN token DROP DEFAULT";
if let Some(error) = analyzer.check_utility_sql(sql) {
    // 42704 type "token" does not exist, at `token`
    println!("{} {} at {:?}", error.sqlstate, error.message, error.span);
}
```

It checks ALTER DOMAIN, DROP DOMAIN and DROP TYPE, and the column that a
single DROP COLUMN, ALTER COLUMN or RENAME COLUMN of an ALTER TABLE names. It
answers `None` for the other statements, and whenever it cannot be sure that
its error is the first one PostgreSQL raises.

## Examples

The `examples/` folder has programs that you can copy and change. They use the built-in
PostgreSQL 17 catalog, or a catalog file that the `snapshot` example of `pgtk-catalog` saved
from your database (`--catalog catalog.json`).

| Example | What it does |
|---|---|
| `describe` | Prints the name, type and source column of each result column of a query, and the type of each parameter, like `\gdesc` in psql, with no server. |
| `check_queries` | A CI check. It analyses each statement of a set of `.sql` files, and prints each error as PostgreSQL prints it, with the SQLSTATE, the message and a caret under the location. It fails when a query fails. |
| `target_version` | Analyses the same queries for each PostgreSQL version from 14 to the version of the build, and shows the queries that only a newer server accepts. |
| `report` | Shows the errors of statements in a terminal with [miette](https://docs.rs/miette): the SQLSTATE, the message, and the labels, notes and help of the Explanation, in colour. It needs the `miette` feature. |

```sh
cargo run -p pgtk-analyze --example describe -- "SELECT relname FROM pg_class WHERE oid = \$1"
cargo run -p pgtk-analyze --example check_queries -- --catalog catalog.json queries/*.sql
cargo run -p pgtk-analyze --features miette --example report -- "SELECT relnmae FROM pg_class"
```

With the `miette` feature, a Rejection, a Diagnostic and an `AnalyzeError` implement
`miette::Diagnostic`. The SQLSTATE is the code and PostgreSQL's message is the message. The
labels, notes and help are the Explanation's, and PostgreSQL's HINT and DETAIL follow the help.
The spans are byte ranges in the statement text, so give the report the text with
`miette::Report::with_source_code`. The feature adds no text of its own.

## The Oracle harness

`tests/oracle.rs` replays the regression corpus of a PostgreSQL release against
a live server of that release and pins the per-file counts in `baselines/`. The
servers are the pinned releases of PostgreSQL 14 to 19, built from the vendored
source (`pgtk-test-server`). The harness starts one server for each file it
replays. The replay takes minutes, so it is an ignored test and CI runs it in
jobs of its own:

```sh
PG_ANALYZE_ORACLE_SERVER=pg17 cargo test --release --test oracle -- --include-ignored
```

`docs/oracle-harness.md` describes what is compared and the verdicts. The
smoke tests in `tests/smoke.rs` run against the bundled Catalog and need no
server.

## Documents

- `CONTEXT.md`: the language of the crate. Analysis, Statement, Catalog,
  Search Path, Settings, Session, Session Effect, Target Version, Annotation
  Table, Result Descriptor, Diagnostic, Unsupported, Rewrite, Oracle.
- `docs/adr/`: the decisions. Annotations keyed by arena node identity
  rather than a resolved tree; literal text is not validated by
  default; one entry point per PostgreSQL version; the Session is an input and Analysis reports
  Session Effects.
- `docs/upstream-work.md`: what the sibling crates provide and what is still
  open there.

## Licence

MIT.
