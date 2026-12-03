// The README examples need a grammar of PostgreSQL 16 or later and the `spans` feature, so other
// builds do not run them as doctests. The rendered documentation always includes the README.
#![cfg_attr(
    any(not(doctest), all(feature = "since-pg16", feature = "spans")),
    doc = include_str!("../README.md")
)]

// Keep the optional sampling recipe aligned with the facade capability.
#[cfg(feature = "arbitrary")]
recursa::grammar! {
    module = crate,
    arena_ast,
    flat,
    // One name for each target version, in release order, mapped to the
    // cumulative `since-*` helper that already removes the element (ADR 0009,
    // ADR 0010). `pg14` is the baseline, which every build admits, so it takes
    // no feature.
    configurations(
        pg14,
        pg15 = feature("since-pg15"),
        pg16 = feature("since-pg16"),
        pg17 = feature("since-pg17"),
        pg18 = feature("since-pg18"),
        pg19 = feature("since-pg19"),
    ),
    derives(Arbitrary, Pretty, Requires, Visit, VisitMut),
    keyword_matching = ascii_insensitive,
    // Only the breaks that the `#[pretty]` hints put, the separators of a list
    // and the inside of parentheses can break a line. The space between two
    // tokens never breaks, so a long clause does not put each token on a line.
    pretty(breaks = hinted),
    diagrams,
    framing(island = ast::file::SqlDocumentItem, boundary = SEMI),
}

#[cfg(not(feature = "arbitrary"))]
recursa::grammar! {
    module = crate,
    arena_ast,
    flat,
    // One name for each target version, in release order, mapped to the
    // cumulative `since-*` helper that already removes the element (ADR 0009,
    // ADR 0010). `pg14` is the baseline, which every build admits, so it takes
    // no feature.
    configurations(
        pg14,
        pg15 = feature("since-pg15"),
        pg16 = feature("since-pg16"),
        pg17 = feature("since-pg17"),
        pg18 = feature("since-pg18"),
        pg19 = feature("since-pg19"),
    ),
    derives(Pretty, Requires, Visit, VisitMut),
    keyword_matching = ascii_insensitive,
    // Only the breaks that the `#[pretty]` hints put, the separators of a list
    // and the inside of parentheses can break a line. The space between two
    // tokens never breaks, so a long clause does not put each token on a line.
    pretty(breaks = hinted),
    diagrams,
    framing(island = ast::file::SqlDocumentItem, boundary = SEMI),
}

pub mod ast;
pub mod bench_data;
#[cfg(feature = "spans")]
pub mod document;
pub mod explanation;
pub mod formatter;
pub mod ident;
pub mod minimum_version;
pub mod rejection;
mod target_version;
pub mod tokens;

#[cfg(feature = "spans")]
pub use document::{SqlDocument, SqlParseError, SqlRejection};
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
