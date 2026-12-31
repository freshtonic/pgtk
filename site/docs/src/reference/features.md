# Cargo features

## PostgreSQL version

pgtk-sql, pgtk-analyze and pgtk-psql have the features `pg14`, `pg15`, `pg16`, `pg17`, `pg18` and
`pg19`. Turn on exactly one, and the same one for all three crates. The default is `pg19`.
[PostgreSQL versions](../sql/versions.md) explains how to choose.

pgtk-catalog and pgtk-proto work with every version they support in one build. pgtk-catalog accepts `pg19`,
but it has no effect.

## pgtk-sql

| Feature | Effect |
|---|---|
| `spans` | Keeps the location of each part of the SQL. The `document` module, `format_sql` and fingerprints need it. |
| `miette` | Rejections can be printed in a terminal with miette. |
| `plausible` | Makes random statements for tests. |

## pgtk-catalog

None of these are on by default.

| Feature | Effect |
|---|---|
| `postgres` | Loads a catalog with the `postgres` crate. |
| `tokio-postgres` | Loads a catalog with the `tokio-postgres` crate. Turns on `async`. |
| `async` | Adds `AsyncExecutor` and `load_async`, for another async driver. |
| `serde` | Saves a catalog and reads it back. |
| `fixture` | Includes a built-in catalog for each PostgreSQL version. Turns on `serde`. |

## pgtk-analyze

| Feature | Effect |
|---|---|
| `miette` | Errors can be printed in a terminal with miette. |

pgtk-psql and pgtk-proto have no other features for users. A feature whose name contains `oracle` is for
the tests of pgtk, and builds PostgreSQL from its source.
