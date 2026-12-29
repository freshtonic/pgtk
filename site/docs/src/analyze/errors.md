# Handle an error

`analyze_sql` fails in one of three ways:

| Error | Meaning |
|---|---|
| `Rejected` | pgtk-sql can't parse the text. PostgreSQL's parser rejects it too, and we know of [no exception](../limitations.md#the-parser). |
| `Diagnostic` | The query parses, but a name, a type or a rule is wrong. |
| `Unsupported` | pgtk-analyze can't check this query. |

Don't treat `Unsupported` as a failure of the query. A CI check should report it separately and carry on.
None of the statements in the regression suites of PostgreSQL 14 to 19 cause it at the moment.

## Explain it to the user

A `Diagnostic` has PostgreSQL's code, message, detail, hint and position, and an explanation that pgtk-analyze
adds:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/analyze_error.rs:sample}}
```

```text
{{#include ../../../output/analyze_error.txt}}
```

For a misspelled name, `explanation.help` suggests the nearest one that exists.

`span` is the range of bytes in your text. `position` counts characters from 1, as PostgreSQL does. With the
`miette` feature, the errors can be printed in a terminal with the query and an arrow to the problem. The
[report](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-analyze/examples/report.rs)
example shows how.

## Check the values

PostgreSQL rejects `'abc'::int` while it analyses the query. pgtk-analyze accepts it, unless you give it a
literal validator. `BuiltinLiterals` has the rules of most built-in types:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/analyze_values.rs:sample}}
```

```text
{{#include ../../../output/analyze_values.txt}}
```

It checks `smallint`, `integer`, `bigint`, `oid`, `numeric`, `real`, `double precision`, `boolean`, `uuid`,
`json`, `jsonb`, `jsonpath`, `date`, `time`, `timestamp`, `interval`, `bytea`, bit strings, enums, and the
geometric and network types, with the messages of the target version. It also checks arrays, composite types
and ranges of these. Other values pass. A date such as `31/12/2025` also passes, unless you set `date_order` in the
[settings](sessions.md#other-settings), because servers read it in different orders. For another type, implement
[`LiteralValidator`](https://docs.rs/pgtk-analyze/latest/pgtk_analyze/trait.LiteralValidator.html) and call
`BuiltinLiterals` for the rest.

## Schema changes

PostgreSQL doesn't look at the names in a statement such as `ALTER DOMAIN` until it runs, so `analyze_sql`
accepts it. `check_utility_sql` looks them up:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/analyze_utility.rs:sample}}
```

```text
{{#include ../../../output/analyze_utility.txt}}
```

It covers `ALTER DOMAIN`, `DROP DOMAIN`, `DROP TYPE`, and an `ALTER TABLE` that drops, alters or renames
one column. For anything else it returns `None`, which doesn't mean that the statement is correct.
