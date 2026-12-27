# Compare SQL parsers

pg_query.rs and sqlparser-rs are the other two common ways to parse PostgreSQL's SQL in Rust. This
page compares pgtk-sql 0.5 with [pg_query.rs](https://github.com/pganalyze/pg_query.rs) 18.1 and
[sqlparser-rs](https://github.com/apache/datafusion-sqlparser-rs) 0.64.

| | pgtk-sql | pg_query.rs | sqlparser-rs |
|---|---|---|---|
| How it parses | Rust, generated from its syntax tree types | PostgreSQL's own C parser | Rust, written by hand |
| PostgreSQL versions | 14 to 19, one for each build | One for each release of the crate, now 18 | No specific version |
| Other databases | No | No | Many dialects |
| Needs a C compiler | No | Yes | No |
| Syntax tree | A type for each part of the grammar | PostgreSQL's parse tree | One set of types for all dialects |
| Fingerprints | Yes, from the next release | Yes | No |
| Text of a query without its constants | No | Yes | No |
| Types and result columns | With pgtk-analyze | No | No |

## When pg_query.rs is the better choice

It contains PostgreSQL's parser, so it's correct by definition for its version. Choose it to display
queries from a log, because it can replace their constants with parameters and shorten long ones. If you
already store fingerprints that pg_query made, note that pgtk-sql's are different. Its tree has the same shape as the tree inside PostgreSQL,
which helps if you already know that structure.

It builds C code, so you need a C compiler for each platform you target.

## When sqlparser-rs is the better choice

Choose it if your SQL comes from several databases, or if you're designing a dialect of your own. Its
README says that it checks only syntax, and that it accepts some queries that a specific database
would reject. The README also describes its source locations as a work in progress.

## When pgtk-sql is the better choice

Choose it if you need PostgreSQL's exact answer without C, or for a version other than the newest.
Because each part of the grammar has its own type, a `match` on the tree covers every form that
PostgreSQL accepts. If you also need to know whether tables and columns exist, pgtk-analyze uses the
same tree.

## Speed and coverage

These figures come from the
[benchmark report for pgtk-sql 0.5.0](../benchmarks/pgtk-sql-v0.5.0/), which parses the 43,122
statements of PostgreSQL's regression suite that PostgreSQL 18 accepts:

| Parser | Statements accepted | Time |
|---|--:|--:|
| PostgreSQL's parser, called from Rust | 100% | 72 ms |
| pg_query.rs, without building a Rust tree | 100% | 57 ms |
| pg_query.rs | 100% | 332 ms |
| pgtk-sql | 100% | 109 ms |
| sqlparser-rs | 91.8% | 224 ms for the statements it accepts |

On the statements that all of them accept, pgtk-sql took 99 ms and sqlparser-rs took 224 ms. The
regression suite tests unusual syntax on purpose, so everyday SQL is likely to be accepted more often
than these percentages suggest.
