# pgtk-sql Domain

`pgtk-sql` is a PostgreSQL parser built with Recursa. Each build targets one
PostgreSQL version, PostgreSQL 19 by default. The port preserves language coverage
and semantic information without promising compatibility with the legacy Rust
API.

## Canonical terms

- **Target version**: the one PostgreSQL major version whose raw parser a
  pgtk-sql build reproduces, and whose psql client language a pgtk-psql build
  reproduces. It is pinned to one exact release: the latest minor release of
  that major. A build has exactly
  one target version, and the psql document and the SQL in it always come
  from that same release. `pgtk-analyze` calls it the Grammar Version; its
  own Target Version is the version of the server a Statement will run on,
  which the caller chooses for each Analysis.
- **Version feature**: the Cargo feature that selects the target version:
  `pg14`, `pg15`, `pg16`, `pg17`, `pg18` or `pg19`. They are mutually
  exclusive, and `pg19` is the default. `pg19-beta` is an alias of `pg19`,
  from before PostgreSQL 19.0; it is not a version feature of its own.
- **Version parity**: a build accepts exactly what its target version's raw
  parser (`gram.y` and `scan.l`) accepts, and rejects exactly what it
  rejects. Changes that only execution, the catalog or parse analysis enforce
  are not part of it. Neither is the `standard_conforming_strings = off`
  lexing mode: every target version lexes as if the setting is on. For a
  pgtk-psql build, version parity covers only the psql language that pgtk-psql
  models: `psqlscan.l` lexing and the send commands. Meta-commands that
  pgtk-psql keeps as unparsed text have no version gate.
- **Version gate**: a declaration that one grammar element (a statement,
  clause, field, lexer rule, keyword or keyword category) exists only from a
  target version ("added in N"), or only before one ("removed in N"). It is
  `#[config(since = pgN)]` or `#[config(before = pgN)]` inside an
  `ast_node!` or `tokens!` body, and a `#[cfg]` where recursa never sees it.
  Every version gate cites the research entry or the `gram.y`/`scan.l` change
  that justifies it. A `since` gate both removes the element and records the
  requirement (ADR 0010).
- **Merge gate**: the check that a branch passes before it merges to main.
  It proves one gate configuration: the default target version with spans
  and the `Plausible` derives, against that version's oracles.
- **Release gate**: the check that main passes before a release. It proves
  every target version with spans, the default target version without
  spans, the parity gate, and the corpus coverage of each version baseline.
- **Gate step**: one build-and-test invocation inside a merge gate or a
  release gate, for one target version and one gate configuration.
- **Gate configuration**: one distinct set of Cargo features that a gate
  builds the PostgreSQL parser with. Each one is a separate build of the
  generated grammar.
- **Version requirement**: the lowest target version whose grammar accepts
  one construct, which a `since` gate records. `pgtk_sql::minimum_version`
  reports the requirement of a parsed statement, with the construct, and,
  where `gram.y` raises a specific `ereport`, its SQLSTATE, message and hint
  (`docs/minimum-version.md`).
- **Widening**: a change where a newer target version gives a field a type
  that accepts everything the older type does. The requirement belongs to the
  shapes the newer type adds, never to the field, so a widening keeps a
  `#[cfg]` and gates those shapes instead.
- **PostgreSQL statement**: one semantically typed statement accepted by the
  supported PostgreSQL grammar.
- **SQL file item**: one statement, raw or COPY payload region, or the first
  strict rejection encountered while processing a SQL file.
- **Rejection**: the outcome when the target version's raw parser would
  refuse a text. It has a PostgreSQL part and an Explanation. The PostgreSQL
  part is what PostgreSQL reports: SQLSTATE `42601` with `syntax error at or
  near "..."`, or the SQLSTATE and message of a `gram.y` `ereport`, and the
  cursor position. The PostgreSQL part must agree with PostgreSQL exactly.
  _Avoid_: syntax error (as a separate term), parse error, parse failure.
- **Explanation**: the part of a Rejection that PostgreSQL does not give:
  labels (a span with a short message), notes, and help (a suggested change),
  for example the expected tokens in words. It adds to the PostgreSQL part
  and never changes it. `pgtk-analyze` uses the same term for its
  Diagnostics.
  _Avoid_: embellishment, decoration, extras.
