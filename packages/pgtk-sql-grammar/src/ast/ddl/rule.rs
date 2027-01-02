//! RULE DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::session::notify::NotifyStmt;
use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// Rule event — Postgres' `event` rule (a strict subset of trigger events):
    /// `SELECT | INSERT | UPDATE | DELETE`.
    #[derive(Debug)]
    #[meta(docs = "sql-createrule: event")]
    pub enum RuleEvent {
        #[token(SELECT)]
        Select,
        #[token(INSERT)]
        Insert,
        #[token(UPDATE)]
        Update,
        #[token(DELETE)]
        Delete,
    }
}

recursa::ast_node! {
    /// `INSTEAD | ALSO` — Postgres' `opt_instead`. Either keyword is optional;
    /// when absent the rule fires alongside the original command (`ALSO`).
    #[derive(Debug)]
    #[meta(docs = "sql-createrule: INSTEAD; sql-createrule: ALSO")]
    pub enum RuleInsteadAlso {
        #[token(INSTEAD)]
        Instead,
        #[token(ALSO)]
        Also,
    }
}

recursa::ast_node! {
    /// `WHERE expr` clause on a rule. Postgres allows any `a_expr`.
    #[derive(Debug)]
    #[meta(docs = "sql-createrule: condition")]
    pub struct RuleWhereClause {
        #[prefix(WHERE)]
        pub expr: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// A single statement that may appear as a rule action — gram.y
    /// `RuleActionStmt`: `SelectStmt`, `InsertStmt`, `UpdateStmt`, `DeleteStmt`
    /// or `NotifyStmt`. gram.y gives the three DML statements an
    /// `opt_with_clause` and `SelectStmt` its `with_clause`; pgtk-sql factors that
    /// prefix once as `With`, so a `WITH`-led action is decided after the CTE
    /// list.
    ///
    /// Each variant boxes its underlying statement type so the parent
    /// `RuleActions::Single` enum stays small. We reuse the existing statement
    /// AST types directly.
    ///
    /// `DO (SELECT 1)` is a query in parentheses, and not a list of one action:
    /// gram.y shifts the `)` into `select_with_parens`, so that `DO (SELECT 1)
    /// UNION SELECT 2` is one query. A `;` in the parentheses makes a list.
    #[derive(Debug)]
    pub enum RuleActionStmt {
        Query(boxed!(crate::ast::dml::values::QueryBody)),
        With(boxed!(RuleWithAction)),
        Insert(boxed!(crate::ast::dml::insert::InsertStmt)),
        Update(boxed!(crate::ast::dml::update::UpdateStmt)),
        Delete(boxed!(crate::ast::dml::delete::DeleteStmt)),
        Notify(NotifyStmt),
    }
}

recursa::ast_node! {
    /// gram.y `with_clause` followed by the rule action it prefixes: a query
    /// (`select_no_parens`), `insert_rest`, `update` or `delete`. `MERGE` is
    /// not a rule action in gram.y, so this is not `WithStatement`.
    #[derive(Debug)]
    pub struct RuleWithAction {
        pub with_clause: crate::ast::shared::with_clause::WithClause,
        pub body: RuleWithBody,
    }
}

recursa::ast_node! {
    /// The statement after a rule action's `WITH` clause.
    ///
    /// Variant ordering: `Query` leads with `SELECT`, `VALUES`, `TABLE` or `(`; the
    /// three DML variants have disjoint leading keywords.
    #[derive(Debug)]
    pub enum RuleWithBody {
        Query(boxed!(crate::ast::dml::values::QueryBody)),
        Insert(boxed!(crate::ast::dml::insert::InsertStmt)),
        Update(boxed!(crate::ast::dml::update::UpdateStmt)),
        Delete(boxed!(crate::ast::dml::delete::DeleteStmt)),
    }
}

recursa::ast_node! {
    /// Rule actions — Postgres' `RuleActionList`:
    /// `NOTHING | RuleActionStmt | '(' RuleActionMulti ')'`.
    ///
    /// Variant ordering: distinct first tokens (`NOTHING` keyword, `(` punct, or
    /// statement-leading keyword) so disambiguation is unambiguous.
    #[derive(Debug)]
    #[meta(docs = "sql-createrule: command")]
    pub enum RuleActions {
        #[token(NOTHING)]
        Nothing,
        /// `'(' stmt; stmt; … ')'`.
        Multi(RuleActionList),
        Single(boxed!(RuleActionStmt)),
    }
}

recursa::ast_node! {
    /// gram.y `'(' RuleActionMulti ')'`: actions with `;` between them. Each
    /// one can be empty (`RuleActionStmtOrEmpty`), so `(; SELECT 1;; NOTIFY x;)`
    /// has two actions ([`RuleActionList::actions`]).
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct RuleActionList {
        /// Each action that a `;` ends.
        #[pretty(break_after = hard)]
        pub ended: zero_or_many!(EndedRuleAction),
        /// The action after the last `;`.
        pub last: Option<RuleActionStmt>,
    }
}

recursa::ast_node! {
    /// `[action] ;` in a [`RuleActionList`].
    #[derive(Debug)]
    #[suffix(SEMI)]
    #[pretty(group = none)]
    pub struct EndedRuleAction {
        pub action: Option<RuleActionStmt>,
    }
}

impl<'input> RuleActionList<'input> {
    /// The actions, without the empty ones.
    pub fn actions(&self) -> impl Iterator<Item = &RuleActionStmt<'input>> {
        let ended = self.ended.iter().filter_map(|ended| ended.action.as_ref());
        ended.chain(&self.last)
    }
}

