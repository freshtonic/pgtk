//! CHECKPOINT statement.

recursa::ast_node! {
    /// `CHECKPOINT [(option [, ...])]` — force a transaction log checkpoint.
    /// gram.y `CheckPointStmt` (b73d13c:2100).
    #[derive(Debug)]
    #[meta(description = "Force a write-ahead log checkpoint.", docs = "sql-checkpoint")]
    pub enum CheckpointStmt {
        /// Added in 19: `CHECKPOINT opt_utility_option_list` (research
        /// PostgreSQL 19, "Changes to existing statements").
        #[config(since = pg19)]
        Options(CheckpointWithOptions),
        #[token(CHECKPOINT)]
        Value,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `CHECKPOINT (option [, ...])`, added in 19 (b73d13c:2100).
    #[derive(Debug)]
    pub struct CheckpointWithOptions {
        #[prefix(CHECKPOINT)]
        pub options: crate::ast::utility::explain::UtilityOptionList,
    }
}
