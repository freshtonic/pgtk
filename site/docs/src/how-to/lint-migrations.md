# Check migrations for risky changes

Some statements are valid and still cause an outage. `CREATE INDEX` blocks writes to the table until it
finishes, unless you add `CONCURRENTLY`. A linter can find these before they reach production.

A rule is a [visitor](../sql/visitors.md) that looks at one field. This one finds `CREATE INDEX` without
`CONCURRENTLY`:

```rust,ignore
fn enter(&mut self, node: &CreateIndexStmt<'_>) -> ControlFlow<VisitBreak<Infallible>> {
    if !node.concurrently {
        println!("CREATE INDEX without CONCURRENTLY blocks writes to the table");
    }
    ControlFlow::Continue(())
}
```

The [migration_lint](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-sql/examples/migration_lint.rs)
example is a complete linter that you can copy. It also finds:

- `ADD COLUMN … NOT NULL` without a default, which fails if the table has rows
- `DROP COLUMN`, which breaks programs that still read the column
- `ALTER COLUMN … TYPE`, which can rewrite the whole table
- `UPDATE` and `DELETE` without `WHERE`

Run it from a copy of the repository:

```console
cargo run -p pgtk-sql --features spans --example migration_lint -- migrations/*.sql
```

It prints the file, line and rule of each problem, and exits with status 1 if it finds any, so a CI job
fails.

## Rules that need the database

The linter sees only the SQL. It can't tell that a table is small enough to lock, or that it was created
earlier in the same migration. The [catalog](../catalog/load.md) of your database can tell a rule which
tables and columns exist already, but not how many rows a table has or which indexes are on it.
