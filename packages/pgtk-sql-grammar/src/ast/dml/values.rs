/// VALUES statement, TABLE statement, and set operation support (UNION, EXCEPT, INTERSECT).
use crate::ast::dml::select::{SelectStmt, ValuesBody};

recursa::ast_node! {
    /// TABLE statement: gram.y `simple_select: TABLE relation_expr`. Its ORDER BY
    /// and LIMIT tails belong to the enclosing [`QueryBody`], as they do for
    /// every `simple_select`.
    #[derive(Debug)]
    #[meta(docs = "sql-table")]
    pub struct TableStmt {
        #[prefix(TABLE)]
        pub relation: crate::ast::shared::names::RelationExpr,
    }
}

recursa::ast_node! {
    /// gram.y `set_quantifier: ALL | DISTINCT | /*EMPTY*/`, the present forms.
    /// `DISTINCT` is the default and changes nothing; `ALL` keeps duplicates.
    #[derive(Debug)]
    pub enum SetQuantifier {
        #[token(ALL)]
        All,
        #[token(DISTINCT)]
        Distinct,
    }
}

recursa::ast_node! {
    /// `UNION [ALL | DISTINCT]`. The keyword is on the node and not on the
    /// optional field, so the operator is never empty.
    #[derive(Debug)]
    #[prefix(UNION)]
    #[meta(docs = "sql-union")]
    pub struct UnionOp {
        pub quantifier: Option<SetQuantifier>,
    }
}

recursa::ast_node! {
    /// `EXCEPT [ALL | DISTINCT]`.
    #[derive(Debug)]
    #[prefix(EXCEPT)]
    #[meta(docs = "sql-except")]
    pub struct ExceptOp {
        pub quantifier: Option<SetQuantifier>,
    }
}

recursa::ast_node! {
    /// `INTERSECT [ALL | DISTINCT]`.
    #[derive(Debug)]
    #[prefix(INTERSECT)]
    #[meta(docs = "sql-intersect")]
    pub struct IntersectOp {
        pub quantifier: Option<SetQuantifier>,
    }
}

recursa::ast_node! {
    /// gram.y `SelectStmt`: `select_no_parens` with its `with_clause` forms, the
    /// query every subquery position accepts (`(WITH ... SELECT ... ORDER BY 1)`).
    /// The statement level keeps its `with_clause` factored in
    /// `WithStatement`, because there the CTE list is also the prefix of
    /// `INSERT`, `UPDATE`, `DELETE` and `MERGE`.
    #[derive(Debug)]
    #[validate(crate::ast::validation::query_with)]
    // `DO (SELECT 1)` is a query in parentheses, not a list of one rule action
    // ([`crate::ast::ddl::rule::RuleActionStmt`]).
    #[parse(lr_conflict(
        action = reduce,
        against = ast::ddl::rule::RuleActionStmt,
        lookahead = { RPAREN },
        expect = 1
    ))]
    #[parse(lr_conflict(
        action = reduce,
        against = ast::ddl::rule::RuleWithBody,
        lookahead = { RPAREN },
        expect = 1
    ))]
    pub struct Subquery {
        #[pretty(break_after = soft)]
        pub with: Option<crate::ast::shared::with_clause::WithClause>,
        pub body: QueryBody,
    }
}

recursa::ast_node! {
    /// gram.y `select_no_parens` without `with_clause`: a `select_clause`
    /// followed by `opt_sort_clause`, `opt_select_limit` and
    /// `opt_for_locking_clause`. The tails apply to the whole set-operation
    /// chain and belong to no `simple_select` member, so
    /// `SELECT 1 UNION SELECT 2 ORDER BY 1` sorts the union.
    #[derive(Debug)]
    #[validate(crate::ast::validation::query_options)]
    #[meta(name = "Query", description = "Retrieve or compute rows, with no WITH clause in front.")]
    pub struct QueryBody {
        pub clause: SelectClause,
        #[pretty(break_before = soft)]
        pub order_by: Option<boxed!(crate::ast::dml::select::OrderByClause)>,
        /// The LIMIT / OFFSET / FETCH FIRST tail and the locking clause, in either
        /// of gram.y's two orders.
        #[pretty(break_before = soft)]
        pub limit_locking: Option<boxed!(crate::ast::dml::select::LimitLockingClause)>,
    }
}

impl<'input> QueryBody<'input> {
    /// The `select_limit` tail, wherever it stands relative to the locking
    /// clause.
    pub fn limit_offset(&self) -> Option<&crate::ast::dml::select::LimitOffsetClause<'input>> {
        self.limit_locking.as_deref()?.limit_offset()
    }

    /// The locking items, in source order. Empty for no locking clause and
    /// for `FOR READ ONLY`.
    pub fn locking_items(&self) -> &[crate::ast::dml::select::ForUpdateClause<'input>] {
        self.limit_locking
            .as_deref()
            .and_then(|tail| tail.locking())
            .map_or(&[], |locking| locking.items())
    }
}

recursa::ast_node! {
    /// gram.y `select_with_parens` (gram.y:12682):
    ///
    /// ```text
    /// select_with_parens: '(' select_no_parens ')' | '(' select_with_parens ')'
    /// ```
    ///
    /// The second production needs no separate variant here: [`Subquery`] is
    /// `select_no_parens`, and its `select_clause` admits a further
    /// `SelectWithParens`, so `((SELECT 1))` reduces through this one rule.
    ///
    /// This is the single nonterminal that [`SelectClause`] and gram.y's
    /// `simple_select` share. gram.y factors it for the same reason
    /// (gram.y:12658): spelling the parenthesized query once is what stops the
    /// two from carrying duplicate copies of every production below them.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct SelectWithParens {
        /// A query too wide for the line starts on the line after `(`, one
        /// level in, and `)` is on its own line.
        pub inner: boxed!(Subquery),
    }
}

