/// INSERT INTO statement AST.
///
/// Supports: `INSERT INTO table [(cols)] source [ON CONFLICT ...] [RETURNING ...]`
/// where source is DEFAULT VALUES, VALUES rows, or SELECT query.
use crate::ast::dml::select::WhereClause;
use crate::ast::dml::update::{ReturningClause, SetAssignment};
use crate::ast::dml::values::Subquery;
use crate::ast::shared::expr::Expr;
use crate::ast::shared::names::QualifiedName;

recursa::ast_node! {
    /// `[AS] alias` on INSERT target table, e.g. `INSERT INTO t AS x`.
    #[derive(Debug)]
    #[meta(docs = "sql-insert: alias")]
    pub struct InsertTableAlias {
        #[prefix(AS)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `OVERRIDING {SYSTEM | USER} VALUE` clause on an INSERT statement.
    ///
    /// Variant ordering: distinct first tokens (`SYSTEM` vs `USER`), so
    /// declaration order is cosmetic.
    #[derive(Debug)]
    #[meta(docs = "sql-insert: OVERRIDING SYSTEM VALUE; sql-insert: OVERRIDING USER VALUE")]
    pub struct OverridingClause {
        #[prefix(OVERRIDING)]
        #[suffix(VALUE)]
        pub which: OverridingKind,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-insert: OVERRIDING SYSTEM VALUE; sql-insert: OVERRIDING USER VALUE")]
    pub enum OverridingKind {
        #[token(SYSTEM)]
        System,
        #[token(USER)]
        User,
    }
}

recursa::ast_node! {
    /// Multiple value rows: `VALUES (row1), (row2), ...`
    #[derive(Debug)]
    #[prefix(VALUES)]
    pub struct InsertValueRows {
        #[sep(COMMA)]
        pub rows: one_or_many!(ValueList),
    }
}

recursa::ast_node! {
    /// Insert source: `DEFAULT VALUES` or a query.
    ///
    /// PostgreSQL's query form includes `VALUES`, so the `Subquery` AST retains
    /// the distinction between SELECT, VALUES, TABLE, and parenthesized sources
    /// without declaring the VALUES language twice at this enum boundary.
    /// gram.y `insert_rest`: `SelectStmt`, `OVERRIDING ... SelectStmt`,
    /// `'(' insert_column_list ')' [OVERRIDING ...] SelectStmt` or
    /// `DEFAULT VALUES`, as two alternatives that both begin by shifting the
    /// parenthesis marker when a `(` follows the table name.
    ///
    /// `DEFAULT VALUES` takes no column list and no `OVERRIDING` clause, so
    /// it is a variant of its own (issue #58).
    ///
    /// Variant ordering: `Default` starts with `DEFAULT`; `Columns` starts
    /// with `(`; `Plain` with `OVERRIDING` or a query (which may also start
    /// with `(`, decided by the token after it).
    #[derive(Debug)]
    #[pretty(group = none)]
    pub enum InsertRest {
        #[token(DEFAULT VALUES)]
        Default,
        Columns(InsertColumnsRest),
        Plain(InsertPlainRest),
    }
}

recursa::ast_node! {
    /// `'(' insert_column_list ')' [OVERRIDING ...] source`.
    #[derive(Debug)]
    #[pretty(group = none)]
    pub struct InsertColumnsRest {
        pub columns: boxed!(ColumnList),
        pub overriding: Option<OverridingClause>,
        #[pretty(break_before = soft)]
        pub source: boxed!(Subquery),
    }
}

recursa::ast_node! {
    /// `[OVERRIDING ...] source`.
    #[derive(Debug)]
    #[pretty(group = none)]
    pub struct InsertPlainRest {
        pub overriding: Option<OverridingClause>,
        #[pretty(break_before = soft)]
        pub source: boxed!(Subquery),
    }
}

impl<'input> InsertRest<'input> {
    /// The explicit column list, when written.
    pub fn columns(&self) -> Option<&ColumnList<'input>> {
        match self {
            InsertRest::Columns(rest) => Some(&rest.columns),
            InsertRest::Default | InsertRest::Plain(_) => None,
        }
    }

    /// The `OVERRIDING` clause, when written.
    pub fn overriding(&self) -> Option<&OverridingClause> {
        match self {
            InsertRest::Columns(rest) => rest.overriding.as_ref(),
            InsertRest::Plain(rest) => rest.overriding.as_ref(),
            InsertRest::Default => None,
        }
    }

    /// The row source; `None` for `DEFAULT VALUES`.
    pub fn source(&self) -> Option<&Subquery<'input>> {
        match self {
            InsertRest::Columns(rest) => Some(&rest.source),
            InsertRest::Plain(rest) => Some(&rest.source),
            InsertRest::Default => None,
        }
    }
}

