# Blaze vs Buck2 for pgtk builds (2026-12-12)

The question: would [Blaze](https://ix.dev/blaze) make pgtk's incremental builds much faster than
Buck2? The short answer is **not measurable yet**. Blaze cannot check pgtk-sql today, and pgtk-sql
is the crate whose rebuilds are slow. The Buck2 and Cargo numbers below are the baseline to measure
Blaze against once it can.

## Machine and method

- Cloud container: 4 cores, 15 GB of RAM, Linux x86-64, rustc 1.99.0. Every tool ran with 2 jobs
  (`-j 2` / `--workers 2`), because a compile of pgtk-sql needs more than 6 GB.
- `scripts/bench-builds <tool> <checkout>` times a cold build, a no-op rebuild, and rebuilds after
  appending a small private function to one file. Each crate is edited twice, and the second edit
  shows the steady state an edit loop sees.
  - pgtk-sql: `packages/pgtk-sql/src/ident.rs`
  - pgtk-analyze: `packages/pgtk-analyze/src/analyzer.rs`
  - pgtk-proto: `packages/pgtk-proto/src/lib.rs`
- Buck2 ran `tools/buck2 build //...` on main at c33ab3ab (buck2 2026-10-01, no remote cache). That
  builds every BUCK target, tests included.
- Cargo ran on the crates that had BUCK files (`-p pgtk-sql -p pgtk-analyze -p pgtk-catalog
  -p pgtk-psql -p pgtk-proto -p pgtk-proto-fsm`), as a dev build (`cargo build`) and as a check
  (`cargo check`). `blaze check` is a check, so `cargo check` is its fair comparison.
- Each number is one run, in seconds.

## Results

| Scenario | Buck2 build | Cargo build | Cargo check | Blaze check |
|---|---:|---:|---:|---|
| Cold | 543.5 | 396.5 | 330.1 | not possible (see below) |
| No-op | 0.23 | 0.27 | 0.23 | |
| Edit in pgtk-sql | 243.8 | 68.9 | 59.6 | |
| Second edit in pgtk-sql | 244.8 | 71.9 | 59.0 | |
| Edit in pgtk-analyze | 2.70 | 2.10 | 0.69 | |
| Second edit in pgtk-analyze | 2.41 | 2.03 | 0.52 | |
| Edit in pgtk-proto | 11.45 | 1.79 | 1.53 | |
| Second edit in pgtk-proto | 11.09 | 1.80 | 1.38 | |

What the numbers say:

- **pgtk-sql dominates.** Any edit to it reruns the build script, because recursa-codegen reads the
  whole crate source to generate the grammar. Then the large generated crate compiles again. Buck2
  takes about 4 minutes for this, and Cargo takes about 1 minute. Buck2 compiles the crate several
  times (metadata, rlib, check and the test targets), and it runs the build script through
  `first_party_build_script`.
- **Edits elsewhere are already fast** with Cargo: about 2 s for a build and under 2 s for a check.
  Blaze's gain could only show up in the pgtk-sql loop, or in the pgtk-proto Buck2 case (11 s).
- **Dropping Buck2 already makes the pgtk-sql loop 3.5 times faster** (244 s down to 69 s with
  `cargo build`, 59 s with `cargo check`), before Blaze is involved.

## Why there is no Blaze column yet

The Blaze used was v0.20261122.0, built from source with
[blaze-v0.20261122.0.patch](blaze/blaze-v0.20261122.0.patch) by
[setup-blaze-x86_64.sh](blaze/setup-blaze-x86_64.sh). Each of these steps had to be worked around:

1. **No current x86-64 Linux release.** v0.20261127.0 through v0.20261208.0 ship macOS and Linux
   ARM64 only. v0.20261122.0 is the newest release with an x86-64 Linux build. Its archive has no
   toolchain shelf, and its binary refuses to start without one. `bootstrap.sh` at main
   (eabf86c2) fails in stage 1 (`unsupported const initializer expression`), and with gcc it fails
   on `-Werror`. Its C bootstrap compiler used 14 GB and was killed for lack of memory.
   - Fix: cut the shelf with the tree's `toolchain_cut`, pin it, and build blaze with cargo at
     that tag. Add the `x86_64-unknown-linux-gnu` row to std's build-script cfg table.
2. **Blaze does not compile proc macros or build scripts itself yet.** Its own
   `proc_macro_modules` tool precompiles them to wasm with rustc (decision D52). All 21 proc
   macros and 34 build scripts built. The tool's lock check refused pgtk-sql's script over a
   regex patch version, so it was relaxed with `PMM_ALLOW_DRIFT`.
3. **The pgtk-sql build script ran out of fuel** in Blaze's wasm sandbox. Fix: raise the limits.
4. **recursa-codegen calls `std::process::id()`**, which panics in the sandbox. Fix: return 1.
5. **recursa-codegen publishes a generation by renaming a directory in `OUT_DIR`.** The sandbox
   returned `ENOTSUP`. Fix: implement directory rename in the sandbox.
6. **Not fixed: recursa's proc macros read `OUT_DIR`.** `recursa::grammar` and `ast_node` load
   the generated grammar from `OUT_DIR` at expansion time. Blaze refuses that read ("which cargo
   sets for the crate and this build does not know", blaze-scope crate_env.rs). This is the
   design recursa is built on, so every crate that uses recursa (pgtk-sql, pgtk-psql,
   pgtk-proto's grammars) fails to check: 1,717 macro errors.
7. **Not fixed: C build scripts.** ring, aws-lc-sys, zstd-sys and alloca spawn `cc`, and Blaze
   has no native build-script sandbox yet. So rustls, and with it pgtk-proto, cannot be checked.

With those gaps, `blaze check` finishes in about 60 s, but it checks only part of the workspace
("could not check 5,736 items"). Timing it would not mean anything.

## What would let the experiment finish

- Blaze passes a crate's build-script `OUT_DIR` (with its files readable) to proc-macro
  expansion. Or recursa stops reading `OUT_DIR` from its macros, for example with an `include!`
  of the generated file that the macro emits.
- Blaze ships x86-64 Linux releases again with their toolchain shelf, or the measurement runs on
  macOS arm64 or Linux ARM64, where current releases exist.
- recursa-codegen avoids `std::process::id()` and directory renames, or newer Blaze supports
  them. Both are small changes in recursa if they are wanted.
- A Blaze with a native build-script sandbox (C compilers), for pgtk-proto.

Rerun the comparison with `scripts/bench-builds blaze <checkout>`.
