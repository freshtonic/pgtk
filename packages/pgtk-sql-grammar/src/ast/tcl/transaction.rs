//! Transaction-control statements: BEGIN, START, COMMIT, ROLLBACK, END,
//! ABORT, SET TRANSACTION, SET CONSTRAINTS. SAVEPOINT/RELEASE live in
//! `tcl/savepoint.rs`; PREPARE/EXECUTE/DEALLOCATE in `tcl/prepared.rs`.

use crate::ast::shared::names::QualifiedName;

// --- Transaction control ---

recursa::ast_node! {
    /// Isolation level following `ISOLATION LEVEL`.
    ///
    /// Variant ordering: multi-word forms before single-word `Serializable`.
    #[derive(Debug)]
    #[meta(docs = "sql-set-transaction")]
    pub enum IsolationLevelKind {
        #[token(REPEATABLE READ)]
        RepeatableRead,
        #[token(READ COMMITTED)]
        ReadCommitted,
        #[token(READ UNCOMMITTED)]
        ReadUncommitted,
        #[token(SERIALIZABLE)]
        Serializable,
    }
}

recursa::ast_node! {
    /// `ISOLATION LEVEL level` transaction mode.
    #[derive(Debug)]
    #[meta(docs = "transaction-iso")]
    pub struct IsolationLevelMode {
        #[prefix(ISOLATION LEVEL)]
        pub level: IsolationLevelKind,
    }
}

recursa::ast_node! {
    /// A single transaction mode.
    ///
    /// Variant ordering: multi-word before single, and `NotDeferrable` (NOT
    /// DEFERRABLE) before bare `Deferrable`.
    #[derive(Debug)]
    #[meta(docs = "sql-set-transaction")]
    pub enum TransactionMode {
        IsolationLevel(IsolationLevelMode),
        #[token(READ ONLY)]
        ReadOnly,
        #[token(READ WRITE)]
        ReadWrite,
        #[token(NOT DEFERRABLE)]
        NotDeferrable,
        #[token(DEFERRABLE)]
        Deferrable,
    }
}

recursa::ast_node! {
    /// Optional `WORK | TRANSACTION` suffix.
    #[derive(Debug)]
    pub enum WorkOrTransaction {
        #[token(WORK)]
        Work,
        #[token(TRANSACTION)]
        Transaction,
    }
}

recursa::ast_node! {
    /// BEGIN [WORK | TRANSACTION] [transaction_mode [, ...]]
    #[derive(Debug)]
    #[prefix(BEGIN)]
    #[meta(description = "Start a transaction block.", docs = "sql-begin")]
    pub struct BeginStmt {
        pub work: Option<WorkOrTransaction>,
        pub modes: Option<TransactionModeList>,
    }
}

recursa::ast_node! {
    /// `END [WORK | TRANSACTION] [AND [NO] CHAIN]`: alias for COMMIT.
    #[derive(Debug)]
    #[prefix(END)]
    #[meta(description = "Commit the current transaction.", docs = "sql-end")]
    pub struct EndStmt {
        pub work: Option<WorkOrTransaction>,
        pub chain: Option<TransactionChain>,
    }
}

recursa::ast_node! {
    /// `ABORT [WORK | TRANSACTION] [AND [NO] CHAIN]`: alias for ROLLBACK.
    #[derive(Debug)]
    #[prefix(ABORT)]
    #[meta(description = "Abort the current transaction.", docs = "sql-abort")]
    pub struct AbortStmt {
        pub work: Option<WorkOrTransaction>,
        pub chain: Option<TransactionChain>,
    }
}

recursa::ast_node! {
    /// START TRANSACTION [transaction_mode [, ...]]
    #[derive(Debug)]
    #[prefix(START TRANSACTION)]
    #[meta(description = "Start a transaction block.", docs = "sql-start-transaction")]
    pub struct StartTransactionStmt {
        pub modes: Option<TransactionModeList>,
    }
}

recursa::ast_node! {
    /// `TRANSACTION transaction_mode [, ...]`, the transaction branch of
    /// PostgreSQL's `set_rest`.
    #[derive(Debug)]
    #[meta(docs = "sql-set-transaction")]
    pub struct SetTransactionRest {
        #[prefix(TRANSACTION)]
        pub modes: TransactionModeList,
    }
}

recursa::ast_node! {
    /// `SESSION CHARACTERISTICS AS TRANSACTION transaction_mode [, ...]`, the
    /// other transaction branch of PostgreSQL's `set_rest`.
    #[derive(Debug)]
    #[meta(docs = "sql-set-transaction")]
    pub struct SetSessionCharacteristicsRest {
        #[prefix(SESSION CHARACTERISTICS AS TRANSACTION)]
        pub modes: TransactionModeList,
    }
}

recursa::ast_node! {
    /// gram.y `transaction_mode_list`: one or more transaction modes. The comma
    /// between two modes is optional ([`TransactionModeList::modes`]).
    #[derive(Debug)]
    pub struct TransactionModeList {
        /// Each mode that another one follows.
        #[pretty(break_after = soft)]
        pub leading: zero_or_many!(LeadingTransactionMode),
        pub last: TransactionMode,
    }
}

recursa::ast_node! {
    /// A transaction mode that another one follows, with its optional comma.
    #[derive(Debug)]
    #[pretty(group = none)]
    pub struct LeadingTransactionMode {
        pub mode: TransactionMode,
        #[presence(COMMA)]
        pub comma: bool,
    }
}

