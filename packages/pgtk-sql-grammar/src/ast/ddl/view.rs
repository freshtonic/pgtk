/// CREATE VIEW and DROP VIEW statement AST.
///
/// `CREATE [OR REPLACE] [TEMP|TEMPORARY] [RECURSIVE] VIEW name [(cols)] AS query`
/// `DROP VIEW [IF EXISTS] name`
use crate::ast::ddl::sequence::CreatePersistence;
use crate::ast::ddl::table::AlterTableCmds;
use crate::ast::dml::values::Subquery;
use crate::ast::shared::flags::DropBehavior;
use crate::ast::shared::names::QualifiedName;
// ---------------------------------------------------------------------------
// Additional imports for the ALTER/DROP types appended to this file as part
// of the DDL physical-extraction migration. Glob imports keep cross-batch
// type references resolvable regardless of migration order; a polish pass
// will tighten these once the migration completes.
#[allow(unused_imports)]
use crate::ast::shared::expr::*;
#[allow(unused_imports)]
use crate::ast::shared::flags::*;
#[allow(unused_imports)]
use crate::ast::shared::names::*;
#[allow(unused_imports)]
use crate::ast::shared::numbers::*;
// ---------------------------------------------------------------------------

recursa::ast_node! {
    /// CREATE VIEW statement.
    /// gram.y `ViewStmt: CREATE OptTemp VIEW ... | CREATE OR REPLACE OptTemp
    /// VIEW ...`. The optional keywords are plain presences so they inline into
    /// this rule, as gram.y spells them; a presence with a fixed token attached
    /// to it lowers to its own nonterminal, which has to be reduced before the
    /// `TEMP` that `CREATE TEMP TABLE` shifts.
    ///
    /// gram.y has no access method on a view (issue #57). A `RECURSIVE` view
    /// has a column list, and its action rejects `WITH CHECK OPTION`
    /// (REL_17_11 gram.y 11206-11243; REL_14_24 gram.y `ViewStmt`), so the
    /// recursive form is its own body (issues #55 and #57).
    #[derive(Debug)]
    #[prefix(CREATE)]
    #[meta(description = "Define a new view.", docs = "sql-createview")]
    pub struct CreateViewStmt {
        #[presence(OR REPLACE)]
        pub or_replace: bool,
        /// gram.y `OptTemp`. PostgreSQL refuses `UNLOGGED` when it executes the
        /// statement, not when it parses it.
        pub persistence: Option<CreatePersistence>,
        pub body: CreateViewBody,
    }
}

recursa::ast_node! {
    /// The part of `CREATE VIEW` after `OptTemp`.
    ///
    /// Variant ordering: `Recursive` starts with `RECURSIVE`, `Plain` with
    /// `VIEW`.
    #[derive(Debug)]
    pub enum CreateViewBody {
        Recursive(RecursiveViewBody),
        Plain(PlainViewBody),
    }
}

recursa::ast_node! {
    /// `RECURSIVE VIEW name (cols) [WITH (options)] AS query`.
    #[derive(Debug)]
    #[meta(docs = "sql-createview: RECURSIVE")]
    pub struct RecursiveViewBody {
        #[prefix(RECURSIVE VIEW)]
        pub name: QualifiedName,
        pub columns: CreateViewColumnList,
        /// Optional `WITH (option [= value], ...)` view options.
        pub with_options: Option<crate::ast::ddl::index::WithStorage>,
        #[prefix(AS)]
        pub query: Subquery,
    }
}

recursa::ast_node! {
    /// `VIEW name [(cols)] [WITH (options)] AS query [WITH CHECK OPTION]`.
    #[derive(Debug)]
    pub struct PlainViewBody {
        #[prefix(VIEW)]
        pub name: QualifiedName,
        pub columns: Option<CreateViewColumnList>,
        /// Optional `WITH (option [= value], ...)` view options such as
        /// `security_invoker`, `security_barrier`, `check_option`.
        pub with_options: Option<crate::ast::ddl::index::WithStorage>,
        #[prefix(AS)]
        pub query: Subquery,
        /// Optional `WITH [CASCADED|LOCAL] CHECK OPTION` trailer, used with
        /// updatable views to cascade predicate checks to underlying rows.
        pub check_option: Option<ViewCheckOption>,
    }
}

