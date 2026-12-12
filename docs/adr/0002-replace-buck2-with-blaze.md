# 2. Replace Buck2 with Blaze

## Status

Proposed, experimental (2026-12-12). Supersedes [ADR 0001](0001-dual-buck2-cargo-build.md) on
the `claude/project-thread-kqu7yn` branch only. Not for merge until Blaze can check pgtk-sql.

## Context

Buck2 gave pgtk hermetic builds and a remote cache, but it costs a lot to maintain: a BUCK file per
crate that must match its `Cargo.toml`, 282 MB of vendored third-party sources from reindeer,
fixups, a custom build-script rule for recursa-codegen, and two CI jobs. Buck2 is also the slowest
of the tools measured for the edit loop that matters, an edit to pgtk-sql (about 4 minutes,
against about 1 minute with Cargo).

[Blaze](https://ix.dev/blaze) is a Rust compiler and build tool that reads the Cargo workspace
directly and promises rebuilds that scale with the size of an edit.

## Decision

- Remove Buck2: the BUCK files, `.buckconfig`, `.buckroot`, `toolchains/`, `platforms/`,
  `tools/buck2*`, `tools/rust/`, `third-party/`, `reindeer.toml`, `scripts/update-third-party`,
  the `buck2` and `third-party` CI jobs, and the `buck_build` cfg.
- Cargo stays the build of record (crates.io, rust-analyzer, CI).
- Blaze is evaluated as the fast incremental checker for the edit loop. `scripts/bench-builds`
  compares it with Cargo (and with Buck2 on a checkout from before this change).

## Consequences

- There is no vendored third-party tree or reindeer step: a dependency change is a `Cargo.lock`
  change only.
- Builds are no longer hermetic or remotely cached. The BuildBuddy secret is unused.
- Today Blaze cannot check pgtk-sql, pgtk-psql or pgtk-proto. `docs/notes/blaze-vs-buck2.md` lists
  why, and what would need to change in Blaze or recursa.
