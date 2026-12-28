# pgtk-sql-bench

The parser benchmark of pgtk-sql (issue #69). It times four parsers on the PostgreSQL 17.9
regression corpus, one statement per call:

| Engine | What it times | Corpus |
|---|---|---|
| pgtk-sql | `Statement::parse`: lex, parse, the arena AST | full |
| PostgreSQL | `raw_parser()` of the pinned release, through `pgtk-oracle` | full |
| pg_query.rs | `pg_query::parse`, and `pg_query::split_with_parser` for the raw parse alone | full |
| sqlparser-rs | `Parser::parse_sql` with `PostgreSqlDialect` | partial: the statements that it accepts |

The latest report of a release is at <https://freshtonic.github.io/pgtk/benchmarks/latest/>, and
every report is listed at <https://freshtonic.github.io/pgtk/benchmarks/>.

## Running it

```bash
packages/pgtk-sql-bench/scripts/run
```

The script builds the two binaries of this workspace in release mode and runs the bench. The
report goes to `packages/pgtk-sql-bench/target/reports/<time>-<commit>/`:

- `index.html`: the report as one page, with the charts inline.
- `report.md`, `full-corpus.svg` and `head-to-head.svg`: the same report as Markdown.
- `data.json`: every round of every engine, the counts and the run's machine and versions.

`--rounds N` (or `PGTK_BENCH_ROUNDS`) sets the timed rounds (default 31), `--out DIR` the report
directory, and `--release TAG` (or `PGTK_BENCH_RELEASE`) the release that the report is for.

It needs what the oracle tests of pgtk-sql need: the `vendor/postgres` submodule with its history,
the pinned PostgreSQL releases (`packages/pgtk-sql/scripts/fetch-postgres-pins`), and `bison`,
`flex` and libxml2 for the PostgreSQL build of `pgtk-oracle`. pg_query also needs libclang for
bindgen.

## What it does

1. **Probe.** Each engine parses each statement of the frozen corpus (`FrozenStatements::pinned()`,
   the 43,474 legacy statement ranges, which leave out some statements that hold a colon; the
   differential suite of pgtk-sql checks the 44,164 submissions of psql instead) and each stress fixture once.
2. **Parity check.** The **full corpus** is the 43,122 of these statements that PostgreSQL accepts. pgtk-sql and
   pg_query must accept exactly that set, or the bench stops with a list. The two
   exceptions are pinned in `known-differences.tsv` with their reasons, and the report lists them:
   statements that pg_query accepts and PostgreSQL rejects, so they are outside every timed set.
   A pinned line that no longer occurs stops the bench too.
3. **sqlparser coverage.** sqlparser runs on the full corpus. The bench counts what it accepts,
   rejects and panics on, per corpus file.
4. **Rounds.** A round is one pass over every workload with each engine, on two sets: the full
   corpus, and the **shared subset** that every engine accepts. The order of the engines rotates
   from round to round. One untimed round warms up. pg_query runs its rounds afterwards in its own
   process (below).
5. **Report.** Two views. *Full corpus*: each engine on the full corpus, and sqlparser on its own
   subset, marked partial (a coverage column, a hatched bar with its coverage, and no relative
   time). *Head to head*: all engines on the shared subset. Each row gives the median round, the
   p25–p75 spread and the min–max.

Shared runners are noisy: compare the engines of one report with each other, not the numbers of two
reports.

## Decisions

- **A workspace of its own.** pg_query builds libpg_query from C, with bindgen and prost-build.
  This crate is excluded from the root workspace and has its own `Cargo.lock`, so pg_query is not in
  the root `Cargo.lock`. `scripts/update-third-party` (reindeer reads the root `Cargo.lock` only)
  does not vendor it, the Buck build does not see it, and the library build of pgtk-sql does not
  change. It has no `BUCK` file.
- **pg_query in a separate process.** libpg_query and `pgtk-oracle` both compile PostgreSQL's
  parser, with the same unprefixed C symbols (`raw_parser`, `palloc`, ...). They cannot link into
  one binary, so `pg-query-timer` (in this workspace) times pg_query, and the bench talks to it
  through a JSON file (`src/protocol.rs`).
- **pg18.** pg_query 18.x bundles PostgreSQL 18.6, so pgtk-sql and the oracle build the `pg18`
  target version, whose pin is the same release. Every engine parses with one grammar.
- **What pg_query costs.** `pg_query::parse` encodes the tree as protobuf in C and decodes it into
  Rust structs. A user pays for that, so the pg_query.rs row includes it. The raw-parse row
  (`split_with_parser`) runs the raw parser and hands back statement boundaries only.
- **Licences.** The bench is not published, so `cargo deny check licenses` does not cover it.
  pg_query is MIT. The Advisories workflow checks its `Cargo.lock`.
- **The `parse` bench of pgtk-sql stays.** It times the statements that every engine accepts, and
  the release gate uses its `PG_SQL_PARITY_MAX` ceiling.

## Publishing

`.github/workflows/benchmarks.yml` runs the bench on each `pgtk-sql-v*` release and by hand, and
`site/publish.py` adds the report to the `gh-pages` branch:

- `/benchmarks/latest/`: the latest release.
- `/benchmarks/<tag>/`: each release.
- `/benchmarks/runs/<time>-<commit>/`: each run by hand.
- `/benchmarks/index.json`: every report and the path of its `data.json`, for a trend page.

The branch is the one GitHub Pages site of the project. `.github/workflows/site.yml` publishes the
website in `site/` to the rest of the branch, and never changes `/benchmarks/`.
