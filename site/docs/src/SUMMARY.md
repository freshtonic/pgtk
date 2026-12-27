# Summary

[Introduction](index.md)

- [Getting started](getting-started.md)
- [Compare SQL parsers](compare.md)

# pgtk-sql

- [Parse a statement](sql/parse.md)
- [The syntax tree](sql/syntax-tree.md)
- [Find something in a query](sql/visitors.md)
- [Format SQL](sql/format.md)
- [Handle a rejection](sql/rejections.md)
- [PostgreSQL versions](sql/versions.md)
- [How fingerprints work](sql/fingerprint-algorithm.md)

# pgtk-catalog

- [Load a catalog](catalog/load.md)
- [Look things up](catalog/look-up.md)

# pgtk-analyze

- [Describe a query](analyze/describe.md)
- [Handle an error](analyze/errors.md)
- [Settings and sessions](analyze/sessions.md)
- [Check several server versions](analyze/versions.md)

# pgtk-psql

- [Render a psql script](psql/render.md)
- [Read meta-commands](psql/commands.md)

# pgtk-proto

- [Connect to a server](proto/client.md)
- [Accept clients](proto/server.md)
- [Build a proxy](proto/proxy.md)
- [Security choices](proto/security.md)

# How do I…?

- [Check every query in CI](how-to/check-queries.md)
- [Check migrations for risky changes](how-to/lint-migrations.md)
- [Find the oldest version that runs a statement](how-to/oldest-version.md)
- [Group similar queries](how-to/group-queries.md)
- [Log the SQL an application sends](how-to/log-queries.md)
- [Test with random statements](how-to/random-statements.md)

# Reference

- [Cargo features](reference/features.md)
- [Glossary](reference/glossary.md)

# How it works

- [How the crates fit together](architecture.md)
- [How pgtk is tested](testing.md)
- [Limitations](limitations.md)
- [Design decisions](design.md)

# Project

- [Workspace crates](crates.md)
- [Changelogs](changelog.md)
  - [pgtk-sql](changelog/pgtk-sql.md)
  - [pgtk-catalog](changelog/pgtk-catalog.md)
  - [pgtk-analyze](changelog/pgtk-analyze.md)
  - [pgtk-psql](changelog/pgtk-psql.md)
  - [pgtk-proto](changelog/pgtk-proto.md)
