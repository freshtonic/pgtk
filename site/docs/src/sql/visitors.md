# Find something in a query

A table can appear in a subquery, in a `WITH` clause or under `EXPLAIN`. A visitor finds it wherever it
is, so you don't have to write a function that walks the tree. You name the types that interest you, and
`enter` is called for each value of those types.

This program lists the tables that a statement changes:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/sql_written_tables.rs:sample}}
```

```text
{{#include ../../../output/sql_written_tables.txt}}
```

`old` isn't in the list, because the tables of a `FROM` clause have another type. `RelationExpr` is the
target of `UPDATE`, `DELETE` and `MERGE`, and of commands such as `ALTER TABLE` and `TRUNCATE`. A few
statements that only read or lock a table use it as well. The target of `INSERT` has a type of its own, so
a complete tool would handle that type too.

The visitor traits are in [recursa](https://docs.rs/recursa), the parser generator behind pgtk-sql. Add
it with `cargo add recursa`.

## The attributes

- `dispatch` lists the types to visit. Write each one with its full path and the lifetime `'a`.
- `error` is the type that `enter` can fail with. `Infallible` says that it never fails.
- `event` is always `pgtk_sql::__RecursaVisitEvent`.

Implement `Visitor` once for each type in `dispatch`.

## Stop early

`enter` decides what happens next through its return value:

| Return value | Effect |
|---|---|
| `ControlFlow::Continue(())` | Visit what is inside this value |
| `ControlFlow::Break(VisitBreak::SkipChildren)` | Skip what is inside it, and carry on |
| `ControlFlow::Break(VisitBreak::Finished)` | Stop the walk |
| `ControlFlow::Break(VisitBreak::Error(error))` | Stop the walk with an error |

`exit` is called after the contents of a value have been visited. Use it to keep track of how deep you are
in nested queries.

A visitor sees names as text and doesn't know what they refer to. `old` above could be a table or the name
of a `WITH` query. [pgtk-analyze](../../pgtk-analyze/index.html) looks names up as PostgreSQL does.
