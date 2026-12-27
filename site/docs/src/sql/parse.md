# Parse a statement

`parse_sql` reads a text that holds any number of statements. The documentation assumes the `spans`
feature, which keeps the location of each part of the SQL:

```console
cargo add pgtk-sql --features spans
```

`items()` returns each statement with its location. The result borrows from the text, so keep the text
for as long as you use the statements.

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/sql_statements.rs:sample}}
```

```text
{{#include ../../../output/sql_statements.txt}}
```

If you don't need locations, `statements()` returns the statements alone.

A colon variable such as `:name`, or a line such as `\d orders`, belongs to psql. PostgreSQL's parser
rejects them, so `parse_sql` does too. [pgtk-psql](../../pgtk-psql/index.html) turns a psql script into
SQL.

## Continue after an error

`parse_sql` stops at the first statement that PostgreSQL would reject. An editor needs to know about the
others too, and `parse_sql_recovering` starts again after the next semicolon:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/sql_recover.rs:sample}}
```

```text
{{#include ../../../output/sql_recover.txt}}
```

It ignores a semicolon in a string, in parentheses, or inside a `BEGIN ATOMIC … END` function body. If the
error is an unclosed quote, there is no reliable place to restart, so the rejected part can include the
rest of the file.

## Parse without the spans feature

Without `spans`, the `document` module isn't available. Parse one statement with `lex` and
`Statement::parse`:

```rust,ignore
use pgtk_sql::{ast::Statement, lex};

let lexed = lex("SELECT id FROM orders");
let mut input = lexed.input();
let statement = Statement::parse(&mut input)?;
```
