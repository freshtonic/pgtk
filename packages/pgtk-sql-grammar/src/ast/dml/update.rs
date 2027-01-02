/// UPDATE statement AST.
///
/// `UPDATE table SET col = expr [, ...] [FROM ...] [WHERE ...] [RETURNING ...]`
use crate::ast::dml::select::{FromClause, WhereOrCurrentClause};
use crate::ast::shared::expr::Expr;
use crate::tokens::literal;

recursa::ast_node! {
    /// Single SET assignment: `col = expr`, `col[idx] = expr`,
    /// `col[lo:hi] = expr`, `alias.col = expr`, or any chain thereof.
    ///
    /// The target is a column name plus an optional indirection chain
    /// (Postgres `set_target: ColId opt_indirection`). The `.field` form of
    /// indirection also covers the `alias.col` left-hand side that
    /// `ON CONFLICT DO UPDATE` permits inside `INSERT ... AS alias`.
    #[derive(Debug)]
    #[meta(docs = "sql-update: expression")]
    pub struct SingleAssignment {
        pub column: crate::tokens::ColId,
        /// gram.y `opt_indirection`, with a `.*` as the last element only
        /// (`check_indirection`, REL_17_11 gram.y 18779; issue #87).
        pub indirection: Option<crate::ast::shared::expr::Indirection>,
        #[prefix(EQ)]
        pub value: Expr,
    }
}

recursa::ast_node! {
    /// One entry in a multi-column SET target list — Postgres
    /// `set_target: ColId opt_indirection`. The indirection chain admits the
    /// same `[idx]`, `[lo:hi]`, and `.field` elements as `SingleAssignment`,
    /// so `SET (f2[1], f1, tag) = (...)` (rules.sql) parses cleanly.
    #[derive(Debug)]
    #[meta(docs = "sql-update: column_name")]
    pub struct SetTarget {
        pub column: crate::tokens::ColId,
        /// gram.y `opt_indirection`, with a `.*` as the last element only
        /// (`check_indirection`, REL_17_11 gram.y 18779; issue #87).
        pub indirection: Option<crate::ast::shared::expr::Indirection>,
    }
}

recursa::ast_node! {
    /// Tuple SET assignment: `(col, ...) = expr` — Postgres
    /// `'(' set_target_list ')' '=' a_expr`. Each item in the list is a
    /// `set_target` (`ColId opt_indirection`), so subscripts and field
    /// accessors are admitted on individual columns.
    #[derive(Debug)]
    #[meta(docs = "sql-update: sub-SELECT")]
    pub struct TupleAssignment {
        pub columns: SetTargetList,
        #[prefix(EQ)]
        pub values: Expr,
    }
}

recursa::ast_node! {
    /// Parenthesized, comma-separated targets on the left side of a tuple SET.
    ///
    /// The delimiters wrap the list as a whole. Attaching them to the repeated
    /// field would require a fresh pair of parentheses around every target.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-update: column_name")]
    pub struct SetTargetList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(SetTarget),
    );
}

recursa::ast_node! {
    /// A single SET assignment: `col = expr` or `(col, ...) = (expr, ...)`
    ///
    /// Variant ordering: Tuple starts with `(` which is longer than a bare
    /// identifier, so longest-match-wins picks it when parens are present.
    #[derive(Debug)]
    pub enum SetAssignment {
        Tuple(TupleAssignment),
        Single(SingleAssignment),
    }
}

recursa::ast_node! {
    /// RETURNING clause: `RETURNING expr, ...`
    #[derive(Debug)]
    #[prefix(RETURNING)]
    #[meta(docs = "dml-returning")]
    pub struct ReturningClause {
        /// Added in 18: gram.y `returning_with_clause`
        /// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18,
        /// item 12; REL_18_6 gram.y `returning_clause`).
        #[config(since = pg18)]
        pub with: Option<ReturningWithClause>,
        /// The list is gram.y `target_list`, which is not empty: a bare
        /// `RETURNING` is a raw-parser error in every target version, and from
        /// 18 an empty list would also let `RETURNING WITH (OLD AS o)` parse
        /// (REL_14_24 gram.y `returning_clause`; REL_18_6 gram.y
        /// `returning_clause`).
        #[sep(COMMA)]
        pub items: one_or_many!(crate::ast::dml::select::SelectItem),
    }
}

