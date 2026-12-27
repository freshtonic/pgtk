# Getting started

The program in this tutorial checks three queries. The first is valid, the second has a misspelled
column, and the third has an extra comma. It prints what PostgreSQL would say about each one:

```text
{{#include ../../output/tutorial.txt}}
```

You need Rust 1.88 or newer. You don't need PostgreSQL.

## 1. Add the crates

```console
cargo new check-sql
cd check-sql
cargo add pgtk-analyze
cargo add pgtk-catalog --features fixture
```

### Make the first build faster

A build script generates PostgreSQL's grammar the first time you build, and Cargo doesn't optimise
build scripts by default. Add this to the `Cargo.toml` at the root of your workspace, and the script
takes about 7 seconds in place of a minute:

```toml
[profile.dev.build-override]
opt-level = 3

[profile.release.build-override]
opt-level = 3
```

## 2. Create an analyzer

An analyzer needs a catalog and some settings:

```rust,ignore
{{#include ../../../packages/pgtk-site/src/bin/tutorial.rs:analyzer}}
```

The catalog lists the tables, types and functions of a database. `fixture::pg17()` is the catalog of
a new PostgreSQL 17 database, so its only tables are PostgreSQL's own, such as `pg_class`.

`TargetVersion` is the version of the server that the SQL will run on. `["public"]` is the search
path, where PostgreSQL looks for a table that has no schema in its name.

A session holds prepared statements and open cursors. This one is empty.

## 3. Check a query

`analyze_sql` returns the columns of the result, or one of three kinds of error:

```rust,ignore
{{#include ../../../packages/pgtk-site/src/bin/tutorial.rs:match}}
```

The empty list is for the types of parameters such as `$1`. When you leave it empty, the analyzer
works them out from the query.

PostgreSQL's parser rejects the query with the extra comma, so you get `Rejected`. The misspelled
column is found later, when names are looked up, so you get a `Diagnostic`. `Unsupported` means that
pgtk can't check the query. It says nothing about whether the query is valid.

## 4. Run it

This is the complete `src/main.rs`:

```rust,ignore
{{#include ../../../packages/pgtk-site/src/bin/tutorial.rs:program}}
```

`cargo run` prints the output at the top of this page.

## Use your own database

Load the catalog from a server in place of the built-in one. This needs the `postgres` feature of
pgtk-catalog and the `postgres` crate:

```rust,ignore
let url = "postgresql://postgres@localhost/postgres";
let mut client = postgres::Client::connect(url, postgres::NoTls)?;
let catalog = pgtk_catalog::load(&mut client)?.catalog;
```

If the program runs somewhere without a database, such as a CI job, save the catalog to a file first.
The [snapshot example](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-catalog/examples/snapshot.rs)
does that, and
[check_queries](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-analyze/examples/check_queries.rs)
checks a folder of SQL files against the result.
