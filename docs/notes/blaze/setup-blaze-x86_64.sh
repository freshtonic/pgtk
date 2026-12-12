#!/usr/bin/env bash
# Builds the Blaze used in docs/notes/blaze-vs-buck2.md on Linux x86-64, where no current Blaze
# release ships (2026-12-12: v0.20261122.0 is the newest release with an x86-64 Linux build, and it
# ships without the toolchain shelf it needs). Steps:
#   1. clone Blaze at v0.20261122.0 and apply blaze-v0.20261122.0.patch (x86-64 std cfg, a toolchain
#      pin cut on this machine, sandbox fixes recursa-codegen needs, larger build-script limits);
#   2. cut the toolchain shelf into ~/.blaze/v2/toolchain;
#   3. build blaze with cargo (that release still builds with the pinned nightly) into ~/.blaze/bin;
#   4. precompile pgtk's proc macros and build scripts to wasm, which that Blaze cannot compile itself.
# Usage: setup-blaze-x86_64.sh <pgtk checkout> [work dir]
set -euo pipefail
pgtk="$(cd "$1" && pwd)"; work="${2:-$HOME/blaze-work}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
tc=nightly-2026-10-27
mkdir -p "$work"
[ -d "$work/blaze" ] || git clone -q --depth 1 --branch v0.20261122.0 https://github.com/indexable-inc/blaze "$work/blaze"
cd "$work/blaze"
git apply --check "$here/blaze-v0.20261122.0.patch" 2>/dev/null && git apply "$here/blaze-v0.20261122.0.patch"
rustup toolchain install "$tc" --profile minimal -c rust-src -t wasm32-wasip1
export CARGO_INCREMENTAL=0
cargo +"$tc" build --locked --release -j 3 -p scripts --bin toolchain_cut --bin proc_macro_modules
cargo +"$tc" fetch --locked >/dev/null; (cd library && cargo +"$tc" fetch --locked >/dev/null)
reg=$(ls -d "$HOME"/.cargo/registry/cache/index.crates.io-* | head -1)
./target/release/toolchain_cut "{\"tree\": \"$PWD\", \"targets\": [\"x86_64-unknown-linux-gnu\"], \"registry\": \"$reg\", \"shelf\": \"$HOME/.blaze/v2/toolchain\", \"macro_side\": true}"
cargo +"$tc" build --locked --release -j 3 -p blaze-cli
mkdir -p "$HOME/.blaze/bin" && cp target/release/blaze "$HOME/.blaze/bin/blaze"

# The proc macros of pgtk's graph, with the features cargo unifies for them.
(cd "$pgtk" && cargo metadata --format-version 1 --locked) | python3 -I -c '
import json,sys
m=json.load(sys.stdin)
pm={p["id"]:p for p in m["packages"] if any("proc-macro" in t["kind"] for t in p["targets"])}
print(json.dumps([{"name":pm[n["id"]]["name"],"version":pm[n["id"]]["version"],"features":sorted(n["features"])} for n in m["resolve"]["nodes"] if n["id"] in pm]))' > "$work/pm-crates.json"
PMM_ALLOW_DRIFT=1 ./target/release/proc_macro_modules "{\"checkout\": \"$pgtk\", \"store\": \"$HOME/.blaze/v2\", \"work\": \"$work/pm\", \"tree\": \".\", \"crates\": $(cat "$work/pm-crates.json"), \"unsandboxed_build_scripts\": true}"

# The build scripts: blaze names each one it lacks (name, version, features) in its first check.
"$HOME/.blaze/bin/blaze" check "$pgtk" > "$work/first-check.log" 2>&1 || true
python3 -I -c '
import json,re,sys
s=open(sys.argv[1]).read()
bs=sorted(set(re.findall(r"asked for the identity lines `name ([^`]+)` `version ([^`]+)` `features ([^`]*)`",s)))
print(json.dumps([{"name":a,"version":b,"features":[f for f in c.split(",") if f]} for a,b,c in bs]))' "$work/first-check.log" > "$work/bs-crates.json"
PMM_ALLOW_DRIFT=1 ./target/release/proc_macro_modules "{\"build_scripts\": {\"checkout\": \"$pgtk\", \"store\": \"$HOME/.blaze/v2\", \"work\": \"$work/bs\", \"tree\": \".\", \"crates\": $(cat "$work/bs-crates.json"), \"unsandboxed_build_scripts\": true}}"
# blaze keeps the answers of the first check, which saw no modules: start its store afresh.
rm -rf "$HOME/.blaze/v2/store"
echo "blaze is in ~/.blaze/bin; run: blaze check $pgtk"