// Added in 18: `RETURNING WITH (OLD AS o, NEW AS n)`
// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18, item 12;
// REL_18_6 gram.y `returning_with_clause`, `returning_option`).
#[cfg(feature = "since-pg18")]
recursa::ast_node! {
    /// gram.y `returning_with_clause: WITH '(' returning_options ')'`: new
    /// names for the `old` and `new` row qualifiers.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(WITH LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-update: output_alias")]
    pub struct ReturningWithClause(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(ReturningOption),
    );
}

#[cfg(feature = "since-pg18")]
recursa::ast_node! {
    /// gram.y `returning_option: returning_option_kind AS ColId`.
    #[derive(Debug)]
    pub struct ReturningOption {
        pub kind: ReturningOptionKind,
        #[prefix(AS)]
        pub alias: crate::tokens::ColId,
    }
}

#[cfg(feature = "since-pg18")]
recursa::ast_node! {
    /// gram.y `returning_option_kind: OLD | NEW`.
    #[derive(Debug)]
    pub enum ReturningOptionKind {
        #[token(OLD)]
        Old,
        #[token(NEW)]
        New,
    }
}

recursa::ast_node! {
    /// `AS alias` on an UPDATE target table.
    #[derive(Debug)]
    pub struct UpdateTableAliasWithAs {
        #[prefix(AS)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// Required `SET` plus its comma-separated assignments.
    ///
    /// Keeping `SET` on this wrapper makes it occur once for the whole list.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(SET)]
    pub struct SetClause(
        #[sep(COMMA)]
        #[pretty(indent)]
        #[deref]
        pub one_or_many!(SetAssignment),
    );
}

recursa::ast_node! {
    /// Optional target-table alias before the required SET clause.
    ///
    /// PostgreSQL admits `SET` as a `ColId`, but gives it precedence as the UPDATE
    /// clause keyword in this position. The bare-alias admission excludes exactly
    /// that keyword; the explicit `AS` form continues to accept it. DELETE and
    /// MERGE share the same `relation_expr_opt_alias` state, so they share the
    /// admission set.
    #[derive(Debug)]
    #[meta(docs = "sql-update: alias")]
    pub enum UpdateTableAlias {
        WithAs(UpdateTableAliasWithAs),
        Bare(literal::RelationAliasName),
    }
}

impl UpdateTableAlias<'_> {
    /// Raw alias text regardless of whether `AS` was present.
    pub fn name(&self) -> &str {
        match self {
            UpdateTableAlias::WithAs(alias) => alias.name.text(),
            UpdateTableAlias::Bare(name) => name.text(),
        }
    }
}

recursa::ast_node! {
    /// UPDATE statement: `UPDATE [ONLY] table [alias] SET assignments [FROM ...] [WHERE ...] [RETURNING ...]`
    ///
    /// The optional `ONLY` modifier excludes inheritance children — Postgres'
    /// `relation_expr` in `gram.y`. The legacy `ONLY (name)` parenthesised form is
    /// not exercised by any UPDATE corpus statement, so it is not modelled (matches
    /// the `TruncateRelation` / `LockRelation` shape).
    #[derive(Debug)]
    #[pretty(group = consistent)]
    #[meta(description = "Change rows of a table.", docs = "sql-update")]
    pub struct UpdateStmt {
        /// gram.y `UPDATE relation_expr_opt_alias`.
        #[prefix(UPDATE)]
        pub relation: crate::ast::shared::names::RelationExpr,
        pub alias: Option<UpdateTableAlias>,
        #[pretty(break_before = soft)]
        pub assignments: SetClause,
        #[pretty(break_before = soft)]
        pub from_clause: Option<boxed!(FromClause)>,
        #[pretty(break_before = soft)]
        pub where_clause: Option<boxed!(WhereOrCurrentClause)>,
        #[pretty(break_before = soft)]
        pub returning: Option<boxed!(ReturningClause)>,
    }
}