recursa::ast_node! {
    /// Required `DO [INSTEAD | ALSO] actions` tail of a `CREATE RULE` statement.
    ///
    /// The `DO` keyword belongs to this required wrapper rather than either child:
    /// attaching it to the optional modifier would make `DO` optional, while
    /// attaching it to `actions` would place it after the modifier.
    #[derive(Debug)]
    #[prefix(DO)]
    pub struct RuleDoClause {
        pub instead_also: Option<RuleInsteadAlso>,
        pub actions: RuleActions,
    }
}

recursa::ast_node! {
    /// `CREATE [OR REPLACE] RULE name AS ON event TO qualified_name [WHERE expr]
    /// DO [INSTEAD|ALSO] RuleActionList` — Postgres' `RuleStmt`.
    #[derive(Debug)]
    #[meta(description = "Define a new rewrite rule.", docs = "sql-createrule")]
    pub struct CreateRuleStmt {
        #[prefix(CREATE)]
        #[suffix(RULE)]
        #[presence(OR REPLACE)]
        pub or_replace: bool,
        pub name: crate::tokens::ColId,
        #[prefix(AS ON)]
        pub event: RuleEvent,
        #[prefix(TO)]
        pub table: QualifiedName,
        pub where_clause: Option<RuleWhereClause>,
        pub do_clause: RuleDoClause,
    }
}

recursa::ast_node! {
    /// `DROP RULE [IF EXISTS] name ON table [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP RULE)]
    #[meta(description = "Remove a rewrite rule.", docs = "sql-droprule")]
    pub struct DropRuleStmt {
        pub if_exists: Option<IfExists>,
        pub name: crate::tokens::ColId,
        #[prefix(ON)]
        pub table: crate::ast::shared::names::AnyName,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `ALTER RULE name ON qualified_name RENAME TO new` — Postgres'
    /// `RenameStmt` branch for rules. Rules have no OWNER / SET SCHEMA
    /// actions in gram.y, so RENAME is the only branch.
    #[derive(Debug)]
    #[meta(description = "Change the definition of a rule.", docs = "sql-alterrule")]
    pub struct AlterRuleStmt {
        #[prefix(ALTER RULE)]
        pub name: crate::tokens::ColId,
        #[prefix(ON)]
        pub table: QualifiedName,
        pub rename_to: RenameTo,
    }
}
