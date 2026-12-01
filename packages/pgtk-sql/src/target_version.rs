//! The target version of this build (ADR 0009).
//!
//! A pgtk-sql build reproduces the raw parser of exactly one PostgreSQL major
//! version. The Cargo version feature selects it at build time: `pg14`,
//! `pg15`, `pg16`, `pg17` (the default), `pg18` or `pg19`. There is no
//! run-time version selection; [`crate::TARGET_VERSION`] only reports the
//! choice.

/// A PostgreSQL major version that a pgtk-sql build can target.
///
/// Each target version is pinned to one exact release: the latest minor
/// release of that major.
///
/// The order is the version order: `Pg14 < Pg15 < ... < Pg19`. A
/// consumer that analyses SQL for an older server than the build's grammar
/// compares its own version with this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TargetVersion {
    /// PostgreSQL 14 (feature `pg14`).
    Pg14,
    /// PostgreSQL 15 (feature `pg15`).
    Pg15,
    /// PostgreSQL 16 (feature `pg16`).
    Pg16,
    /// PostgreSQL 17 (feature `pg17`, the default).
    Pg17,
    /// PostgreSQL 18 (feature `pg18`).
    Pg18,
    /// PostgreSQL 19 (feature `pg19`, or its alias `pg19-beta`).
    Pg19,
}

impl TargetVersion {
    /// The name of [`TargetVersion::Pg19`] before PostgreSQL 19.0.
    #[deprecated(note = "use `TargetVersion::Pg19`")]
    #[allow(non_upper_case_globals)]
    pub const Pg19Beta: Self = Self::Pg19;

    /// The PostgreSQL major version number, for example `17`.
    pub const fn major(self) -> u32 {
        match self {
            Self::Pg14 => 14,
            Self::Pg15 => 15,
            Self::Pg16 => 16,
            Self::Pg17 => 17,
            Self::Pg18 => 18,
            Self::Pg19 => 19,
        }
    }

    /// The Cargo version feature that selects this target version, for
    /// example `"pg17"`.
    pub const fn feature(self) -> &'static str {
        match self {
            Self::Pg14 => "pg14",
            Self::Pg15 => "pg15",
            Self::Pg16 => "pg16",
            Self::Pg17 => "pg17",
            Self::Pg18 => "pg18",
            Self::Pg19 => "pg19",
        }
    }
}
