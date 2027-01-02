//! CLUSTER statement. The shared `VacuumOption`/`VacuumOptions` types live
//! in `utility/vacuum.rs`.

use crate::ast::shared::names::QualifiedName;
use crate::ast::utility::vacuum::VacuumOptions;

// --- CLUSTER ---

recursa::ast_node! {
    /// `USING index_name` — Postgres' `cluster_index_specification`.
    #[derive(Debug)]
    #[meta(docs = "sql-cluster: index_name")]
    pub struct ClusterUsingIndex {
        #[prefix(USING)]
        pub index: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// Modern target: `qualified_name [USING index]`.
    #[derive(Debug)]
    pub struct ClusterModernTarget {
        pub table: QualifiedName,
        pub using_index: Option<ClusterUsingIndex>,
    }
}

recursa::ast_node! {
    /// Pre-8.3 legacy target: `index_name ON qualified_name`.
    ///
    /// `ON` after the first identifier disambiguates this from the modern form
    /// (which would have `USING` there, or nothing).
    #[derive(Debug)]
    pub struct ClusterLegacyTarget {
        pub index: crate::tokens::ColId,
        #[prefix(ON)]
        pub table: QualifiedName,
    }
}

recursa::ast_node! {
    /// `CLUSTER` target: either the pre-8.3 `index ON table` form or the
    /// modern `table [USING index]` form.
    ///
    /// Variant ordering: the legacy form is listed first because both variants
    /// start with an identifier; the legacy form's distinguishing `ON` is
    /// reached after two tokens, while the modern form can stop after one
    /// identifier (no `USING`). Declaration-order tiebreak prefers the legacy
    /// form when both could parse a prefix, but the modern form is selected
    /// once the parser sees no `ON` after the leading identifier.
    #[derive(Debug)]
    pub enum ClusterTarget {
        Legacy(ClusterLegacyTarget),
        Modern(ClusterModernTarget),
    }
}

recursa::ast_node! {
    /// `CLUSTER '(' option [, ...] ')' qualified_name [USING index]`, and from
    /// 17 also `CLUSTER '(' option [, ...] ')'` alone.
    ///
    /// The option list has no `VERBOSE` keyword and no pre-8.3 `index ON
    /// table` target after it: gram.y has no such form (REL_17_11 gram.y
    /// 11730-11784; REL_16_15 gram.y 11570-11615), so the two forms are
    /// variants of [`ClusterStmt`] (issue #58).
    #[derive(Debug)]
    pub struct ClusterWithOptions {
        #[prefix(CLUSTER)]
        pub options: VacuumOptions,
        // From 17, `CLUSTER (options)` takes no table: research, PostgreSQL
        // 17, "Changes to existing statements" (REL_17_11 gram.y 11739). The
        // change is a widening, so the field keeps a plain `cfg`.
        #[cfg(feature = "since-pg17")]
        pub target: Option<ClusterModernTarget>,
        // Before 17, `CLUSTER (options)` must name a table (REL_16_15 gram.y
        // 11583).
        #[cfg(not(feature = "since-pg17"))]
        pub target: ClusterModernTarget,
    }
}

recursa::ast_node! {
    /// `CLUSTER [VERBOSE] [qualified_name [USING index]]` and the pre-8.3
    /// `CLUSTER [VERBOSE] index ON qualified_name`.
    #[derive(Debug)]
    #[prefix(CLUSTER)]
    pub struct ClusterWithoutOptions {
        #[presence(VERBOSE)]
        pub verbose: bool,
        pub target: Option<ClusterTarget>,
    }
}

recursa::ast_node! {
    /// ```sql
    /// CLUSTER '(' option [, ...] ')' qualified_name [USING index]
    /// CLUSTER '(' option [, ...] ')'                         -- from 17
    /// CLUSTER [VERBOSE]              [qualified_name [USING index]]
    /// CLUSTER [VERBOSE] index ON qualified_name              -- pre-8.3
    /// ```
    ///
    /// Variant ordering: `Options` continues with `(` after `CLUSTER`.
    #[derive(Debug)]
    #[meta(description = "Put a table in the order of an index.", docs = "sql-cluster")]
    pub enum ClusterStmt {
        Options(ClusterWithOptions),
        Plain(ClusterWithoutOptions),
    }
}
