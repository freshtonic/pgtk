#!/usr/bin/env bash
# Builds the pinned PostgreSQL release of one target version far enough that
# pgtk-oracle can link its parser. Idempotent: safe to re-run.
#
# Usage: build-pg.sh [FEATURE [TREE]]
#
# With PGTK_PG_INSTALL=1 it also installs the server (see the end of the
# script).
#
#   FEATURE  a version feature from pgtk-oracle/pins.tsv (default: pg19).
#   TREE     the directory for the source tree and the build. The default
#            is the shared cache (ADR 0012): <cache>/<ref>-<commit>, where
#            <cache> is $PG_SQL_POSTGRES_CACHE, else
#            ${XDG_CACHE_HOME:-~/.cache}/pgtk-sql/postgres. Both oracle build
#            scripts use this default, so every checkout and worktree on the
#            machine builds each pinned release once.
#
# The pinned commit comes from pgtk-oracle/pins.tsv. The script extracts that
# commit from the object store of the `vendor/postgres` Git submodule with
# `git archive`, then configures and builds it in TREE. The submodule
# checkout does not change. The file TREE/pgtk-oracle-source-commit records the
# commit of the tree. The default tree name carries the commit, so a moved
# pin gets a new tree beside the old one; a TREE given by hand that holds
# another commit is removed and built again, because PostgreSQL is configured
# without dependency tracking. A lock file beside the tree serialises builds
# of the same tree from several checkouts.
set -euo pipefail

# PostgreSQL's makefiles interpret PROFILE as compiler profiling flags. Cargo
# exports PROFILE=debug/release to build scripts, so do not leak it into make.
unset PROFILE

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
PG_REPO="$REPO_ROOT/vendor/postgres"
PINS="$SCRIPT_DIR/../pins.tsv"

feature="${1:-pg19}"
pin="$(awk -F'\t' -v feature="$feature" '$1 == feature { print $2 "\t" $3 }' "$PINS")"
if [ -z "$pin" ]; then
  echo "No pin for the version feature '$feature' in $PINS" >&2
  exit 1
fi
ref="${pin%%$'\t'*}"
commit="${pin#*$'\t'}"
cache="${PG_SQL_POSTGRES_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/pgtk-sql/postgres}"
PG_TREE="${2:-$cache/$ref-$commit}"
STAMP="$PG_TREE/pgtk-oracle-source-commit"

if [ ! -e "$PG_REPO/.git" ]; then
  echo "PostgreSQL repository not found at $PG_REPO" >&2
  echo "Initialize the submodule: git submodule update --init vendor/postgres" >&2
  exit 1
fi

echo "PostgreSQL $ref ($commit) for $feature, tree $PG_TREE"

# One build of a tree at a time, across checkouts. The lock is held by file
# descriptor 9 for the rest of the script; perl takes it because macOS has no
# flock(1).
mkdir -p "$(dirname "$PG_TREE")"
exec 9>"$PG_TREE.lock"
if ! perl -e 'use Fcntl ":flock"; open(my $fh, ">&=", 9) or die; exit(flock($fh, LOCK_EX | LOCK_NB) ? 0 : 1)'; then
  echo "Another build of $PG_TREE is running; waiting for it."
  perl -e 'use Fcntl ":flock"; open(my $fh, ">&=", 9) or die; flock($fh, LOCK_EX) or die'
fi

if [ -e "$PG_TREE" ] && [ "$(cat "$STAMP" 2>/dev/null || true)" != "$commit" ]; then
  echo "The tree is not from $commit. Removing it."
  rm -rf "$PG_TREE"
fi

# The configure options. The installed binaries find their shared libraries
# at the configured prefix, so the prefix must be TREE/install. libxml makes
# the server the same as the stock PostgreSQL packages, which the
# pgtk-analyze oracle baseline was pinned against. TREE/pgtk-configure-options
# records the options of the tree; a tree configured with other options (an
# older tree, or a tree that was moved) is built again.
PREFIX="$PG_TREE/install"
CONFIGURE_OPTIONS=(--prefix="$PREFIX" --with-libxml --without-icu --without-zlib --without-readline)
# OpenSSL, when pkg-config finds it: the pgtk-proto tests of TLS and of SCRAM-SHA-256-PLUS need a
# server with SSL. A tree built without it serves no TLS, and only those tests fail.
if pkg-config --exists openssl 2>/dev/null; then
  CONFIGURE_OPTIONS+=(--with-ssl=openssl)
  CONFIGURE_OPTIONS+=(--with-includes="$(pkg-config --variable=includedir openssl)")
  CONFIGURE_OPTIONS+=(--with-libraries="$(pkg-config --variable=libdir openssl)")
fi
OPTIONS_STAMP="$PG_TREE/pgtk-configure-options"
if [ -f "$PG_TREE/src/Makefile.global" ] \
  && [ "$(cat "$OPTIONS_STAMP" 2>/dev/null || true)" != "${CONFIGURE_OPTIONS[*]}" ]; then
  echo "The tree is not configured with ${CONFIGURE_OPTIONS[*]}. Removing it."
  rm -rf "$PG_TREE"
fi

if [ ! -e "$STAMP" ]; then
  if ! git -C "$PG_REPO" cat-file -e "$commit^{commit}" 2>/dev/null; then
    echo "The commit $commit ($ref) is not in $PG_REPO." >&2
    echo "Fetch it: git -C vendor/postgres fetch origin $commit" >&2
    exit 1
  fi
  echo "Extracting $ref..."
  partial="$PG_TREE.partial"
  rm -rf "$partial"
  mkdir -p "$partial"
  git -C "$PG_REPO" archive --format=tar "$commit" | tar -x -C "$partial"
  echo "$commit" > "$partial/pgtk-oracle-source-commit"
  mv "$partial" "$PG_TREE"
fi

if [ ! -f "$PG_TREE/src/Makefile.global" ]; then
  echo "Configuring..."
  ( cd "$PG_TREE" && ./configure "${CONFIGURE_OPTIONS[@]}" )
  echo "${CONFIGURE_OPTIONS[*]}" > "$OPTIONS_STAMP"
fi

# PostgreSQL links its generated headers into src/include with absolute
# paths and guards the links with `header-stamp` files, so a tree that was
# moved (into the cache, or by PG_SQL_POSTGRES_CACHE) holds dangling links
# that make reports as up to date. Remove the dangling links and, always, the
# stamps: make then links the headers again, which costs a few `ln -s`.
find "$PG_TREE" -type l ! -exec test -e {} \; -delete
find "$PG_TREE/src/include" -name header-stamp -delete

echo "Building (this is slow the first time)..."
make -C "$PG_TREE" -j"$(getconf _NPROCESSORS_ONLN)" all

echo "Done. Generated sources and static libs are in $PG_TREE."

# With PGTK_PG_INSTALL=1, also install the server into TREE/install, so tests
# can run it (pgtk-test-server). The last line names the bin directory.
#
# It installs a tree once. A second install would write the binaries again
# while another process runs a server from them, and for a moment that process
# would find a file that it cannot execute. The stamp is in the install
# directory, so it goes away with the tree when the tree is built again.
if [ -n "${PGTK_PG_INSTALL:-}" ]; then
  INSTALL_STAMP="$PREFIX/pgtk-installed"
  if [ ! -e "$INSTALL_STAMP" ]; then
    echo "Installing into $PREFIX..."
    make -C "$PG_TREE" -s -j"$(getconf _NPROCESSORS_ONLN)" install >/dev/null
    touch "$INSTALL_STAMP"
  fi
  echo "PGTK_PG_BIN=$PREFIX/bin"
fi