recursa::ast_node! {
    /// DO UPDATE SET ... [WHERE ...] action.
    #[derive(Debug)]
    #[prefix(DO UPDATE SET)]
    #[meta(docs = "sql-insert: conflict_action")]
    pub struct DoUpdateAction {
        #[sep(COMMA)]
        pub assignments: one_or_many!(SetAssignment),
        pub where_clause: Option<WhereClause>,
    }
}

recursa::ast_node! {
    /// ON CONFLICT action: DO UPDATE SET ... [WHERE ...] or DO NOTHING.
    ///
    /// Variant ordering: DoUpdate (`DO UPDATE SET`) is longer than
    /// DoNothing (`DO NOTHING`), but both start with `DO` and diverge
    /// at the next keyword, so the regex disambiguates.
    // A large variant in some target versions: boxing it would change the AST of a published
    // crate.
    #[allow(clippy::large_enum_variant)]
    #[derive(Debug)]
    #[meta(docs = "sql-insert: conflict_action")]
    pub enum ConflictAction {
        DoUpdate(boxed!(DoUpdateAction)),
        #[token(DO NOTHING)]
        DoNothing,
        /// Added in 19: `ON CONFLICT opt_conf_expr DO SELECT
        /// opt_for_locking_strength where_clause` (gram.y b73d13c:12580;
        /// research PostgreSQL 19, "Changes to existing statements").
        #[config(since = pg19)]
        DoSelect(DoSelectAction),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `FOR {UPDATE | NO KEY UPDATE | SHARE | KEY SHARE}` — gram.y
    /// `for_locking_strength`, with no `OF` list and no wait clause, as
    /// `opt_for_locking_strength` (b73d13c:13826) takes it.
    #[derive(Debug)]
    #[meta(docs = "sql-for-update-share")]
    pub struct ForLockingStrength {
        #[prefix(FOR)]
        pub mode: crate::ast::dml::select::LockingMode,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `DO SELECT [FOR lock_strength] [WHERE ...]`, added in 19.
    #[derive(Debug)]
    #[prefix(DO SELECT)]
    #[meta(docs = "sql-insert: conflict_action")]
    pub struct DoSelectAction {
        pub strength: Option<ForLockingStrength>,
        pub where_clause: Option<WhereClause>,
    }
}

recursa::ast_node! {
    /// One entry in an `ON CONFLICT (...)` target list.
    ///
    /// Matches the index-element grammar: an expression (plain column name,
    /// qualified name, parenthesized expression, or function call) optionally
    /// followed by a `COLLATE "name"` clause and an opclass. gram.y has the
    /// `index_elem` of `CREATE INDEX` here, so opclass options, `ASC`, `DESC`
    /// and `NULLS` parse too. Parse analysis refuses them
    /// (`resolve_unique_index_expr`, REL_17_11 parse_clause.c 3222).
    #[derive(Debug)]
    #[meta(docs = "sql-insert: index_column_name; sql-insert: index_expression")]
    pub struct ConflictTargetItem {
        pub target: crate::ast::ddl::index::IndexTarget,
        pub collate: Option<crate::ast::ddl::table::CollateClause>,
        pub opclass: Option<crate::ast::ddl::index::OpclassSpec>,
        pub dir: Option<crate::ast::dml::select::SortDir>,
        pub nulls: Option<crate::ast::dml::select::NullsOrder>,
    }
}

recursa::ast_node! {
    /// `ON CONSTRAINT name` arbiter form of `opt_conf_expr` — names a unique
    /// or exclusion constraint directly instead of inferring from column list.
    /// Per gram.y `opt_conf_expr: ON CONSTRAINT name`.
    #[derive(Debug)]
    #[meta(docs = "sql-insert: constraint_name")]
    pub struct OnConflictConstraint {
        #[prefix(ON CONSTRAINT)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// Parenthesized `index_params` arbiter list on `ON CONFLICT`. gram.y
    /// `index_params` has one item at least (REL_17_11 gram.y
    /// `opt_conf_expr: '(' index_params ')' where_clause`), so `ON CONFLICT
    /// ()` is a syntax error (issue #58).
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct ConflictTargetList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(ConflictTargetItem),
    );
}

recursa::ast_node! {
    /// Arbiter specification for `ON CONFLICT` — Postgres' `opt_conf_expr`.
    ///
    /// Variant ordering: each variant has a distinct first token (`(` vs `ON`),
    /// so order is for clarity.
    #[derive(Debug)]
    #[allow(
        clippy::large_enum_variant,
        reason = "keep the public parser AST variants inline"
    )]
    #[meta(docs = "sql-insert: conflict_target")]
    pub enum ConflictTarget {
        /// `( index_params ) [WHERE predicate]` — the inferring-by-columns
        /// form.
        Index(ConflictIndexTarget),
        /// `ON CONSTRAINT name` — the named-constraint form.
        Constraint(OnConflictConstraint),
    }
}

