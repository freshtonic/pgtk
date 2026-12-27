# Describe a query

`analyze_sql` answers what PostgreSQL would answer if a driver asked it to describe the query. You get the
columns of the result and the types of the parameters.

Create one `Analyzer` and use it for every query. [Getting started](../getting-started.md) shows how to set
it up.

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/analyze_columns.rs:sample}}
```

```text
{{#include ../../../output/analyze_columns.txt}}
```

`origin` is the table and column that a result comes from. A computed column has none.

`ty` is the type, and `typmod` holds its modifier, such as the length of a `varchar(20)`. PostgreSQL
doesn't say whether a result can be null, so pgtk-analyze doesn't either. The `not_null` flag of the origin
column is a hint, but an outer join can still produce nulls.

## Parameters

The type of `$1` usually follows from how it's used. If it doesn't, PostgreSQL needs to be told, and so
does pgtk-analyze. The second argument of `analyze_sql` lists the types in order, with `None` for those that
it should work out:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/analyze_declared.rs:sample}}
```

```text
{{#include ../../../output/analyze_declared.txt}}
```

## More than the result

The analysis also records what was found inside the query: the type of each expression, the function and
operator that each call uses, and the casts that PostgreSQL adds. They are stored by syntax tree node, so
parse the statement with pgtk-sql and call `analyze` to use them. The
[Analysis](https://docs.rs/pgtk-analyze/latest/pgtk_analyze/struct.Analysis.html) type lists them all.
