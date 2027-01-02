//! WAIT FOR LSN statement, added in 19: gram.y `WaitStmt` (b73d13c:16635;
//! research PostgreSQL 19, "New statements", commits 447aae13b and
//! 49a181b5d). The whole module has a `since-pg19` gate.

use crate::ast::shared::expr::Sconst;
use crate::ast::utility::explain::UtilityOptionList;

recursa::ast_node! {
    /// `WITH (option [, ...])` — gram.y `opt_wait_with_clause` (b73d13c:16646).
    #[derive(Debug)]
    #[meta(docs = "sql-wait: WITH ( option")]
    pub struct WaitWithClause {
        #[prefix(WITH)]
        pub options: UtilityOptionList,
    }
}

recursa::ast_node! {
    /// `WAIT FOR LSN 'lsn' [WITH (option [, ...])]` — gram.y `WaitStmt`.
    #[derive(Debug)]
    #[prefix(WAIT FOR LSN)]
    #[meta(description = "Wait until the server reaches a write-ahead log position.", docs = "sql-wait")]
    pub struct WaitStmt {
        /// gram.y `Sconst`.
        pub lsn: Sconst,
        pub with: Option<WaitWithClause>,
    }
}
