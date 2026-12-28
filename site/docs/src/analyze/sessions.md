# Settings and sessions

The meaning of a query depends on more than the schema. `Settings` holds what stays the same between
queries, and `Session` holds what earlier statements created.

## The search path

The search path decides which table a name without a schema refers to. Use the one that your application's
connections have. If you loaded the catalog with such a connection, read it from there:

```rust,ignore
let path = catalog.metadata().search_path.clone();
let names = path.iter().map(|name| name.as_str());
let settings = Settings::new(&catalog, TargetVersion::Pg17, names)?;
```

## Other settings

These start at PostgreSQL's defaults, so set one only when your connections change it. Two
start as unknown: `role`, and `date_order`, because each server gets its own default when it is created:

| Field of `Settings` | Default | PostgreSQL setting |
|---|---|---|
| `transform_null_equals` | `false` | `transform_null_equals` |
| `standard_conforming_strings` | `true` | `standard_conforming_strings`. PostgreSQL 19 can't turn it off. |
| `restrict_nonsystem_views` | `false` | `restrict_nonsystem_relation_kind`, when it contains `view` |
| `role` | none | The current role. See [row-level security](#row-level-security). |
| `row_security` | `true` | `row_security` |
| `date_order` | `None` | The second part of `DateStyle`, such as `MDY`. Only a [check of the values](errors.md#check-the-values) reads it, and `None` means that it isn't known. |

## Row-level security

A row-level security policy can make PostgreSQL reject a query. For example, a policy that reads its
own table fails with `infinite recursion detected in policy for relation "t"`. Policies depend on the
role that runs the query, so pgtk-analyze reports these errors only when you name that role:

```rust,ignore
settings.role = catalog.role_named("app_user");
```

Without a role, pgtk-analyze accepts the query. The analysis never adds a policy's condition to your query.

## Prepared statements and cursors

`EXECUTE` and `FETCH` depend on an earlier `PREPARE` or `DECLARE`. The analysis tells you what a statement
would change, and you apply it to the session before the next one:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/analyze_session.rs:sample}}
```

```text
{{#include ../../../output/analyze_session.txt}}
```

If the session doesn't have the prepared statement, the result has no columns and there is no error.
PostgreSQL reports that error later, when the statement runs.

## Failed transactions

After an error inside a transaction, PostgreSQL rejects every statement with `25P02` until the transaction
ends or rolls back to a savepoint. pgtk-analyze can't know that a statement failed when it ran, so call
`session.fail_transaction()` when one does. Applying the change of a `ROLLBACK`, `COMMIT` or `ROLLBACK TO`
ends that state.

## Single queries

Most applications send each query on its own. In that case, pass an empty `Session` every time.

## Statements that change the schema

A session doesn't record `CREATE TABLE`, because tables belong to the catalog. To check queries that depend
on a migration, run the migration on a database and load its catalog.
