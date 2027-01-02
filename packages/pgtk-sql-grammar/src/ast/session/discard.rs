//! DISCARD statement.

// --- DISCARD ---

recursa::ast_node! {
    /// Target of a `DISCARD` statement.
    ///
    /// Variant ordering: `TEMPORARY` (longer) before `TEMP` so the longer keyword
    /// wins longest-match disambiguation; the rest have disjoint first-sets.
    #[derive(Debug)]
    #[meta(docs = "sql-discard: PLANS; sql-discard: SEQUENCES; sql-discard: TEMPORARY or TEMP; sql-discard: ALL")]
    pub enum DiscardTarget {
        #[token(ALL)]
        All,
        #[token(PLANS)]
        Plans,
        #[token(SEQUENCES)]
        Sequences,
        #[token(TEMPORARY)]
        Temporary,
        #[token(TEMP)]
        Temp,
    }
}

recursa::ast_node! {
    /// DISCARD { ALL | PLANS | SEQUENCES | TEMP | TEMPORARY }
    #[derive(Debug)]
    #[meta(description = "Discard session state.", docs = "sql-discard")]
    pub struct DiscardStmt {
        #[prefix(DISCARD)]
        pub target: DiscardTarget,
    }
}
