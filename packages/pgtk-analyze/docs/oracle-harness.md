# The Oracle harness

The harness is the first thing built and the measure of every slice after it.
It replays PostgreSQL's regression corpus against a live server, the Oracle,
and against this crate, the Subject, and compares what each says about every
statement. `tests/oracle.rs` is the entry point; `tests/support/` holds the
parts.

## What is compared

For each statement the Oracle is asked through the extended protocol: a Parse
and a Describe, never an Execute. That is the closest a stock server comes to
exposing `parse_analyze`. It answers with either the parameter types and the
result columns (name, type, typmod, source table and column), or the
Diagnostic it raised (SQLSTATE, message, cursor position). The Subject answers
the same question in the same terms. The verdict for a statement is one of:

| Verdict | Meaning |
|---|---|
| Skipped | Not compared: a psql submission that is not server SQL, or the Oracle's session ended before it answered. |
| Unsupported | The Subject cannot analyse it yet. Never a wrong answer. |
| Agree | Both accepted with the same descriptor, or both rejected with the same SQLSTATE, message and position. |
| Known divergence | The answers differ as a pinned known divergence records. |
| Disagree | Anything else. Written to `target/oracle/<file>.txt` with both answers. |

A whole-row reference has a source table and no source column: the wire
protocol sends column 0, which the client reads as none, and the Subject's
answer says the same.

The per-file counts are pinned in `baselines/oracle-postgresql-<major>.json`.
The test fails when a run differs from the pinned counts in either direction,
so an improvement is pinned on purpose with `PG_ANALYZE_UPDATE_BASELINE=1`.
This is the pattern `pgtk-sql` uses for its own differential baseline.

## How the corpus is split

