# Render a psql script

psql changes a script before it sends anything to the server. It fills in variables, runs commands such as
`\set`, and leaves out the parts of an `\if` that don't apply. `render` does the same and returns the SQL
that remains:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/psql_render.rs:script}}
```

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/psql_render.rs:sample}}
```

```sql
{{#include ../../../output/psql_render.txt}}
```

`Variables` holds the values that you would pass with `psql -v`. A `\set` in the script changes them for
the lines after it, and `rendered.variables()` returns their values at the end.

`parse_sql()` on the result reads the SQL with pgtk-sql, and `sql()` gives you the text.

## A variable without a value

psql leaves the variable in the text, and the server then reports a syntax error. pgtk-psql leaves it too,
and tells you which ones they were:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/psql_unbound.rs:sample}}
```

```text
{{#include ../../../output/psql_unbound.txt}}
```

pgtk-psql never runs a command in backquotes. A `\set` that uses one changes nothing, an `\if` that uses
one is false, and `unevaluated()` lists both.

## Find an error in the script

An error in the SQL has a position in the rendered text. The source map turns it into a position in the
script:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/psql_error.rs:sample}}
```

```text
{{#include ../../../output/psql_error.txt}}
```

If the error is inside a value that was filled in, `origin` returns `Substituted` with the range of the
variable in the script.

## What psql sends at once

psql sends the text up to each semicolon as one message. `\;` joins two statements into one message, and
`\g` ends a message without a semicolon. `submissions()` lists the messages:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/psql_submissions.rs:sample}}
```

```text
{{#include ../../../output/psql_submissions.txt}}
```

The server runs the statements of one message in a single transaction, so this matters if you replay a
script.
