# Development

pgtk builds with Cargo. On this branch Buck2 is removed and [Blaze](https://ix.dev/blaze) is being
evaluated as the fast incremental checker; see `docs/adr/0002-replace-buck2-with-blaze.md` and
`docs/notes/blaze-vs-buck2.md`.

## Prerequisites

- **Rust**: install [rustup](https://rustup.rs). rustup reads `rust-toolchain.toml` and installs
  the pinned toolchain when you first run `cargo`.
- **Blaze** (optional): `curl -fsSL https://ix.dev/blaze | sh`, then `blaze check` and
  `blaze test` from the repository root. See [Blaze](#blaze).
- **PostgreSQL build tools**: `make`, `bison`, `flex`, `perl` and libxml2 (on Debian and Ubuntu,
  `libxml2-dev`). The tests build the pinned PostgreSQL releases (see
  [The PostgreSQL builds](#the-postgresql-builds)). They do not need a PostgreSQL server or
  Docker.
- **jq**: the gate scripts need it.

## Get the source

The tests read the PostgreSQL sources from the `vendor/postgres` submodule. They read some frozen
files by Git blob ID, so the submodule needs its full history.

```sh
git clone --recurse-submodules git@github.com:freshtonic/pgtk.git
cd pgtk
packages/pgtk-sql/scripts/fetch-postgres-pins
```

`fetch-postgres-pins` gets the pinned PostgreSQL release of each Target Version
(`packages/pgtk-oracle/pins.tsv`) into the object store of the submodule. Run it again when
`pins.tsv` changes.

If you cloned without `--recurse-submodules`, run `git submodule update --init` first.

## Cargo

Run these commands from the repository root.

```sh
cargo build --workspace
cargo test --workspace
```

`cargo test --workspace` runs every test of the repository for the default Target Version
(pg19):

- The tests against the oracles (`differential`, `accepted_legacy_gaps`, `arbitrary_roundtrip`,
  `psql_oracle`).
- The pgtk-catalog tests of all features, and the live loader tests against PostgreSQL 14, 15,
  16, 17, 18 and 19.

The tests of the PostgreSQL 17.9 regression corpus artefacts (`pgtk-psql/tests/submissions.rs`
and the pgtk-analyze oracle harness, which replays the corpus against PostgreSQL 17) need the
`pg17` feature. They run in the `pg17` build of the release gate, not in the default build.

The `pgtk-test-features` member turns on the features that these tests need. Cargo unifies the
features of a package across the packages of one build, so only a workspace build gets them.

The first run on a machine is slow:

- The pgtk-sql and pgtk-psql build scripts generate the grammar with recursa-codegen.
- The tests build PostgreSQL 14, 15, 16 and 17 (about one minute each). See
  [The PostgreSQL builds](#the-postgresql-builds).
- The oracle harness builds its snapshots (about one minute).

Later runs are incremental. The oracle harness takes about 5 minutes in a debug build. The other
tests take less than a minute.

### One crate

`cargo test -p <crate>` uses the features of that crate only, so it skips the tests that a
feature gates. Give the features yourself:

| Crate | Command for all its tests |
| --- | --- |
| pgtk-sql | `cargo test -p pgtk-sql --features arbitrary,postgres-oracle` |
| pgtk-psql | `cargo test -p pgtk-psql --features psql-oracle` |
| pgtk-catalog | `cargo test -p pgtk-catalog --all-features` |
| pgtk-analyze | `cargo test -p pgtk-analyze` |

To run one test target, add `--test <name>`, for example
`cargo test -p pgtk-sql --test embedded`.

### Other Target Versions

The version features (`pg14`, `pg15`, `pg16`, `pg17`, `pg18`, `pg19`) are mutually
exclusive. `pg19-beta` is an alias of `pg19`, kept from before PostgreSQL 19.0. To build
another version, turn off the default features:

```sh
cargo test -p pgtk-sql --no-default-features --features pg16
```

### Gate scripts

The gate scripts run a full configuration. They find their crate directory themselves, so you can
start them from any directory.

| Script | What it proves |
| --- | --- |
| `packages/pgtk-sql/scripts/merge-gate` | pg19, the default, with `spans`, `arbitrary` and both oracles, and the `Arbitrary` round trip with 100,000 statements. Run it before a merge. |
| `packages/pgtk-sql/scripts/release-gate [pgN...]` | Each Target Version (all six if you give none), and the `Arbitrary` round trip with 1,000,000 statements for each version. Run it before a release, and for the oldest affected version when you change a version gate. |
| `packages/pgtk-analyze/scripts/gate-versions [pgN...]` | clippy and the tests of pgtk-analyze for each Grammar Version. |

The CI workflow `Release gate` (`.github/workflows/release-gate.yml`) runs `release-gate` and
`gate-versions` for each version, one job for each script and version. It does not run on each
pull request. Start it from the Actions tab before a release
(`gh workflow run release-gate.yml --ref <branch>`). It also runs on a pull request that changes
a gate script.

In `packages/pgtk-sql`, `cargo loop` runs the merge gate configuration of pgtk-sql. Use it as the
edit loop:

```sh
cd packages/pgtk-sql
cargo loop --test embedded
```

### Tests against a PostgreSQL server

The live tests start their own servers with `pgtk-test-server`. Each server listens only on a Unix
socket in a directory of its own, so the tests run in parallel and use no TCP port.

- **pgtk-catalog loader** (`tests/loader_live.rs`): one server of each supported release for the
  test process. Each test makes its own database on each server.
- **pgtk-analyze oracle** (`tests/oracle.rs`): one server for each corpus file that it replays.
  `packages/pgtk-analyze/docs/oracle-harness.md` describes the design and the variables, for
  example `PG_ANALYZE_ORACLE_FILES=int4,join` to replay only some files. The harness is faster in a
  release build:

  ```sh
  cargo test -p pgtk-analyze --release --test oracle
  ```

### Formatting and lints

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps
```

Every package must pass all three. The CI job `Cargo fmt and clippy` runs these commands.
recursa-codegen allows the lints that fire only on the code that it generates. A lint that fires
on an AST type that you declare, such as `clippy::large_enum_variant`, is yours: fix it, or allow
it on that type. recursa copies the attribute to the generated type.

## Blaze

[Blaze](https://ix.dev/blaze) is a Rust compiler and build tool that reads the Cargo workspace
directly: there is no BUCK file, no vendored third-party tree and no generated build graph to keep
in step with `Cargo.toml`. Run it from the repository root:

```sh
blaze check      # type-check and lint the items an edit touched
blaze test       # rerun the tests an edit affects
```

Blaze is under evaluation. `docs/notes/blaze-vs-buck2.md` records what it can build today and
how its rebuild times compare with Buck2 and Cargo. `scripts/bench-builds` reruns that comparison.

## Change a dependency

Only `cargo` changes `Cargo.lock`. Change a dependency with `cargo update -w` or `cargo add`,
then `cargo build`. Nothing is vendored.

## The PostgreSQL builds

`packages/pgtk-oracle/scripts/build-pg.sh` builds a pinned PostgreSQL release from the
`vendor/postgres` object store. It builds each release once for each machine:

- `pgtk-oracle` links the raw parser of the pinned release, and `pgtk-psql-oracle` links its psql
  lexer.
- `pgtk-test-server` installs the server of a pinned release, and starts servers of it for the
  live tests.

The builds go in `${XDG_CACHE_HOME:-~/.cache}/pgtk-sql/postgres`. To use another directory, set
`PG_SQL_POSTGRES_CACHE`. A build that has other configure options, for example a build that was
moved, is made again.

If a build fails, run the script directly to see the full output:
`packages/pgtk-oracle/scripts/build-pg.sh pg19`.

## llms.txt

`llms.txt` at the root of the repository is an index of pgtk for LLMs (https://llmstxt.org). It is
written by hand. When you add, move or delete a crate, a public entry point, a feature, an ADR or
a document that it names, change `llms.txt` too. `scripts/check-llms-txt` checks that each link to
a file of the repository points to a file that exists. CI runs it.
