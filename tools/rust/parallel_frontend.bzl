"""The parallel rustc front end for the generated grammar crates (pgtk issue #177).

`-Z threads=N` runs type and borrow checking of a crate on N threads. On the pgtk-sql grammar,
4 threads take a Buck2 build from 94 s to 61 s at about the same memory
(packages/pgtk-sql/docs/notes/build-times.md, 2026-12-20). The flag is unstable, so the pinned
stable toolchain needs RUSTC_BOOTSTRAP=1 to accept it; only the targets that use these values get
either.

tools/buck2 writes `[pgtk] rustc_threads` from PGTK_BUCK2_RUSTC_THREADS (default 4). A value of 1
turns the flag off.
"""

_THREADS = int(read_root_config("pgtk", "rustc_threads", "1"))

# The rustc_flags of a grammar crate.
GRAMMAR_RUSTC_FLAGS = ["-Zthreads={}".format(_THREADS)] if _THREADS > 1 else []

# The extra env of a grammar crate's rust_library.
GRAMMAR_RUSTC_ENV = {"RUSTC_BOOTSTRAP": "1"} if _THREADS > 1 else {}
