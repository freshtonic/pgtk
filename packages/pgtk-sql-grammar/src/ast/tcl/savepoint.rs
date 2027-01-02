//! Savepoint statements: SAVEPOINT, RELEASE.

recursa::ast_node! {
    /// SAVEPOINT name
    #[derive(Debug)]
    #[meta(description = "Define a new savepoint in the current transaction.", docs = "sql-savepoint")]
    pub struct SavepointStmt {
        #[prefix(SAVEPOINT)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// ```sql
    /// RELEASE [SAVEPOINT] name
    /// ```
    #[derive(Debug)]
    #[prefix(RELEASE)]
    #[meta(description = "Release a savepoint.", docs = "sql-release-savepoint")]
    pub struct ReleaseStmt {
        #[presence(SAVEPOINT)]
        pub savepoint: bool,
        pub name: crate::tokens::ColId,
    }
}
