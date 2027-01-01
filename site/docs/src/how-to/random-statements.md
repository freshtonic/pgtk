# Test with random statements

A program that reads SQL will meet syntax that its author never thought of. With the `plausible` feature,
pgtk-sql makes random statements from bytes, which you can use to test your own code:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/sql_random.rs:sample}}
```

The same bytes always give the same statement, so you can repeat a failure. With
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz), use the bytes that the fuzzer supplies.

Statements can be deeply nested. Run the code on a thread with a large stack, such as 64 MiB, or it may
overflow.

PostgreSQL's parser rejects about 1 in 10,000 of the statements. Those break a rule that the types don't
express, and pgtk-sql rejects them with the same error. If your test needs valid syntax every time, parse
each statement first and skip those that are rejected. The names of tables and columns are made up, so most
statements won't run on a real database.

Names that are too long, such as `a.b.c.d` in statements like `DROP TABLE`, are left out. They parse, but
PostgreSQL refuses them when it looks for the table.

The code also needs the `bumpalo` crate for the arena, and `recursa` for the sampler. The `()` is the context
of the sampler: pgtk-sql doesn't use one, so any type works.