- **Strict parse**: a parse of a document that stops at the first Rejection
  and returns only that Rejection.
- **Recovering parse**: a parse of a document that continues after a
  Rejection at the next statement boundary, so that each statement has its
  own result: a PostgreSQL statement or a Rejection. A boundary is a
  top-level `;`. A `;` in parentheses, in a quoted or dollar-quoted text, or
  in a `BEGIN ATOMIC ... END` body is not a boundary.
  _Avoid_: lenient parse, loose parse, best-effort parse.
- **psql document**: one client-side source document in psql's language --
  runs of SQL text, variable interpolations, and query-buffer terminators.
  It belongs to the `pgtk-psql` crate, never to this grammar: `gram.y` has no
  psql construct (ADR 0007).
- **Substitution**: the `pgtk-psql` step that turns a psql document into
  server SQL text plus a source map. It runs before any SQL parse, exactly
  as psql runs before the server.
- **Fingerprint**: one 64-bit value for the PostgreSQL statements that have the
  same raw parse tree when constants, repeats in a list of constants, and the
  names of session objects do not count. It needs no catalog.
  _Avoid_: query ID (`pg_stat_statements` computes that one after parse
  analysis), hash, digest.
- **PostgreSQL oracle**: the target version's authoritative raw-parser result.
- **Differential baseline**: the pinned corpus membership and outcome counts
  against the PostgreSQL oracle. Each target version has one version baseline
  over its suite and one over the shared corpus.
- **Suite of a target version**: the regression scripts of the release that the
  version pins. The parity figures of pgtk-sql are over it.
- **Expected version gap**: a corpus statement where a build of a
  target version does not pass the differential check with that version's
  oracle, because the grammar of that version is not complete. The version
  baseline lists them, and the increment of the version drains the list.
- **Shared corpus** (frozen corpus): the PostgreSQL 17.9 regression SQL files,
  the same for each target version. Tests read them by Git blob ID, so a move of
  the oracle pin does not change them.
- **Grammar migration**: the reproducible transformation from the immutable
  legacy grammar into current Recursa declarations.
- **Parity gate**: geomean of per-benchmark pgtk-sql/sqlparser medians at or
  below 1.0 on the statement-level benchmark (ADR 0006).
- **Parser gate**: pgtk-sql's Recursa parser must preserve the pinned
  differential outcomes, parsed values, failing tokens, and, when the
  `spans` feature is enabled, provenance.
- **Spans feature**: the opt-in Cargo feature that makes ordinary generated
  parse entry points retain occurrence provenance. The always-available
  `parse_without_spans` entry point is used by performance benchmarks for
  comparison with PostgreSQL's raw parser.
- **Quick profiling suite**: the three canonical profiling targets - corpus
  head-to-head, select_list_10000, bool_chain - used for fast before/after
  checks.
- **Document profiling suite**: the three document-level profiling targets -
  document_islands, document_island_size, document_boundary_depth - that time
  `document::parse_sql` with framing, each sweeping one axis (island count,
  island size, boundary-candidate depth) for a growth exponent.
- **Discovery profiling suite**: the broader pgtk-sql/PostgreSQL corpus and its
  statement-family partitions, structural and lexical stress fixtures, and
  rejected-input paths. Each member is profiled independently; results are
  never blended into one flamegraph.
- **Perf journal**: `docs/notes/perf.md`, appended per profile/change pair;
  diagnostic result sections read newest-last.

Use **PostgreSQL parser**, not the broader **SQL parser**, when referring to
this grammar.
- **Source-preserving formatting**: formatting a complete, strictly parsed
  SQL document (`formatter::format_sql`) or psql document
  (`pgtk_psql::format::format`) with every comment kept exactly once, in
  source order, at its comment anchor, and all other whitespace regenerated
  with LF line endings. In a psql document only the query buffers that psql
  sends unchanged are formatted; directives, interpolations, send commands
  and COPY data are copied byte for byte. The candidate is reparsed and
  checked before it is returned, and a comment that no layout can keep is an
  error. _Avoid_: lossless formatting, comment splicing.
- **Canonical formatting**: rendering an AST value
  (`formatter::format_tokens_sql`). A value has no source, so it renders with
  upper-case keywords and no comments. Taking the AST out of a parse is the
  lossy step.
