# Put the generated grammar in its own crate

Status: accepted

The build script of pgtk-sql ran recursa-codegen on every module of the crate, and the crate then
compiled as one rustc job of about 85 s (2026-12, Linux, 4 cores). An edit to a hand-written module
that the grammar does not use, such as `document.rs` or `formatter.rs`, paid the whole cost again
(freshtonic/pgtk#177).

## The decision

The grammar is the crate `pgtk-sql-grammar` (`packages/pgtk-sql-grammar`). It holds the
`recursa::grammar!` invocation, the build script, and the modules that the grammar names: `ast`,
`tokens` and `ident` (the folds and checks that `#[classify]` and the validators call). pgtk-sql
depends on it, re-exports all of it with `pub use pgtk_sql_grammar::*`, and forwards its version
features, `spans` and `plausible`. pgtk-sql keeps the modules that only read the AST: `document`,
`explanation`, `formatter`, `minimum_version`, `rejection`, `target_version` and `bench_data`.

Every path stays `pgtk_sql::...`, so no consumer changes. The tests stay in pgtk-sql and test the
grammar through the re-export.

## Why

An edit to the hand-written part of pgtk-sql now recompiles only pgtk-sql: 85 s became 1.2 s in
Cargo without incremental compilation. An edit to the grammar costs what it did (87 s), because
codegen and the generated code compile as before. Most commits touch the grammar, so this helps a
minority of edits; sharding the generated code (freshtonic/pgtk#190) is the change for the rest.

## Consequences

- A module that the grammar names goes in pgtk-sql-grammar. The generated code and the AST cannot
  call into pgtk-sql, because pgtk-sql depends on the grammar.
- pgtk-sql-grammar is published, before pgtk-sql, in each release that changes it. Its interface
  follows pgtk-sql and has no stability promise of its own.
- pgtk-sql has no build script. pgtk-sql-grammar runs the target-version check
  (`build-support/target_version.rs`, a link to the file of pgtk-sql), with the message that
  names pgtk-sql.

## Note, 2026-12-31

The `plausible` feature replaced the `arbitrary` feature. This record now uses the new name.
