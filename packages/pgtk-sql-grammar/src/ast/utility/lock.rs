//! LOCK statement.

// --- LOCK ---

recursa::ast_node! {
    /// A `LOCK` lock-mode name — Postgres' `lock_type`.
    ///
    /// Variant ordering: the three-word `SHARE ROW EXCLUSIVE` /
    /// `SHARE UPDATE EXCLUSIVE` forms precede the two-word `ROW EXCLUSIVE` and the
    /// bare `SHARE`, so longest-match-wins picks the most specific spelling.
    #[derive(Debug)]
    #[meta(docs = "locking-tables")]
    pub enum LockType {
        #[token(ACCESS SHARE)]
        AccessShare,
        #[token(ACCESS EXCLUSIVE)]
        AccessExclusive,
        #[token(SHARE ROW EXCLUSIVE)]
        ShareRowExclusive,
        #[token(SHARE UPDATE EXCLUSIVE)]
        ShareUpdateExclusive,
        #[token(ROW SHARE)]
        RowShare,
        #[token(ROW EXCLUSIVE)]
        RowExclusive,
        #[token(SHARE)]
        Share,
        #[token(EXCLUSIVE)]
        Exclusive,
    }
}

recursa::ast_node! {
    /// The `IN lock_type MODE` clause on a `LOCK` statement — Postgres' `opt_lock`.
    #[derive(Debug)]
    #[meta(docs = "sql-lock: lockmode")]
    pub struct LockMode {
        #[prefix(IN)]
        #[suffix(MODE)]
        pub lock_type: LockType,
    }
}

recursa::ast_node! {
    /// ```sql
    /// LOCK [TABLE] name [, ...] [IN mode MODE] [NOWAIT]
    /// ```
    #[derive(Debug)]
    #[meta(description = "Lock a table.", docs = "sql-lock")]
    pub struct LockStmt {
        #[prefix(LOCK)]
        #[presence(TABLE)]
        pub table: bool,
        #[sep(COMMA)]
        pub relations: one_or_many!(crate::ast::shared::names::RelationExpr),
        pub mode: Option<LockMode>,
        #[presence(NOWAIT)]
        pub nowait: bool,
    }
}
