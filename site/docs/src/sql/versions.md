# PostgreSQL versions

Each PostgreSQL release changes the grammar. pgtk-sql follows one release in each build, and a Cargo feature
selects it:

```toml
[dependencies]
pgtk-sql = { version = "0.12", default-features = false, features = ["pg16", "spans"] }
```

The features are `pg14` to `pg19`, and `pg19` is the default. Each one follows a specific minor release:

| Feature | PostgreSQL |
|---|---|
| `pg14` | 14.24 |
| `pg15` | 15.19 |
| `pg16` | 16.15 |
| `pg17` | 17.11 |
| `pg18` | 18.6 |
| `pg19` | 19.0 |

If your tool has to work with several server versions, build for the newest one. A build for PostgreSQL 19
can [find the oldest version](../how-to/oldest-version.md) that accepts each statement.

## In a library

A build can only have one version. Cargo combines the features that every crate in the build asks for, so
two crates that ask for different versions make the build fail. If you publish a library, turn off the
default and pass the choice on:

```toml
[dependencies]
pgtk-sql = { version = "0.12", default-features = false, features = ["spans"] }

[features]
default = ["pg19"]
# and the same for pg14 to pg17
pg18 = ["pgtk-sql/pg18"]
pg19 = ["pgtk-sql/pg19"]
```

`pgtk_sql::TARGET_VERSION` tells your code which version it was built for.

## Build time

The parser is generated when you build, which takes about a minute the first time. Cargo repeats it when
you change the version feature or update pgtk-sql, but not when you edit your own code.
[Two settings](../getting-started.md#make-the-first-build-faster) shorten it to about 7 seconds.
