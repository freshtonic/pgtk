# Find the oldest version that runs a statement

You develop with a new PostgreSQL, and a customer runs an old one. pgtk-sql can tell you which statements
the old server won't parse, and which part of each statement is the problem:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/oldest_version.rs:sample}}
```

```text
{{#include ../../../output/oldest_version.txt}}
```

`minimum_version_above` returns the first part, in source order, that the given version rejects.
`minimum_version` returns the oldest version that accepts the whole statement, or `None` if PostgreSQL 14
does.

## Check numbers as well

PostgreSQL 16 added numbers such as `0x42F` and `1_000`. They don't change the tree, so a second function,
`lexical_minimum_version_above`, looks for them in the tokens. A complete check calls both.

The [version_check](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-sql/examples/version_check.rs)
example does this for a set of files, and fails if a statement needs a newer server. Run it from a copy of
the repository:

```console
cargo run -p pgtk-sql --features spans --example version_check -- --server 15 migrations/*.sql
```

## What it can't tell you

The check covers syntax. A function or a system column that the old server doesn't have isn't found, so use
[pgtk-analyze](../../pgtk-analyze/index.html) with a catalog from that version.

`CREATE PUBLICATION … FOR TABLE t` is reported as needing PostgreSQL 15, although 14 accepts it.