recursa::ast_node! {
    /// `( index_params ) [WHERE predicate]`.
    #[derive(Debug)]
    pub struct ConflictIndexTarget {
        pub columns: ConflictTargetList,
        /// `WHERE predicate` after the arbiter target list, restricting the
        /// partial-index arbiter to matching rows. gram.y has it only on the
        /// index-params form (`opt_conf_expr`), so it is here and not on
        /// [`OnConflictClause`] (issue #58).
        pub where_clause: Option<WhereClause>,
    }
}

recursa::ast_node! {
    /// ON CONFLICT clause: `ON CONFLICT [(col, ...) [WHERE ...] | ON
    /// CONSTRAINT name] DO UPDATE SET ... | DO NOTHING`
    #[derive(Debug)]
    #[prefix(ON CONFLICT)]
    #[meta(docs = "sql-on-conflict")]
    pub struct OnConflictClause {
        pub target: Option<ConflictTarget>,
        pub action: ConflictAction,
    }
}

recursa::ast_node! {
    /// INSERT INTO statement with optional ON CONFLICT and RETURNING.
    #[derive(Debug)]
    #[pretty(group = consistent)]
    #[meta(description = "Create new rows in a table.", docs = "sql-insert")]
    pub struct InsertStmt {
        #[prefix(INSERT INTO)]
        pub table_name: QualifiedName,
        /// Optional `[AS] alias` after the target table, used to rebind the
        /// target in ON CONFLICT DO UPDATE expressions.
        pub alias: Option<InsertTableAlias>,
        /// gram.y `insert_rest`. The column list stays on the line of the
        /// table; the query of the rest puts its own break before it.
        #[pretty(break_before = space)]
        pub rest: InsertRest,
        #[pretty(break_before = soft)]
        pub on_conflict: Option<boxed!(OnConflictClause)>,
        #[pretty(break_before = soft)]
        pub returning: Option<boxed!(ReturningClause)>,
    }
}

recursa::ast_node! {
    /// One target column of an INSERT column list: a column name plus an
    /// optional indirection chain — `f2[1]`, `f3.if1`, `a[1:5]` (Postgres
    /// `insert_column_item: ColId opt_indirection`).
    #[derive(Debug)]
    #[meta(docs = "sql-insert: column_name")]
    pub struct InsertColumnItem {
        pub name: crate::tokens::ColId,
        /// gram.y `opt_indirection`, with a `.*` as the last element only
        /// (`check_indirection`, REL_17_11 gram.y 18779; issue #87).
        pub indirection: Option<crate::ast::shared::expr::Indirection>,
    }
}

recursa::ast_node! {
    /// Column list: `(col1, col2[1], col3.field, ...)`.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct ColumnList {
        /// gram.y `insert_column_list`: one or more items. A list too wide for
        /// the line starts on the line after `(`, puts each item on its own
        /// line, one level in, and puts `)` on its own line.
        #[sep(COMMA)]
        #[deref]
        pub items: one_or_many!(InsertColumnItem),
    }
}

recursa::ast_node! {
    /// Value list: `(col1, col2, ...)`.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct ValueList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(Expr),
    );
}