The corpus is the `vendor/postgres` submodule, pinned to the same
PostgreSQL 17.9 commit `pgtk-sql` vendors, so both crates read the same bytes.
The regression files are psql documents. The harness reads what psql sends
to the server: the psql submissions that `pgtk-sql` freezes for its own
differential test (`packages/pgtk-sql/baselines/postgresql-17.9-submissions.json`,
freshtonic/pgtk#10). It mounts the same reader,
`packages/pgtk-sql/tests/support/submissions.rs`, and it reads each file by
its frozen Git blob ID from the object store of the submodule.
`pgtk-psql` derives the submissions (`Rendered::submissions`): psql ends a
query buffer at a `;` outside parentheses and outside a `BEGIN ATOMIC` body
and at a send command, it sends no COPY data and no meta-command, and it
rewrites `\;`, a send command and a variable. `packages/pgtk-sql/docs/differential-baseline.md`
gives the rules and the change from the legacy statement ranges.

A submission that is not server SQL is Skipped as not a statement: an
interpolation of a variable that is not set (its value comes from `\gset`,
`\getenv` or `LASTOID` when psql runs the script), or an unknown
meta-command. An empty query gives the server nothing to parse, so it is not
an item at all. A submission can hold more than one statement (`\;`, or a
variable whose value holds a `;`). A Parse takes one statement, so the
harness splits such a submission: each statement is the shortest run of
tokens up to a `;` that `pgtk-sql` parses as one statement, so a `;` in a
`BEGIN ATOMIC` body does not split it. Each statement is one item. The rest
of a submission that `pgtk-sql` cannot parse is one item, and it is compared
like any other: the server has to give the same syntax error.

Before #10 the harness read the legacy statement ranges that `pgtk-sql`
froze, and rendered each one with `pgtk-psql`. The change to the
submissions moved the pinned totals from 42,902 items to 43,976, and Agree
from 41,727 to 42,516. Most new items are statements that the legacy split
dropped because of a colon in a string. The 125 legacy parse-error items
are now statements, and `pgtk-sql` and the server reject most of them, so
"not a statement" became "parse failed". The new items found one analyzer
gap: `SELECT $1` (from `\bind` in `psql.sql`) describes `$1` as `text`,
because `resolveTargetListUnknowns` coerces the parameter and
`variable_coerce_param_hook` gives it the type. The analyzer now does the
same, so Disagree stays at 0.

#212 added the statements that the harness used to skip: 173 that `pgtk-sql`
cannot parse, 218 in a failed transaction and 32 array slices, which the
frozen submissions read as an unset variable. It also stopped counting the 23
empty queries. The totals moved from 43,976 items to 43,953, Agree from 42,516
to 42,926, and Skipped from 687 to 241. The comparison found 18 more known
divergences: 15 messages of the parser and 3 statements that depend on
`standard_conforming_strings`.

## Order, state and parallelism

Files depend on state left by earlier files, so the schedule matters, and
the run is parallel anyway. The harness does it in two passes. Both run on
this host, with the pinned PostgreSQL release that `pgtk-test-server` builds
from the vendored source (`tests/support/cluster.rs`).

**Snapshots.** The first pass makes an empty cluster with the `oracle`
superuser and the `regression` database, as pg_regress has it. It executes
every file in `parallel_schedule` order on that one server, with a fresh
session per file as pg_regress uses. After each schedule group it stops the
server and copies the whole cluster into a snapshot. No comparison happens;
it is pure execution. The snapshots are in the target directory
(`CARGO_TARGET_TMPDIR`) under a directory named after the vendored
PostgreSQL commit and a format number. A run whose
snapshots are complete skips the pass; `PG_ANALYZE_ORACLE_REBUILD=1` forces
it.

**Replay.** The second pass gives each file a server of its own: it copies
the snapshot before the file's group, starts a server on the copy on the
worker's own port, executes the file's earlier siblings from the same group
on it, then replays the file in a fresh session, asking the Oracle and the
Subject about every statement. When the file is done, the server is stopped
and its cluster removed. That is exactly the state the serial schedule gives
the file, so files can run in any order on a worker pool, and one file can
run alone in seconds with `PG_ANALYZE_ORACLE_FILES`.

**Isolation.** A snapshot is a whole cluster, so it holds the objects the
whole server shares as well: roles, tablespaces, databases, subscriptions,
settings and the cumulative statistics. Because every file has its own
server, no file can see or change what another file does, whatever runs at
the same time. This is true by construction: the workers share no server, no
port and no data directory. Inside one group pg_regress's own rule applies:
files use disjoint names.

These details follow:

- **Catalog reloads.** A statement that may change the catalog marks it
  dirty. The Catalog is reloaded lazily, before the next statement the
  Subject says it wants, on the same connection, so uncommitted DDL is seen
  exactly as the Oracle sees it. A statement the Subject does not want, such
  as a Utility Statement without a query, is still compared, against
  whatever Catalog the session holds, so it costs no reload. The list of
  statement kinds that keep the catalog is in `replay.rs`; anything not
  listed counts as DDL.
- **Known divergences.** `baselines/known-divergences-postgresql-<major>.json`
  pins each statement for which the two answers are known to differ: its file
  and item, its text, both errors and the cause. The file describes each
  cause. A difference that matches no pin is a disagreement, whatever its
  SQLSTATE, and a pin that does not occur fails the run. The report of a
  disagreement ends with the pin that would record it, so that a new known
  divergence is added by hand, with a cause.
  `PG_ANALYZE_UPDATE_BASELINE=1` removes the pins that did not occur, and
  never adds one.

  | Cause | Statements | Reason |
  |---|--:|---|
  | `literal-text` | 738 | The input function of a type rejects the text of a literal. Analysis never checks it (ADR 0002). |
  | `parse-error-message` | 15 | PostgreSQL's grammar has an error of its own, and `pgtk-sql` reports a syntax error. |
  | `rewriter-check` | 10 | The rewriter makes a check that Analysis does not make yet. |
  | `row-level-security` | 9 | The rewriter adds policies that the Catalog does not hold. |
  | `session-setting` | 8 | The error depends on a setting that Settings does not hold. |
  | `parse-analysis-check` | 5 | Parse analysis makes a check that Analysis does not make yet. |
  | `harness-session` | 1 | The server holds a cursor that the harness's Session misses. |
- **Search path.** `current_schemas(false)` is read before every comparison,
  so `SET search_path` and `SET ROLE` need no tracking.
- **The Session.** EXECUTE, FETCH and SHOW of a custom parameter are
  answered from session state, so the harness keeps a `Session` for each
  file it replays. After a statement the server accepted, it folds in the
  Session Effect the Subject reported, so a PREPARE, a DECLARE or a SET
  earlier in the file is there when the EXECUTE, the FETCH or the SHOW
  arrives. A statement the server rejected changes nothing. The end of a
  transaction closes the cursors that are not held; a transaction that ends
  while it is failed closes every cursor, since it rolls everything back. A
  ROLLBACK TO closes the cursors opened after the savepoint.
  A Session holds Catalog handles, so it is rewritten against the new
  Catalog whenever the harness reloads one, and a reconnection empties it.
  A name the Session does not hold answers with an empty Result Descriptor,
  as the server's Describe answers it, so the two agree. A cursor that a
  function opened is in no Session Effect, so before a FETCH or a MOVE the
  harness reads `pg_cursors`, and the Subject analyses the text of each
  cursor that the Session misses. The Session can still miss a cursor whose
  columns come from a table that was dropped, because a Catalog Handle names
  a live relation. The Subject
  then answers with no columns while the server answers with the cursor's,
  which is the `harness-session` cause above.
- **Failed transactions.** PostgreSQL rejects everything after an error inside
  a transaction with `25P02`, until a statement ends the transaction or rolls
  back to a savepoint. The harness probes the session before each statement
  and records a failed transaction in its Session. Only a Session Effect clears
  that state, so an Effect that is missing or wrong is a disagreement. The
  loader cannot query a failed session, so the harness keeps the Catalog it
  has: no answer in that state depends on it.

`COPY` statements are compared but never run: `FROM STDIN` would put the
connection into copy mode, and every other form names a file the server
cannot reach. Statements that end the connection on purpose cause a
reconnect and a catalog reload.

## Session settings

The connection applies what `pg_regress` applies: `lc_messages` and the other
locale settings to `C`, `bytea_output` to `hex`, the `America/Los_Angeles`
time zone, `Postgres, MDY` date style and `postgres_verbose` interval style,
so message text and literal handling match the expected output files.

## Running it

```sh
cargo test --release --test oracle -- --nocapture
```

The first run on a machine builds the server (`pgtk-test-server`). Each
server listens only on a Unix socket, in a socket directory that belongs to
the checkout, with the worker's port in the socket name, so a run uses no TCP
port. A run has at most 32 workers. Each cluster has durability off, because
it is disposable and the copies are I/O bound. `PG_ANALYZE_ORACLE_JOBS` sets
the worker count, default the CPU count. `PG_ANALYZE_ORACLE_FILES=int4,join`
replays only those files and checks only their counts; with
`PG_ANALYZE_UPDATE_BASELINE=1` it re-pins only those entries.

Only one run in a checkout may use the servers at a time: a run stops every
server that an earlier run of the checkout left behind when it starts.

## What is deferred

- The tree-level Oracle, a `nodeToString` extension, is a later workspace
  member (design session Q15 and Q34).
- Oracles for 14, 15 and 16 need only a server of that pinned release
  (`pgtk_test_server::installation_of`) and a baseline file each; the
  harness reads the major from the server's binaries.
