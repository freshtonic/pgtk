# Test with random statements

A program that reads SQL will meet syntax that its author never thought of. With the `arbitrary` feature,
pgtk-sql makes random statements from bytes, which you can use to test your own code:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/sql_random.rs:sample}}
```

The same bytes always give the same statement, so you can repeat a failure. With
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz), use the bytes that the fuzzer supplies.

Statements can be deeply nested. Run the code on a thread with a large stack, such as 64 MiB, or it may
overflow.

PostgreSQL rejects about 20% of the statements, because some types in the tree still allow more than the
grammar does. If your test needs valid SQL, parse each statement first and skip those that are rejected.
`SampleMode::Plausible` leaves out forms that parse but always fail later, such as a name with four parts.
