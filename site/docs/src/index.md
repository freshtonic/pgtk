# pgtk documentation

pgtk is a set of Rust libraries that understand SQL the way PostgreSQL does. They run in your
program, without a server.

[Getting started](getting-started.md) checks three queries against a built-in catalog, which takes
a few minutes. After that, the crate you need depends on the question you have:

| Question | Crate |
|---|---|
| Will PostgreSQL parse this SQL? Which version does it need? | [pgtk-sql](../pgtk-sql/index.html) |
| Which tables, types and functions does my database have? | [pgtk-catalog](../pgtk-catalog/index.html) |
| Is this query valid for my schema, and what does it return? | [pgtk-analyze](../pgtk-analyze/index.html) |
| What SQL does this psql script send? | [pgtk-psql](../pgtk-psql/index.html) |
| How do I build a proxy, a client or a test server? | [pgtk-proto](../pgtk-proto/index.html) |

pgtk-analyze uses the first two, so most tools need those three together. pgtk-proto works on its
own.

Read the [limitations](limitations.md) before you choose pgtk for a project. If you already use
pg_query.rs or sqlparser-rs, [Compare SQL parsers](compare.md) covers the differences.

The API of each published crate is on docs.rs: [pgtk-sql](https://docs.rs/pgtk-sql),
[pgtk-catalog](https://docs.rs/pgtk-catalog), [pgtk-analyze](https://docs.rs/pgtk-analyze) and
[pgtk-psql](https://docs.rs/pgtk-psql).
