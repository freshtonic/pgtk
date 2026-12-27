# Read meta-commands

`parse` divides a script into its parts without running anything. Use it to list the commands in a script,
or to build an editor or a formatter for psql files.

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/psql_commands.rs:sample}}
```

```text
{{#include ../../../output/psql_commands.txt}}
```

Each command has its own rules for arguments. `\copy` takes the whole line, for example, and `\set` splits
it at spaces and removes single quotes. `text()` returns an argument as it was written, and `value()` returns what
psql would make of it. A variable without a value stays as it is. `value()` is `None` if the argument contains
a shell command in backquotes, because pgtk-psql doesn't run it.

The other parts of a script are its SQL text, its variables, and the data that follows a
`COPY … FROM STDIN`. The data isn't read as SQL, even if it looks like SQL.

`conditionals()` returns the `\if` blocks of a script, and reports an `\endif` or `\else` that is in the
wrong place.

## Format a script

`pgtk_psql::format::format` lays out the SQL of a script with
[pgtk-sql's formatter](../sql/format.md). It copies commands and data exactly. A statement that contains a
variable or ends with a command such as `\g` is copied too, so it keeps its layout.
