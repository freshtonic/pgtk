# Workspace crates

The five main crates have a page each: [pgtk-sql](../pgtk-sql/index.html),
[pgtk-catalog](../pgtk-catalog/index.html), [pgtk-analyze](../pgtk-analyze/index.html),
[pgtk-psql](../pgtk-psql/index.html) and [pgtk-proto](../pgtk-proto/index.html).

The repository has more crates, which you don't add to a project yourself. Two of them are parts of
the main crates:

| Crate | Purpose |
|---|---|
| [pgtk-sql-grammar](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-sql-grammar) | The generated grammar. pgtk-sql exports everything in it. |
| [pgtk-proto-fsm](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-proto/pgtk-proto-fsm) | The macro that generates the connection types of pgtk-proto. |

The rest are for developing and testing pgtk:

| Crate | Purpose |
|---|---|
| [pgtk-oracle](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-oracle) | Builds PostgreSQL's parser, to compare with pgtk-sql. |
| [pgtk-psql-oracle](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-psql-oracle) | Builds the lexers of psql, to compare with pgtk-psql. |
| [pgtk-test-server](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-test-server) | Builds and starts temporary PostgreSQL servers for tests. |
| [pgtk-sql-bench](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-sql-bench) | Runs the [parser benchmark](../benchmarks/latest/). |
| [pgtk-proto-burn-in](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-proto/pgtk-proto-burn-in) | Runs pgtk-proto under load for a long time. |
| [pgtk-catalog-xtask](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-catalog-xtask) | Generates the built-in catalogs. |
| [pgtk-sql-xtask](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-sql-xtask) | Draws the SQL grammar as railroad diagrams on web pages. |
| [pgtk-test-features](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-test-features) | Turns on the features that the tests need. |
| [pgtk-skills](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-skills) | Tests the code in the [agent skills](https://github.com/freshtonic/pgtk/tree/main/skills). |
| [pgtk-site](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-site) | Runs the code samples on this website. |
