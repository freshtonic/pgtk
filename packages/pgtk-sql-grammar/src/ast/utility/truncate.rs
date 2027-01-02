//! TRUNCATE statement.

use crate::ast::shared::flags::DropBehavior;

// --- TRUNCATE ---

recursa::ast_node! {
    /// `{ RESTART | CONTINUE } IDENTITY` — Postgres' `opt_restart_seqs`.
    #[derive(Debug)]
    #[meta(docs = "sql-truncate: RESTART IDENTITY; sql-truncate: CONTINUE IDENTITY")]
    pub enum RestartSeqs {
        #[token(RESTART IDENTITY)]
        Restart,
        #[token(CONTINUE IDENTITY)]
        Continue,
    }
}

recursa::ast_node! {
    /// ```sql
    /// TRUNCATE [TABLE] [ONLY] name [*] [, ...]
    ///     [ { RESTART | CONTINUE } IDENTITY ]
    ///     [ CASCADE | RESTRICT ]
    /// ```
    #[derive(Debug)]
    #[prefix(TRUNCATE optional(TABLE))]
    #[meta(description = "Empty a table or a set of tables.", docs = "sql-truncate")]
    pub struct TruncateStmt {
        #[sep(COMMA)]
        pub relations: one_or_many!(crate::ast::shared::names::RelationExpr),
        pub restart_seqs: Option<RestartSeqs>,
        pub behavior: Option<DropBehavior>,
    }
}
