//! TYPE  DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::ddl::operator::AlterOperatorSetOptions;
use crate::ast::ddl::role::DefList;
use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// A single column in `CREATE TYPE name AS (col_list)` — Postgres'
    /// `TableFuncElement`: `ColId Typename [COLLATE name]`.
    #[derive(Debug)]
    #[meta(docs = "sql-createtype: attribute_name; sql-createtype: data_type")]
    pub struct CompositeTypeColumn {
        pub name: crate::tokens::ColId,
        pub type_name: CastType,
        pub collate: Option<CompositeTypeCollate>,
    }
}

recursa::ast_node! {
    /// `COLLATE name` clause on a composite-type column.
    #[derive(Debug)]
    #[meta(docs = "sql-createtype: collation")]
    pub struct CompositeTypeCollate {
        #[prefix(COLLATE)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `AS (col_list)` — composite-type definition body.
    #[derive(Debug)]
    #[prefix(AS LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "rowtypes-declaring")]
    pub struct CreateTypeComposite {
        #[sep(COMMA)]
        pub columns: zero_or_many!(CompositeTypeColumn),
    }
}

recursa::ast_node! {
    /// `AS ENUM ('label', ...)` — enum-type definition body. The label list may
    /// be empty (Postgres allows `AS ENUM ()` to create a shell-only enum).
    #[derive(Debug)]
    #[prefix(AS ENUM LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-createtype-enum")]
    pub struct CreateTypeEnum {
        #[sep(COMMA)]
        pub labels: zero_or_many!(crate::ast::shared::expr::Sconst),
    }
}

recursa::ast_node! {
    /// `AS RANGE (def_list)` — range-type definition body.
    #[derive(Debug)]
    #[meta(docs = "sql-createtype-range")]
    pub struct CreateTypeRange {
        #[prefix(AS RANGE)]
        pub definition: DefList,
    }
}

recursa::ast_node! {
    /// The body of a `CREATE TYPE name ‹body›` statement.
    ///
    /// Variant ordering: multi-keyword forms (`AS ENUM`, `AS RANGE`) before
    /// `Composite` (`AS` + paren list) so the longer match wins. `Base` is the
    /// `(def_list)` form (no `AS`); it begins with `(` and so cannot collide
    /// with the `AS …` variants.
    #[derive(Debug)]
    pub enum CreateTypeBody {
        Enum(CreateTypeEnum),
        Range(CreateTypeRange),
        Composite(CreateTypeComposite),
        Base(DefList),
    }
}

recursa::ast_node! {
    /// `CREATE TYPE name [body]`.
    ///
    /// - `CREATE TYPE name` — shell type
    /// - `CREATE TYPE name AS (col_list)` — composite
    /// - `CREATE TYPE name AS ENUM (labels)` — enum
    /// - `CREATE TYPE name AS RANGE (def_list)` — range
    /// - `CREATE TYPE name (def_list)` — base type
    ///
    /// The name is gram.y `any_name`, but the action of the composite form
    /// reads it with `makeRangeVarFromAnyName` (REL_17_11 gram.y 6299), which
    /// rejects a name of more than three parts. So a name of four parts or
    /// more takes no composite body (issue #50).
    #[derive(Debug)]
    #[meta(description = "Define a new data type.", docs = "sql-createtype")]
    pub struct CreateTypeStmt {
        #[prefix(CREATE TYPE)]
        pub target: CreateTypeTarget,
    }
}

recursa::ast_node! {
    /// The name and the body of `CREATE TYPE`, split on the length of the
    /// name.
    ///
    /// Variant ordering: both start with the same three name parts; `Long`
    /// takes the `.` after the third.
    #[derive(Debug)]
    pub enum CreateTypeTarget {
        Long(CreateLongType),
        Short(CreateShortType),
    }
}

recursa::ast_node! {
    /// `CREATE TYPE name [body]` with a name of at most three parts: every
    /// body.
    #[derive(Debug)]
    pub struct CreateShortType {
        pub name: QualifiedName,
        pub body: Option<CreateTypeBody>,
    }
}

recursa::ast_node! {
    /// `CREATE TYPE name [body]` with a name of four parts or more: no
    /// composite body.
    #[derive(Debug)]
    pub struct CreateLongType {
        pub name: crate::ast::shared::names::LongAnyName,
        pub body: Option<CreateLongTypeBody>,
    }
}

recursa::ast_node! {
    /// The bodies of `CREATE TYPE` whose action reads the name as an
    /// `any_name` list: every body but the composite one.
    ///
    /// Variant ordering: as in [`CreateTypeBody`].
    #[derive(Debug)]
    pub enum CreateLongTypeBody {
        Enum(CreateTypeEnum),
        Range(CreateTypeRange),
        Base(DefList),
    }
}

recursa::ast_node! {
    /// `DROP TYPE [IF EXISTS] type [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP TYPE)]
    #[meta(description = "Remove a data type.", docs = "sql-droptype")]
    pub struct DropTypeStmt {
        pub if_exists: Option<IfExists>,
        pub types: TypeNameList,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `RENAME ATTRIBUTE old TO new [CASCADE | RESTRICT]` — Postgres'
    /// `RenameStmt` branch for composite-type attribute renames.
    #[derive(Debug)]
    #[meta(docs = "sql-altertype: RENAME ATTRIBUTE")]
    pub struct AlterTypeRenameAttribute {
        #[prefix(RENAME ATTRIBUTE)]
        pub old_name: crate::tokens::ColId,
        #[prefix(TO)]
        pub new_name: crate::tokens::ColId,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `RENAME VALUE old_value TO new_value` — Postgres' `AlterEnumStmt`
    /// branch for renaming enum values. Both literals are string literals.
    #[derive(Debug)]
    #[meta(docs = "sql-altertype: RENAME VALUE")]
    pub struct AlterTypeRenameValue {
        #[prefix(RENAME VALUE)]
        pub old_value: crate::ast::shared::expr::Sconst,
        #[prefix(TO)]
        pub new_value: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// `BEFORE 'value'` or `AFTER 'value'` — neighbor anchor on
    /// `ALTER TYPE name ADD VALUE`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertype: neighbor_enum_value")]
    pub enum AlterEnumValuePosition {
        Before(AlterEnumValueBefore),
        After(AlterEnumValueAfter),
    }
}

recursa::ast_node! {
    /// `BEFORE 'neighbor'` — neighbour anchor on
    /// `ALTER TYPE name ADD VALUE ... BEFORE 'neighbor'`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertype: neighbor_enum_value")]
    pub struct AlterEnumValueBefore {
        #[prefix(BEFORE)]
        pub neighbor: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// `AFTER 'neighbor'` — neighbour anchor on
    /// `ALTER TYPE name ADD VALUE ... AFTER 'neighbor'`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertype: neighbor_enum_value")]
    pub struct AlterEnumValueAfter {
        #[prefix(AFTER)]
        pub neighbor: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// `ADD VALUE [IF NOT EXISTS] 'val' [{BEFORE|AFTER} 'neighbour']` —
    /// Postgres' `AlterEnumStmt` ADD VALUE branch.
    #[derive(Debug)]
    #[prefix(ADD VALUE)]
    #[meta(docs = "sql-altertype: ADD VALUE")]
    pub struct AlterTypeAddValue {
        pub if_not_exists: Option<IfNotExists>,
        pub new_value: crate::ast::shared::expr::Sconst,
        pub position: Option<AlterEnumValuePosition>,
    }
}

recursa::ast_node! {
    /// `ADD ATTRIBUTE column_def [CASCADE | RESTRICT]` — one `alter_type_cmd`
    /// in Postgres. `column_def` is modelled as the same `CompositeTypeColumn`
    /// used by `CREATE TYPE name AS (...)` (Postgres' `TableFuncElement`):
    /// `name typename [COLLATE qualified_name]`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertype: ADD ATTRIBUTE")]
    pub struct AlterTypeAddAttribute {
        #[prefix(ADD ATTRIBUTE)]
        pub column: CompositeTypeColumn,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `DROP ATTRIBUTE [IF EXISTS] name [CASCADE | RESTRICT]` — one
    /// `alter_type_cmd` in Postgres.
    #[derive(Debug)]
    #[prefix(DROP ATTRIBUTE)]
    #[meta(docs = "sql-altertype: DROP ATTRIBUTE")]
    pub struct AlterTypeDropAttribute {
        pub if_exists: Option<IfExists>,
        pub name: crate::tokens::ColId,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `[SET DATA]` modifier preceding `TYPE` in
    /// `ALTER ATTRIBUTE name [SET DATA] TYPE typename`. Postgres'
    /// `opt_set_data`.
    #[derive(Debug)]
    pub enum SetDataClause {
        #[token(SET DATA)]
        Value,
    }
}

recursa::ast_node! {
    /// `ALTER ATTRIBUTE name [SET DATA] TYPE typename [COLLATE qual] [CASCADE
    /// | RESTRICT]` — one `alter_type_cmd` in Postgres. The typename uses the
    /// same `CastType` enum as `CREATE TYPE name AS (col_list)` column types.
    /// The optional `COLLATE` clause reuses [`CompositeTypeCollate`] (Postgres'
    /// `opt_collate_clause` — `COLLATE any_name`).
    #[derive(Debug)]
    #[meta(docs = "sql-altertype: ALTER ATTRIBUTE ... SET DATA TYPE")]
    pub struct AlterTypeAlterAttribute {
        #[prefix(ALTER ATTRIBUTE)]
        pub name: crate::tokens::ColId,
        pub set_data: Option<SetDataClause>,
        #[prefix(TYPE)]
        pub type_name: CastType,
        pub collate: Option<CompositeTypeCollate>,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// One `alter_type_cmd` in Postgres — an `ADD ATTRIBUTE`, `DROP ATTRIBUTE`,
    /// or `ALTER ATTRIBUTE` action on `ALTER TYPE name action [, action ...]`.
    ///
    /// Variant ordering: each variant has a distinct leading keyword (`ADD`,
    /// `DROP`, `ALTER`) followed by `ATTRIBUTE`. Order is for clarity.
    #[derive(Debug)]
    pub enum AlterTypeCmd {
        AddAttribute(AlterTypeAddAttribute),
        DropAttribute(AlterTypeDropAttribute),
        AlterAttribute(AlterTypeAlterAttribute),
    }
}

recursa::ast_node! {
    /// One or more comma-separated `alter_type_cmd`s — Postgres'
    /// `alter_type_cmds` non-terminal.
    #[derive(Debug)]
    pub struct AlterTypeCmdList {
        #[sep(COMMA)]
        pub cmds: one_or_many!(AlterTypeCmd),
    }
}

recursa::ast_node! {
    /// One action on `ALTER TYPE any_name action` — covers Postgres'
    /// `RenameStmt` (RENAME TO, RENAME ATTRIBUTE), `AlterOwnerStmt`
    /// (OWNER TO), `AlterObjectSchemaStmt` (SET SCHEMA), `AlterTypeStmt`
    /// (SET (...)), `AlterEnumStmt` (ADD VALUE, RENAME VALUE), and
    /// `alter_type_cmds` (ADD/DROP/ALTER ATTRIBUTE, comma-separated).
    ///
    /// Variant ordering: variants with two-keyword prefixes go before
    /// single-keyword variants that share the same first token.
    /// `RENAME ATTRIBUTE` / `RENAME VALUE` (two tokens) before `RENAME TO`
    /// (also two tokens — distinct second). `SET SCHEMA` / `SET (` (the
    /// def-list form starts with `SET LPAREN`) — distinct second tokens.
    /// `ADD VALUE` (two tokens) before `Cmds` (which can start with `ADD
    /// ATTRIBUTE`).
    #[derive(Debug)]
    pub enum AlterTypeAction {
        RenameAttribute(AlterTypeRenameAttribute),
        RenameValue(AlterTypeRenameValue),
        Rename(RenameTo),
        Owner(OwnerTo),
        SetSchema(SetSchemaClause),
        /// gram.y `AlterTypeStmt: ALTER TYPE_P any_name SET '('
        /// operator_def_list ')'` (REL_17_11 gram.y 10274): the list of
        /// `ALTER OPERATOR ... SET`, whose value is optional only from 17
        /// (issue #58).
        SetDef(AlterOperatorSetOptions),
        AddValue(AlterTypeAddValue),
        Cmds(AlterTypeCmdList),
    }
}

recursa::ast_node! {
    /// `ALTER TYPE any_name action` — Postgres' `AlterTypeStmt` /
    /// `AlterEnumStmt` / `RenameStmt` / `AlterOwnerStmt` /
    /// `AlterObjectSchemaStmt` branches for types, plus the composite-type
    /// `alter_type_cmds` set (ADD/DROP/ALTER ATTRIBUTE, comma-separated).
    ///
    /// The name is gram.y `any_name`, but the actions of `alter_type_cmds`
    /// and `RENAME ATTRIBUTE` read it with `makeRangeVarFromAnyName`
    /// (REL_17_11 gram.y 3227 and 9857), which rejects a name of more than
    /// three parts. So a name of four parts or more takes neither (issue
    /// #50).
    #[derive(Debug)]
    #[meta(description = "Change the definition of a data type.", docs = "sql-altertype")]
    pub struct AlterTypeStmt {
        #[prefix(ALTER TYPE)]
        pub target: AlterTypeTarget,
    }
}

recursa::ast_node! {
    /// The name and the action of `ALTER TYPE`, split on the length of the
    /// name.
    ///
    /// Variant ordering: both start with the same three name parts; `Long`
    /// takes the `.` after the third.
    #[derive(Debug)]
    pub enum AlterTypeTarget {
        Long(AlterLongType),
        Short(AlterShortType),
    }
}

recursa::ast_node! {
    /// `ALTER TYPE name action` with a name of at most three parts: every
    /// action.
    #[derive(Debug)]
    pub struct AlterShortType {
        pub name: QualifiedName,
        pub action: AlterTypeAction,
    }
}

recursa::ast_node! {
    /// `ALTER TYPE name action` with a name of four parts or more: no
    /// attribute action.
    #[derive(Debug)]
    pub struct AlterLongType {
        pub name: crate::ast::shared::names::LongAnyName,
        pub action: AlterLongTypeAction,
    }
}

recursa::ast_node! {
    /// The actions of `ALTER TYPE` whose action reads the name as an
    /// `any_name` list: every action but `RENAME ATTRIBUTE` and the
    /// `alter_type_cmds`.
    ///
    /// Variant ordering: as in [`AlterTypeAction`].
    #[derive(Debug)]
    pub enum AlterLongTypeAction {
        RenameValue(AlterTypeRenameValue),
        Rename(RenameTo),
        Owner(OwnerTo),
        SetSchema(SetSchemaClause),
        /// gram.y `AlterTypeStmt: ALTER TYPE_P any_name SET '('
        /// operator_def_list ')'` (REL_17_11 gram.y 10274): the list of
        /// `ALTER OPERATOR ... SET`, whose value is optional only from 17
        /// (issue #58).
        SetDef(AlterOperatorSetOptions),
        AddValue(AlterTypeAddValue),
    }
}
