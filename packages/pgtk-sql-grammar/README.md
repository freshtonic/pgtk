# pgtk-sql-grammar

[![docs.rs](https://img.shields.io/docsrs/pgtk-sql-grammar)](https://docs.rs/pgtk-sql-grammar)

The generated PostgreSQL grammar of [pgtk-sql](https://crates.io/crates/pgtk-sql): the AST node
types, the tokens and the identifier folding that the grammar calls.

Use pgtk-sql, which re-exports all of this crate and adds the document interface, the formatter,
rejections and the minimum version of a statement. The grammar is a crate of its own so that an
edit to the hand-written code of pgtk-sql does not regenerate or recompile it (pgtk-sql ADR 0014).
Its interface follows pgtk-sql and has no stability promise of its own.

Select the PostgreSQL version with exactly one of the features `pg14` ... `pg19` (the default is
`pg19`), through pgtk-sql.

MIT licence.