impl TransactionModeList<'_> {
    /// The transaction modes.
    pub fn modes(&self) -> impl Iterator<Item = &TransactionMode> {
        let leading = self.leading.iter().map(|leading| &leading.mode);
        leading.chain(std::iter::once(&self.last))
    }
}

recursa::ast_node! {
    /// `SET CONSTRAINTS { ALL | name [, …] } { DEFERRED | IMMEDIATE }`
    #[derive(Debug)]
    #[meta(description = "Set when the constraints of the current transaction are checked.", docs = "sql-set-constraints")]
    pub struct SetConstraintsStmt {
        #[prefix(SET CONSTRAINTS)]
        pub target: SetConstraintsTarget,
        pub mode: DeferredMode,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum SetConstraintsTarget {
        #[token(ALL)]
        All,
        /// Per gram.y `constraints_set_list: qualified_name_list`. Schema-qualified
        /// names are required for cross-schema constraints (`fkpart3.fkey`).
        Names(#[sep(COMMA)] one_or_many!(QualifiedName)),
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum DeferredMode {
        #[token(DEFERRED)]
        Deferred,
        #[token(IMMEDIATE)]
        Immediate,
    }
}

recursa::ast_node! {
    /// `AND [NO] CHAIN` transaction-chaining suffix on `COMMIT` / `ROLLBACK`.
    ///
    /// Variant ordering: `AND NO CHAIN` (3 tokens) before `AND CHAIN` (2 tokens)
    /// so the longer form wins longest-match disambiguation.
    #[derive(Debug)]
    #[meta(docs = "sql-commit: AND CHAIN")]
    pub enum TransactionChain {
        #[token(AND NO CHAIN)]
        NoChain,
        #[token(AND CHAIN)]
        Chain,
    }
}

recursa::ast_node! {
    /// `WORK | TRANSACTION` followed by an optional `AND [NO] CHAIN` chain clause —
    /// the `opt_transaction opt_transaction_chain` form of `COMMIT` / `ROLLBACK`.
    #[derive(Debug)]
    pub struct CommitWithWork {
        pub work: WorkOrTransaction,
        pub chain: Option<TransactionChain>,
    }
}

recursa::ast_node! {
    /// `PREPARED 'gid'` — the two-phase-commit form of `COMMIT` / `ROLLBACK`.
    #[derive(Debug)]
    #[meta(name = "Prepared Transaction Identifier")]
    pub struct PreparedGid {
        #[prefix(PREPARED)]
        pub gid: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// Body of a `COMMIT` statement after the `COMMIT` keyword.
    ///
    /// Variant ordering: first-sets are disjoint (`PREPARED`, `WORK`/`TRANSACTION`,
    /// `AND`), so order does not affect disambiguation.
    #[derive(Debug)]
    pub enum CommitBody {
        Prepared(PreparedGid),
        WithWork(CommitWithWork),
        Chain(TransactionChain),
    }
}

recursa::ast_node! {
    /// COMMIT \[WORK | TRANSACTION\] \[AND \[NO\] CHAIN\]
    /// COMMIT PREPARED 'gid'
    #[derive(Debug)]
    #[prefix(COMMIT)]
    #[meta(description = "Commit the current transaction, or a prepared transaction.", docs = "sql-commit")]
    pub struct CommitStmt {
        pub body: Option<CommitBody>,
    }
}

recursa::ast_node! {
    /// `TO [SAVEPOINT] name` — the savepoint target of `ROLLBACK TO`.
    #[derive(Debug)]
    #[prefix(TO)]
    #[meta(docs = "sql-rollback-to")]
    pub struct RollbackToClause {
        #[presence(SAVEPOINT)]
        pub savepoint: bool,
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// What follows `WORK`/`TRANSACTION` in a `ROLLBACK`: either a `TO` savepoint
    /// clause or an `AND [NO] CHAIN` clause. First-sets (`TO` vs `AND`) are
    /// disjoint.
    #[derive(Debug)]
    pub enum RollbackAfterWork {
        To(RollbackToClause),
        Chain(TransactionChain),
    }
}

recursa::ast_node! {
    /// `WORK | TRANSACTION` followed by an optional `TO`/`AND CHAIN` clause —
    /// the `opt_transaction (opt_transaction_chain | TO ...)` form of `ROLLBACK`.
    #[derive(Debug)]
    pub struct RollbackWithWork {
        pub work: WorkOrTransaction,
        pub after: Option<RollbackAfterWork>,
    }
}

recursa::ast_node! {
    /// Body of a `ROLLBACK` statement after the `ROLLBACK` keyword.
    ///
    /// Variant ordering: first-sets are disjoint (`PREPARED`, `WORK`/`TRANSACTION`,
    /// `TO`, `AND`), so order does not affect disambiguation.
    #[derive(Debug)]
    pub enum RollbackBody {
        Prepared(PreparedGid),
        WithWork(RollbackWithWork),
        To(RollbackToClause),
        Chain(TransactionChain),
    }
}

recursa::ast_node! {
    /// ROLLBACK \[WORK | TRANSACTION\] \[AND \[NO\] CHAIN\]
    /// ROLLBACK \[WORK | TRANSACTION\] TO \[SAVEPOINT\] name
    /// ROLLBACK PREPARED 'gid'
    #[derive(Debug)]
    #[prefix(ROLLBACK)]
    #[meta(
        description = "Abort the current transaction, roll back to a savepoint, or cancel a prepared transaction.",
    )]
    #[meta(docs = "sql-rollback")]
    pub struct RollbackStmt {
        pub body: Option<RollbackBody>,
    }
}