impl<'input> CreateViewStmt<'input> {
    /// The name of the view.
    pub fn name(&self) -> &QualifiedName<'input> {
        match &self.body {
            CreateViewBody::Recursive(body) => &body.name,
            CreateViewBody::Plain(body) => &body.name,
        }
    }

    /// Whether the view is `RECURSIVE`.
    pub fn recursive(&self) -> bool {
        matches!(self.body, CreateViewBody::Recursive(_))
    }

    /// The output-column list.
    pub fn columns(&self) -> Option<&CreateViewColumnList<'input>> {
        match &self.body {
            CreateViewBody::Recursive(body) => Some(&body.columns),
            CreateViewBody::Plain(body) => body.columns.as_ref(),
        }
    }

    /// The query.
    pub fn query(&self) -> &Subquery<'input> {
        match &self.body {
            CreateViewBody::Recursive(body) => &body.query,
            CreateViewBody::Plain(body) => &body.query,
        }
    }
}

recursa::ast_node! {
    /// Optional parenthesized, nonempty CREATE VIEW output-column list.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-createview: column_name")]
    pub struct CreateViewColumnList(
        /// gram.y `opt_column_list`: a `columnList` of `ColId` (REL_17_11 gram.y 4312-4322).
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(crate::tokens::ColId),
    );
}

recursa::ast_node! {
    /// `WITH [CASCADED | LOCAL] CHECK OPTION` trailer on CREATE VIEW.
    #[derive(Debug)]
    #[prefix(WITH)]
    #[suffix(CHECK OPTION)]
    #[meta(docs = "sql-createview: WITH [ CASCADED | LOCAL ] CHECK OPTION")]
    pub struct ViewCheckOption {
        pub mode: Option<ViewCheckMode>,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createview: LOCAL; sql-createview: CASCADED")]
    pub enum ViewCheckMode {
        #[token(CASCADED)]
        Cascaded,
        #[token(LOCAL)]
        Local,
    }
}

recursa::ast_node! {
    /// DROP VIEW statement:
    ///
    /// ```sql
    /// DROP VIEW [IF EXISTS] name [, name ...] [CASCADE | RESTRICT]
    /// ```
    #[derive(Debug)]
    #[prefix(DROP VIEW)]
    #[meta(description = "Remove a view.", docs = "sql-dropview")]
    pub struct DropViewStmt {
        #[presence(IF EXISTS)]
        pub if_exists: bool,
        #[sep(COMMA)]
        /// gram.y `any_name_list`: one or more names.
        pub names: one_or_many!(crate::ast::shared::names::AnyName),
        pub behavior: Option<DropBehavior>,
    }
}

// =========================================================================
// ALTER/DROP VIEW — appended from simple_stmts.rs during physical extraction.
// =========================================================================

recursa::ast_node! {
    /// `RENAME [COLUMN] old TO new` — Postgres' RenameStmt branch for renaming
    /// a view column. Used by ALTER VIEW / ALTER MATERIALIZED VIEW.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: RENAME")]
    pub struct RenameColumnClause {
        #[prefix(RENAME optional(COLUMN))]
        pub old_name: crate::tokens::ColId,
        #[prefix(TO)]
        pub new_name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// The action of `ALTER VIEW [IF EXISTS] name action`: the
    /// `alter_table_cmds`, or the view branches of `RenameStmt` and
    /// `AlterObjectSchemaStmt`.
    ///
    /// gram.y gives `ALTER VIEW` each `alter_table_cmd`. PostgreSQL refuses
    /// those that a view does not have when it executes the statement.
    ///
    /// Variant ordering: `RenameColumn` before `Rename`, because both start
    /// with `RENAME`. `SET SCHEMA` and the `SET` cmds part on the second token.
    #[derive(Debug)]
    pub enum AlterViewAction {
        RenameColumn(RenameColumnClause),
        Rename(RenameTo),
        SetSchema(SetSchemaClause),
        Cmds(AlterTableCmds),
    }
}

recursa::ast_node! {
    /// `ALTER VIEW [IF EXISTS] name action` — Postgres' `AlterTableStmt`
    /// branches that begin with `ALTER VIEW …`, plus the view branches of
    /// `RenameStmt` / `AlterObjectSchemaStmt` / `AlterOwnerStmt`.
    #[derive(Debug)]
    #[prefix(ALTER VIEW)]
    #[meta(description = "Change the definition of a view.", docs = "sql-alterview")]
    pub struct AlterViewStmt {
        pub if_exists: Option<IfExists>,
        pub name: QualifiedName,
        pub action: AlterViewAction,
    }
}
