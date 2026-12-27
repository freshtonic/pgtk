// The README examples need a grammar of PostgreSQL 16 or later and the `spans` feature, so other
// builds do not run them as doctests. The rendered documentation always includes the README.
#![cfg_attr(
    any(not(doctest), all(feature = "since-pg16", feature = "spans")),
    doc = include_str!("../README.md")
)]

// The generated grammar (the `ast` and `tokens` modules, `ident`, the lexer and the parse
// entry points) lives in pgtk-sql-grammar, so an edit to the modules below does not rerun
// recursa-codegen or recompile it (issue #177). pgtk-sql re-exports all of it, so every path
// stays `pgtk_sql::...`.
#[doc(inline)]
pub use pgtk_sql_grammar::*;

pub mod bench_data;
#[cfg(feature = "spans")]
pub mod document;
pub mod explanation;
#[cfg(feature = "spans")]
pub mod fingerprint;
pub mod formatter;
pub mod minimum_version;
pub mod rejection;
mod target_version;

#[cfg(feature = "spans")]
pub use document::{SqlDocument, SqlParseError, SqlRejection};
#[cfg(feature = "spans")]
pub use fingerprint::Fingerprint;
pub use minimum_version::{MinimumVersion, VersionRequirement};
pub use rejection::{PostgresError, Rejection};
pub use target_version::TargetVersion;

// The constants are defined here and not in `target_version`, because the
// grammar generator cannot resolve a `pub use` of a constant (RCA2012).
/// The target version of this build, selected by the Cargo version feature.
///
/// ```
/// // With the default features, pgtk-sql targets PostgreSQL 19.
/// # #[cfg(feature = "pg19")] {
/// assert_eq!(pgtk_sql::TARGET_VERSION.major(), 19);
/// # }
/// ```
#[cfg(feature = "pg14")]
pub const TARGET_VERSION: TargetVersion = TargetVersion::Pg14;
/// The target version of this build, selected by the Cargo version feature.
#[cfg(feature = "pg15")]
pub const TARGET_VERSION: TargetVersion = TargetVersion::Pg15;
/// The target version of this build, selected by the Cargo version feature.
#[cfg(feature = "pg16")]
pub const TARGET_VERSION: TargetVersion = TargetVersion::Pg16;
/// The target version of this build, selected by the Cargo version feature.
#[cfg(feature = "pg17")]
pub const TARGET_VERSION: TargetVersion = TargetVersion::Pg17;
/// The target version of this build, selected by the Cargo version feature.
#[cfg(feature = "pg18")]
pub const TARGET_VERSION: TargetVersion = TargetVersion::Pg18;
/// The target version of this build, selected by the Cargo version feature.
#[cfg(feature = "pg19")]
pub const TARGET_VERSION: TargetVersion = TargetVersion::Pg19;

// A backstop for the build-script check (`build-support/target_version.rs`),
// which stops an incorrect feature set before the grammar is generated.
const _: () = assert!(
    cfg!(feature = "pg14") as u8
        + cfg!(feature = "pg15") as u8
        + cfg!(feature = "pg16") as u8
        + cfg!(feature = "pg17") as u8
        + cfg!(feature = "pg18") as u8
        + cfg!(feature = "pg19") as u8
        == 1,
    "pgtk-sql: enable exactly one version feature (pg14, pg15, pg16, pg17, pg18, pg19); \
     with Cargo feature unification, use `default-features = false` on pgtk-sql"
);
