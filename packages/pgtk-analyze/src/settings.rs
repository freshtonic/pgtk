//! The session state that changes what a Statement means.

use pgtk_catalog::{Catalog, Handle, Role, SearchPath};
use pgtk_sql::{TARGET_VERSION, TargetVersion};

/// A Target Version newer than the Grammar Version of this build.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "Target Version {} is newer than the Grammar Version {} of this build",
    target.major(),
    grammar.major()
)]
pub struct TargetVersionError {
    /// The Target Version the caller asked for.
    pub target: TargetVersion,
    /// The Grammar Version of this build.
    pub grammar: TargetVersion,
}

/// The order of the fields of a date such as `01/02/2025`: the second part of
/// PostgreSQL's `DateStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DateOrder {
    /// The month comes first. It is January 2.
    Mdy,
    /// The day comes first. It is February 1.
    Dmy,
    /// The year comes first, when it can. `01/02/03` is February 3, 2001.
    Ymd,
}

/// Session state supplied by the caller for every Analysis.
#[derive(Clone, Debug)]
pub struct Settings {
    target_version: TargetVersion,
    /// The schemas an unqualified name is looked up in, already resolved:
    /// `$user` substituted and temporary schemas removed. Mandatory.
    pub search_path: SearchPath,
    /// PostgreSQL's `transform_null_equals`: rewrite `x = NULL` to
    /// `x IS NULL`.
    pub transform_null_equals: bool,
    /// PostgreSQL's `standard_conforming_strings`, which is on by default.
    /// When it is off, PostgreSQL refuses a string constant with Unicode
    /// escapes (`U&'...'`).
    ///
    /// When it is off, PostgreSQL also reads a backslash in an ordinary
    /// string constant as an escape. A constant that has a backslash before a
    /// quote then ends in another place, and
    /// [`Analyzer::analyze_sql`](crate::Analyzer::analyze_sql) answers
    /// [`AnalyzeError::Unsupported`](crate::AnalyzeError::Unsupported).
    ///
    /// [`Analyzer::analyze`](crate::Analyzer::analyze) takes a parsed
    /// Statement, so it does not read this setting. PostgreSQL 19 always has
    /// it on.
    pub standard_conforming_strings: bool,
    /// Whether PostgreSQL's `restrict_nonsystem_relation_kind` has `view`,
    /// which refuses each view that is not PostgreSQL's own. It is empty by
    /// default. `pg_dump` sets it.
    pub restrict_nonsystem_views: bool,
    /// The role that runs the Statement: `current_user`, which `SET ROLE`
    /// changes. [`Catalog::role_named`] finds it.
    ///
    /// It decides which row-level security policies apply to a table, and so
    /// which errors the rewriter raises for them. By default there is no
    /// role, and Analysis then raises none of these errors.
    ///
    /// ```
    /// use pgtk_analyze::{GRAMMAR_VERSION, Settings};
    ///
    /// let catalog = pgtk_catalog::fixture::pg17();
    /// let mut settings = Settings::new(&catalog, GRAMMAR_VERSION, ["public"]).unwrap();
    /// settings.role = catalog.role_named("postgres");
    /// assert!(settings.role.is_some());
    /// ```
    pub role: Option<Handle<Role>>,
    /// PostgreSQL's `row_security`, which is on by default. When it is off,
    /// PostgreSQL refuses a Statement that a row-level security policy would
    /// affect. `pg_dump` sets it off.
    ///
    /// It has no effect without a [`role`](Self::role).
    pub row_security: bool,
    /// The order of the fields of a date, from PostgreSQL's `DateStyle`. Only a
    /// Literal Validator reads it.
    ///
    /// It is `None` by default, which means that it is not known: `initdb`
    /// takes the order from the locale of the system. Then
    /// [`BuiltinLiterals`](crate::BuiltinLiterals) does not check a date that is
    /// good in one order and wrong in another, such as `31/12/2025`.
    pub date_order: Option<DateOrder>,
}

impl Settings {
    /// Settings for one Target Version with the given search path and every
    /// other setting at PostgreSQL's default. The Target Version must not be
    /// newer than the Grammar Version of this build.
    ///
    /// For a Target Version older than the Grammar Version,
    /// [`Analyzer::analyze_sql`](crate::Analyzer::analyze_sql) rejects each
    /// construct the Target Version cannot parse, and
    /// [`Analyzer::analyze`](crate::Analyzer::analyze) does not check yet
    /// (`NOTES.md`).
    ///
    /// ```
    /// use pgtk_analyze::{GRAMMAR_VERSION, Settings, TargetVersion};
    ///
    /// let catalog = pgtk_catalog::fixture::pg17();
    ///
    /// // Analyse for the server that runs the SQL. Here, PostgreSQL 14.
    /// let settings = Settings::new(&catalog, TargetVersion::Pg14, ["public"]).unwrap();
    /// assert_eq!(settings.target_version(), TargetVersion::Pg14);
    ///
    /// // A Target Version newer than the grammar of this build is an error.
    /// if GRAMMAR_VERSION < TargetVersion::Pg19 {
    ///     assert!(Settings::new(&catalog, TargetVersion::Pg19, ["public"]).is_err());
    /// }
    /// ```
    pub fn new<'a>(
        catalog: &Catalog,
        target_version: TargetVersion,
        search_path: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, TargetVersionError> {
        if target_version > TARGET_VERSION {
            return Err(TargetVersionError {
                target: target_version,
                grammar: TARGET_VERSION,
            });
        }
        Ok(Self {
            target_version,
            search_path: SearchPath::new(catalog, search_path),
            transform_null_equals: false,
            standard_conforming_strings: true,
            restrict_nonsystem_views: false,
            role: None,
            row_security: true,
            date_order: None,
        })
    }

    /// The Target Version: the PostgreSQL major version whose rules and
    /// diagnostic wording an Analysis applies.
    pub fn target_version(&self) -> TargetVersion {
        self.target_version
    }
}
