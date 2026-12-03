//! The fixtures: a stock catalog of each supported PostgreSQL version,
//! embedded in the crate.
//!
//! A test that needs a realistic catalog does not need a server. It calls
//! [`pg17`], for example, and gets the catalog of a stock PostgreSQL 17
//! database. A catalog holds every built-in type of its version, every system
//! relation, and the functions, operators, and casts of `pg_catalog`.
//!
//! `cargo xtask fixture <postgres-url>` writes the embedded file of the
//! version of the server, such as `fixtures/pg18.json.zst`. The file holds
//! the JSON of the catalog, compressed with zstd. The crate decompresses it
//! with `ruzstd`, which is pure Rust, so the feature builds for
//! `wasm32-unknown-unknown` with no C compiler. The database is the
//! `postgres` database of a new cluster that `initdb --locale=C -E UTF8`
//! made, as `pgtk-test-server` makes it.

use std::io::Read;

use crate::catalog::Catalog;

/// Decompress and read one embedded fixture file.
///
/// # Panics
///
/// This panics when the embedded bytes are corrupt. The bytes ship with the
/// crate, so a panic means a damaged build, not a mistake of the caller.
fn read(bytes: &[u8]) -> Catalog {
    let mut input = bytes;
    let mut decoder = ruzstd::decoding::StreamingDecoder::new(&mut input)
        .expect("the embedded fixture has a zstd frame header");
    let mut json = Vec::new();
    decoder
        .read_to_end(&mut json)
        .expect("the embedded fixture decompresses");
    serde_json::from_slice(&json).expect("the embedded fixture holds a catalog")
}

/// The catalog of a stock PostgreSQL 14 database.
///
/// Each call builds a new catalog, so a caller that needs the catalog more
/// than once keeps the value.
///
/// # Panics
///
/// This panics when the embedded bytes are corrupt, as [`pg17`] does.
///
/// # Example
///
/// ```
/// let catalog = pgtk_catalog::fixture::pg14();
/// assert_eq!(catalog.metadata().server_version.major, 14);
/// ```
pub fn pg14() -> Catalog {
    read(include_bytes!("../fixtures/pg14.json.zst"))
}

/// The catalog of a stock PostgreSQL 15 database.
///
/// Each call builds a new catalog, so a caller that needs the catalog more
/// than once keeps the value.
///
/// # Panics
///
/// This panics when the embedded bytes are corrupt, as [`pg17`] does.
///
/// # Example
///
/// ```
/// let catalog = pgtk_catalog::fixture::pg15();
/// assert_eq!(catalog.metadata().server_version.major, 15);
/// ```
pub fn pg15() -> Catalog {
    read(include_bytes!("../fixtures/pg15.json.zst"))
}

/// The catalog of a stock PostgreSQL 16 database.
///
/// Each call builds a new catalog, so a caller that needs the catalog more
/// than once keeps the value.
///
/// # Panics
///
/// This panics when the embedded bytes are corrupt, as [`pg17`] does.
///
/// # Example
///
/// ```
/// let catalog = pgtk_catalog::fixture::pg16();
/// assert_eq!(catalog.metadata().server_version.major, 16);
/// ```
pub fn pg16() -> Catalog {
    read(include_bytes!("../fixtures/pg16.json.zst"))
}

/// The catalog of a stock PostgreSQL 17 database.
///
/// The call decompresses the embedded bytes and reads the JSON. Each call
/// builds a new catalog, so a caller that needs the catalog more than once
/// keeps the value.
///
/// # Panics
///
/// This panics when the embedded bytes are corrupt. The bytes ship with the
/// crate, so a panic means a damaged build, not a mistake of the caller.
///
/// # Example
///
/// ```
/// let catalog = pgtk_catalog::fixture::pg17();
/// assert_eq!(catalog.metadata().server_version.major, 17);
/// ```
pub fn pg17() -> Catalog {
    read(include_bytes!("../fixtures/pg17.json.zst"))
}

/// The catalog of a stock PostgreSQL 18 database.
///
/// Each call builds a new catalog, so a caller that needs the catalog more
/// than once keeps the value.
///
/// # Panics
///
/// This panics when the embedded bytes are corrupt, as [`pg17`] does.
///
/// # Example
///
/// ```
/// let catalog = pgtk_catalog::fixture::pg18();
/// assert_eq!(catalog.metadata().server_version.major, 18);
/// ```
pub fn pg18() -> Catalog {
    read(include_bytes!("../fixtures/pg18.json.zst"))
}

/// The catalog of a stock PostgreSQL 19 database.
///
/// Each call builds a new catalog, so a caller that needs the catalog more
/// than once keeps the value.
///
/// # Panics
///
/// This panics when the embedded bytes are corrupt, as [`pg17`] does.
///
/// # Example
///
/// ```
/// let catalog = pgtk_catalog::fixture::pg19();
/// assert_eq!(catalog.metadata().server_version.major, 19);
/// ```
pub fn pg19() -> Catalog {
    read(include_bytes!("../fixtures/pg19.json.zst"))
}

/// The catalog of a stock PostgreSQL 19 database, under its name from before
/// 19.0. It is [`pg19`], and it needs the `pg19-beta` alias feature.
#[cfg(feature = "pg19-beta")]
#[deprecated(note = "use `fixture::pg19`")]
pub fn pg19_beta() -> Catalog {
    pg19()
}