recursa::ast_node! {
    /// gram.y `select_clause: simple_select | select_with_parens`
    /// (gram.y:12757), with `simple_select`'s productions (gram.y:12790) as
    /// variants, the way [`crate::ast::shared::expr::Expr`] holds `c_expr`'s.
    ///
    /// A set operation is an ordinary left-recursive rule, as it is in gram.y:
    /// `select_clause UNION set_quantifier select_clause` (gram.y:12844-12854).
    /// The declared precedence of `crate::tokens` decides a chain, level for
    /// level with gram.y:830-831 `%left UNION EXCEPT` and `%left INTERSECT`:
    /// `INTERSECT` binds tighter, and every operator associates to the left.
    /// `a INTERSECT b UNION c` is `(a INTERSECT b) UNION c`, `a UNION b
    /// INTERSECT c` is `a UNION (b INTERSECT c)`, and `a UNION b EXCEPT c` is
    /// `(a UNION b) EXCEPT c`. The tree is PostgreSQL's `SetOperationStmt`
    /// tree, so a consumer never regroups a chain. Only parentheses override
    /// it, and they are explicit as [`SelectClause::Parens`].
    ///
    /// Each operator is a Node, so its rule ends in no terminal of its own and
    /// carries the level of its keyword through `#[parse(prec = ...)]`.
    ///
    /// The right operand is a `select_clause`, never a sorted or limited
    /// query: `opt_sort_clause` and the other tails belong to [`QueryBody`].
    ///
    /// The Node opens no group: the breaks around a set operator and the
    /// clause breaks of each `SELECT` belong to the query around them
    /// ([`QueryBody`]), so they break together.
    #[derive(Debug)]
    #[pretty(group = none)]
    #[meta(docs = "queries-union")]
    pub enum SelectClause {
        /// gram.y:12844 `select_clause UNION set_quantifier select_clause`.
        #[parse(prec = UNION)]
        Union(
            boxed!(Self),
            #[pretty(break_before = soft, break_after = soft)] UnionOp,
            boxed!(Self),
        ),
        /// gram.y:12852 `select_clause EXCEPT set_quantifier select_clause`.
        #[parse(prec = EXCEPT)]
        Except(
            boxed!(Self),
            #[pretty(break_before = soft, break_after = soft)] ExceptOp,
            boxed!(Self),
        ),
        /// gram.y:12848 `select_clause INTERSECT set_quantifier select_clause`.
        #[parse(prec = INTERSECT)]
        Intersect(
            boxed!(Self),
            #[pretty(break_before = soft, break_after = soft)] IntersectOp,
            boxed!(Self),
        ),
        /// gram.y:12791 `SELECT opt_all_clause opt_target_list ...` and its
        /// `distinct_clause` twin.
        Select(boxed!(SelectStmt)),
        /// gram.y `simple_select: values_clause`.
        Values(ValuesBody),
        /// gram.y `simple_select: TABLE relation_expr`.
        Table(TableStmt),
        /// gram.y:12759 `select_clause: select_with_parens`.
        ///
        /// A completed `select_with_parens` can reduce here or to
        /// [`Expr::SubSelect`], gram.y:15391 `c_expr: select_with_parens`,
        /// wherever a rule admits both a query and an expression. gram.y
        /// settles that the same way everywhere, and says so: "as long as we
        /// can keep absorbing parentheses into the sub-SELECT, we will do so,
        /// and only when it's no longer possible to do that will we decide
        /// that parens belong to the expression" (gram.y 12658-12666). It
        /// gets that by giving the conflicting productions `%prec UMINUS`,
        /// below the precedence of `)`, so `)` shifts into
        /// `select_with_parens: '(' select_no_parens ')' | '(' select_with_parens
        /// ')'` (gram.y 12682-12686). pgtk-sql leaves `)` unlevelled
        /// (`crate::tokens`) and authors the same verdict here: the query
        /// reduction wins, and an expression keeps the parens only where no
        /// query can.
        ///
        /// Two cells carry that one verdict, and the end marker carries it
        /// by declaration order. `)` is a cell in every build. `RETURNING`
        /// is a cell only from 16, so its declaration carries the version
        /// gate.
        ///
        /// [`Expr::SubSelect`]: crate::ast::shared::expr::Expr::SubSelect
        #[parse(lr_conflict(
        action = reduce,
        against = ast::shared::expr::Expr,
        lookahead = { RPAREN },
        expect = 1
    ))]
        // The `RETURNING` cell exists from 16, where the SQL/JSON
        // constructors arrive: `JSON_ARRAY '(' select_no_parens
        // json_format_clause_opt json_output_clause_opt ')'` (REL_16_15 gram.y
        // 15614-15619) is the one position that admits both a query and an
        // expression list, and `json_output_clause_opt: RETURNING Typename
        // json_format_clause_opt` (REL_16_15 gram.y 16392) continues both with
        // `RETURNING`. So `JSON_ARRAY((SELECT 1) RETURNING jsonb)` puts
        // `RETURNING` after a completed `select_with_parens` while both
        // reductions stand. Before 16 there is no SQL/JSON constructor
        // (research, PostgreSQL 16, "Queries and expressions"; commit
        // 7081ac46a), no other position admits a query and an expression and
        // then `RETURNING`, and the cell is absent.
        #[config_attr(since = pg16, parse(lr_conflict(
        action = reduce,
        against = ast::shared::expr::Expr,
        lookahead = { RETURNING },
        expect = 1
    )))]
        Parens(SelectWithParens),
    }
}
