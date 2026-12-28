# Check several server versions

`TargetVersion` is the version of the server that will run the query. One build can check for any version
up to the one it parses, which is PostgreSQL 19 by default:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/analyze_versions.rs:sample}}
```

```text
{{#include ../../../output/analyze_versions.txt}}
```

The target version controls the syntax that is accepted and the wording of errors. The functions and tables
come from the catalog, so use a catalog from the same version. If you test an upgrade with the old catalog,
you won't notice a function that the new version removed.

`Settings::new` returns an error if the target is newer than the build. The Cargo features `pg14` to `pg19`
select the version of the build, and [they work as they do in pgtk-sql](../sql/versions.md).

The syntax is only checked against the target by `analyze_sql`. If you parse a statement yourself and call
`analyze`, check its [minimum version](../how-to/oldest-version.md) first.

pgtk's tests [compare types and errors](../testing.md#types-and-errors) with a server of each version from 14 to 19.
