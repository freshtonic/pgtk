//! PUBLICATION DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::ddl::role::{DefElem, DefList};
use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// Optional `(col, ...)` column-list on a publication table object —
    /// Postgres' `opt_column_list`.
    #[derive(Debug)]
    #[tok(LPAREN, this, RPAREN)]
    pub struct PublicationColumnList {
        #[sep(COMMA)]
        pub cols: one_or_many!(crate::tokens::ColId),
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `WHERE (a_expr)` row-filter on a publication table object —
    /// Postgres' `OptWhereClause`.
    #[derive(Debug)]
    pub struct PublicationWhereClause {
        #[tok(WHERE, LPAREN, this, RPAREN)]
        pub expr: boxed!(Expr),
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `TABLE [ONLY] name [*] [(cols)] [WHERE (expr)]` — the `TABLE`-prefixed
    /// publication object.
    #[derive(Debug)]
    pub struct PublicationObjTable {
        /// gram.y `PublicationObjSpec: TABLE relation_expr ...`.
        #[tok(TABLE, this)]
        pub relation: crate::ast::shared::names::RelationExpr,
        #[config(since = pg15)]
        pub columns: Option<PublicationColumnList>,
        #[config(since = pg15)]
        pub r#where: Option<PublicationWhereClause>,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `TABLES IN SCHEMA schema`: gram.y `PublicationObjSpec: TABLES IN_P
    /// SCHEMA ColId | TABLES IN_P SCHEMA CURRENT_SCHEMA` (REL_17_11 gram.y
    /// 10577-10589). It takes no column list (issue #58).
    #[derive(Debug)]
    pub struct PublicationObjTablesInSchema {
        #[tok(TABLES, IN, SCHEMA, this)]
        pub schema: PublicationSchemaName,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// The schema of a `TABLES IN SCHEMA` group: a `ColId`, or the keyword
    /// `CURRENT_SCHEMA`, which gram.y names in its own arms (REL_17_11 gram.y
    /// 10584 and 10637).
    #[derive(Debug)]
    pub enum PublicationSchemaName {
        #[tok(CURRENT_SCHEMA)]
        CurrentSchema,
        Name(crate::tokens::ColId),
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `ONLY`-prefixed continuation publication object (Postgres'
    /// `extended_relation_expr`-with-ONLY branch). Used after a `TABLE` or
    /// `TABLES IN SCHEMA` prefix; PG's `preprocess_pubobj_list` infers the
    /// object kind from the previous prefixed item at semantic time.
    #[derive(Debug)]
    pub struct PublicationObjOnly {
        /// `ONLY name` or `ONLY ( name )`; neither takes a `*`.
        pub relation: crate::ast::shared::names::OnlyRelation,
        #[config(since = pg15)]
        pub columns: Option<PublicationColumnList>,
        #[config(since = pg15)]
        pub r#where: Option<PublicationWhereClause>,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// Bare-name continuation publication object — `qualified_name [*]
    /// [(cols)] [WHERE (expr)]` with no leading keyword. Used after a
    /// `TABLE` / `TABLES IN SCHEMA` prefix; PG's `preprocess_pubobj_list`
    /// infers the object kind from the previous prefixed item at semantic
    /// time.
    #[derive(Debug)]
    pub struct PublicationObjBare {
        pub name: QualifiedName,
        #[presence(STAR)]
        pub star: bool,
        #[config(since = pg15)]
        pub columns: Option<PublicationColumnList>,
        #[config(since = pg15)]
        pub r#where: Option<PublicationWhereClause>,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// gram.y `pub_obj_list` (REL_17_11 gram.y 10567-10660), as
    /// `preprocess_pubobj_list` reads it (REL_17_11 gram.y 19370-19450).
    ///
    /// A bare name continues the group of the object before it: a table
    /// after `TABLE`, a schema after `TABLES IN SCHEMA`. The function rejects
    /// a list that starts with a bare name ("invalid publication object
    /// list"), and a schema continuation with a column list, a `WHERE`
    /// clause, `ONLY`, `*` or a qualified name. So the list is a chain of
    /// groups, each one opened by `TABLE` or `TABLES IN SCHEMA`, and a
    /// continuation has the shape of its group (issue #55).
    ///
    /// Variant ordering: `Table` starts with `TABLE`, `TablesInSchema` with
    /// `TABLES IN SCHEMA`.
    #[derive(Debug)]
    pub enum PublicationObjGroup {
        Table(boxed!(PublicationTableGroup)),
        #[config(since = pg15)]
        TablesInSchema(boxed!(PublicationSchemaGroup)),
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `TABLE relation [(cols)] [WHERE (expr)]` and the objects after it.
    #[derive(Debug)]
    pub struct PublicationTableGroup {
        pub table: PublicationObjTable,
        pub rest: Option<PublicationTableRest>,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `, next` after a table object.
    #[derive(Debug)]
    pub struct PublicationTableRest {
        #[tok(COMMA, this)]
        pub next: PublicationTableNext,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// The object after a table object: a new group, or a table that
    /// continues the group.
    ///
    /// Variant ordering: `Group` starts with `TABLE` or `TABLES IN SCHEMA`;
    /// `TABLES` is also a `ColId`, and the token after it decides.
    #[derive(Debug)]
    pub enum PublicationTableNext {
        #[config(since = pg15)]
        Group(PublicationObjGroup),
        Table(boxed!(PublicationTableContinuation)),
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// A table that continues a `TABLE` group, and the objects after it.
    #[derive(Debug)]
    pub struct PublicationTableContinuation {
        pub table: PublicationTableName,
        pub rest: Option<PublicationTableRest>,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// A continuation table: gram.y `PublicationObjSpec: ColId
    /// opt_column_list OptWhereClause | ColId indirection ... |
    /// extended_relation_expr ...`. The `CURRENT_SCHEMA` arm is no table
    /// ("invalid table name"), so it has no variant here.
    ///
    /// Variant ordering: `Only` starts with `ONLY`; `Bare` with a name.
    #[derive(Debug)]
    pub enum PublicationTableName {
        Only(PublicationObjOnly),
        Bare(PublicationObjBare),
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `TABLES IN SCHEMA schema` and the objects after it.
    #[derive(Debug)]
    pub struct PublicationSchemaGroup {
        pub schema: PublicationObjTablesInSchema,
        pub rest: Option<PublicationSchemaRest>,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `, next` after a schema object.
    #[derive(Debug)]
    pub struct PublicationSchemaRest {
        #[tok(COMMA, this)]
        pub next: PublicationSchemaNext,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// The object after a schema object: a new group, or a schema that
    /// continues the group.
    ///
    /// Variant ordering: as in [`PublicationTableNext`].
    #[derive(Debug)]
    pub enum PublicationSchemaNext {
        Group(PublicationObjGroup),
        Schema(boxed!(PublicationSchemaContinuation)),
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// A schema that continues a `TABLES IN SCHEMA` group, and the objects
    /// after it: gram.y `PublicationObjSpec: ColId opt_column_list
    /// OptWhereClause | CURRENT_SCHEMA` (REL_17_11 gram.y 10590 and 10637).
    #[derive(Debug)]
    pub struct PublicationSchemaContinuation {
        pub schema: PublicationSchemaName,
        pub rest: Option<PublicationSchemaRest>,
    }
}

#[cfg(not(feature = "since-pg19"))]
recursa::ast_node! {
    /// `FOR ALL TABLES` — Postgres' `CREATE PUBLICATION ... FOR ALL TABLES`.
    #[derive(Debug)]
    pub enum PublicationForAllTables {
        #[tok(FOR, ALL, TABLES)]
        Value,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `FOR pub_obj_list` — Postgres' `CREATE PUBLICATION ... FOR pub_obj_list`.
    #[derive(Debug)]
    #[tok(FOR, this)]
    pub struct PublicationForObjects {
        pub objects: PublicationObjGroup,
    }
}

recursa::ast_node! {
    /// The `FOR ...` clause on CREATE PUBLICATION.
    ///
    /// Variant ordering: `AllTables` (`FOR ALL TABLES`, 3 tokens) before
    /// `Objects` (`FOR pub_obj_list`, starts with `TABLE`/`TABLES`/ident)
    /// — longest match wins on the `FOR ALL TABLES` prefix.
    #[derive(Debug)]
    pub enum PublicationForClause {
        /// Removed in 19: gram.y replaces `FOR ALL TABLES` by `FOR
        /// pub_all_obj_type_list` (b73d13c:10781), which the `AllObjects`
        /// variant models. That variant exists only in a pg19 build, so this
        /// comment does not link to it.
        // A widening, not an addition (ADR 0010, `docs/minimum-version.md`):
        // `FOR ALL TABLES` parses in every version, so both arms only remove
        // and neither records. The gate for what 19 adds sits on the `EXCEPT`
        // clause, on `, ALL SEQUENCES` and on the `Sequences` arm.
        #[cfg(not(feature = "since-pg19"))]
        AllTables(PublicationForAllTables),
        /// Added in 19: `FOR pub_all_obj_type_list` (gram.y b73d13c:10781;
        /// research PostgreSQL 19, "Changes to existing statements").
        #[cfg(feature = "since-pg19")]
        AllObjects(PublicationForAllObjects),
        /// Added in 15: `FOR pub_obj_list` (research, PostgreSQL 15,
        /// "Changes to existing statements").
        // A widening (`docs/minimum-version.md`): 14 has `FOR TABLE
        // relation_expr_list`. The gates sit on what 15 adds: `TABLES IN
        // SCHEMA`, a second `TABLE`, the column list and the `WHERE` clause.
        #[cfg(feature = "since-pg15")]
        Objects(PublicationForObjects),
        /// Removed in 15: `FOR TABLE relation_expr_list` (REL_14_24 gram.y
        /// `publication_for_tables`), which `FOR pub_obj_list` replaces.
        #[config(before = pg15)]
        Tables(PublicationForTables),
    }
}

// Removed in 15: research, PostgreSQL 15, "Changes to existing statements".
// REL_14_24 gram.y `publication_for_tables: FOR TABLE relation_expr_list`.
#[cfg(not(feature = "since-pg15"))]
recursa::ast_node! {
    /// `FOR TABLE relation_expr [, ...]` on CREATE PUBLICATION before 15.
    #[derive(Debug)]
    #[tok(FOR, TABLE, this)]
    pub struct PublicationForTables {
        #[sep(COMMA)]
        pub relations: one_or_many!(crate::ast::shared::names::RelationExpr),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `FOR pub_all_obj_type_list` on CREATE PUBLICATION, added in 19.
    #[derive(Debug)]
    #[tok(FOR, this)]
    pub struct PublicationForAllObjects {
        /// Boxed so that `Statement` stays small.
        pub objects: boxed!(PublicationAllObjects),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// One more table of an `EXCEPT` list: `, [TABLE] relation_expr` — gram.y
    /// `pub_except_obj_list ',' opt_table PublicationExceptObjSpec`
    /// (b73d13c:10941).
    #[derive(Debug)]
    #[tok(COMMA, this)]
    pub struct PublicationExceptMore {
        #[presence(TABLE)]
        pub table: bool,
        pub relation: crate::ast::shared::names::RelationExpr,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `EXCEPT (TABLE relation_expr [, [TABLE] relation_expr ...])` — gram.y
    /// `opt_pub_except_clause` (b73d13c:10902). The first table needs
    /// `TABLE`; the others do not (commits fd366065e, 493f8c643, 5984ea868).
    #[derive(Debug)]
    #[tok(EXCEPT, LPAREN, TABLE, this, RPAREN)]
    pub struct PublicationExceptClause {
        pub first: crate::ast::shared::names::RelationExpr,
        pub more: zero_or_many!(PublicationExceptMore),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `ALL TABLES [EXCEPT (...)]` — the first arm of gram.y
    /// `PublicationAllObjSpec` (b73d13c:10907).
    #[derive(Debug)]
    #[tok(ALL, TABLES, this)]
    pub struct PublicationAllTables {
        /// Added in 19: the `EXCEPT` list has no form before 19, so its
        /// presence is what needs 19 (gram.y b73d13c:10902).
        #[config(since = pg19)]
        pub except: Option<PublicationExceptClause>,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `ALL TABLES [EXCEPT (...)] [, ALL SEQUENCES]`.
    #[derive(Debug)]
    pub struct PublicationAllTablesFirst {
        pub tables: PublicationAllTables,
        /// Added in 19: `ALL SEQUENCES` beside `ALL TABLES` (gram.y
        /// b73d13c:10923). `FOR ALL TABLES` alone parses in every version.
        #[config(since = pg19)]
        #[presence(COMMA, ALL, SEQUENCES)]
        pub sequences: bool,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `ALL SEQUENCES [, ALL TABLES [EXCEPT (...)]]`.
    #[derive(Debug)]
    #[tok(ALL, SEQUENCES, this)]
    pub struct PublicationAllSequencesFirst {
        #[tok(COMMA, this)]
        pub tables: Option<PublicationAllTables>,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// gram.y `pub_all_obj_type_list` (b73d13c:10923), a list of
    /// `PublicationAllObjSpec`. The raw parser rejects a list that names
    /// `ALL TABLES` or `ALL SEQUENCES` two times
    /// (`preprocess_pub_all_objtype_list`), so the list has one or two
    /// elements, one of each kind, in either order.
    #[derive(Debug)]
    pub enum PublicationAllObjects {
        Tables(PublicationAllTablesFirst),
        /// Added in 19: `ALL SEQUENCES` first (gram.y b73d13c:10923).
        #[config(since = pg19)]
        Sequences(PublicationAllSequencesFirst),
    }
}

recursa::ast_node! {
    /// `WITH (def_list)` — Postgres' `opt_definition`. Reuses the shared
    /// `DefList` and prefixes it with the `WITH` keyword.
    #[derive(Debug)]
    pub struct WithDefinition {
        #[tok(WITH, this)]
        pub list: DefList,
    }
}

recursa::ast_node! {
    /// `CREATE PUBLICATION name [FOR ALL TABLES | FOR pub_obj_list]
    /// [WITH (def_list)]` — Postgres' `CreatePublicationStmt`.
    #[derive(Debug)]
    pub struct CreatePublicationStmt {
        #[tok(CREATE, PUBLICATION, this)]
        pub name: crate::tokens::ColId,
        pub r#for: Option<PublicationForClause>,
        pub with: Option<WithDefinition>,
    }
}

recursa::ast_node! {
    /// `DROP PUBLICATION [IF EXISTS] name [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[tok(DROP, PUBLICATION, this)]
    pub struct DropPublicationStmt {
        pub if_exists: Option<IfExists>,
        pub names: crate::ast::shared::names::ColIdList,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `SET (def_list)` — Postgres' `definition` (parenthesised def_list) on
    /// `ALTER PUBLICATION name SET ...` and `ALTER SUBSCRIPTION name
    /// { SET | SKIP } ...`. Distinct from `WithDefinition` (which carries a
    /// leading `WITH` keyword) and from `SetSchemaClause` (which carries a
    /// `SCHEMA` keyword).
    #[derive(Debug)]
    #[tok(SET, LPAREN, this, RPAREN)]
    pub struct SetDefinitionClause {
        #[sep(COMMA)]
        pub items: one_or_many!(DefElem),
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `SET pub_obj_list` — Postgres' `ALTER PUBLICATION ... SET pub_obj_list`.
    /// Distinct from `SetDefinitionClause` because the body is a publication
    /// object list (TABLE / TABLES IN SCHEMA / bare name), not a def_list.
    #[derive(Debug)]
    #[tok(SET, this)]
    pub struct AlterPublicationSetObjects {
        pub objects: PublicationObjGroup,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `ADD pub_obj_list` — Postgres' `ALTER PUBLICATION ... ADD pub_obj_list`.
    #[derive(Debug)]
    #[tok(ADD, this)]
    pub struct AlterPublicationAddObjects {
        pub objects: PublicationObjGroup,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `DROP pub_obj_list` — Postgres' `ALTER PUBLICATION ... DROP pub_obj_list`.
    #[derive(Debug)]
    #[tok(DROP, this)]
    pub struct AlterPublicationDropObjects {
        pub objects: PublicationObjGroup,
    }
}

recursa::ast_node! {
    /// One action on `ALTER PUBLICATION name action` — covers Postgres'
    /// `AlterPublicationStmt` (`SET definition`, `{ ADD | DROP | SET }
    /// pub_obj_list`) plus the `RENAME TO` / `OWNER TO` branches from
    /// `RenameStmt` / `AlterOwnerStmt`.
    ///
    /// Variant ordering: `Rename` and `Owner` have distinct first keywords
    /// (`RENAME`, `OWNER`). The three `pub_obj_list` actions share `ADD` /
    /// `DROP` / `SET` first tokens; `SET (def_list)` and `SET pub_obj_list`
    /// both start with `SET` and disambiguate by the next token (`(` →
    /// def_list, anything else → pub_obj_list). Lists `SetDef` before
    /// `SetObjs` so the `SET (` longer-prefix peek wins.
    #[derive(Debug)]
    pub enum AlterPublicationAction {
        Rename(RenameTo),
        Owner(OwnerTo),
        /// Added in 15: `ADD pub_obj_list` (research, PostgreSQL 15,
        /// "Changes to existing statements").
        // A widening, as `PublicationForClause::Objects`.
        #[cfg(feature = "since-pg15")]
        AddObjs(AlterPublicationAddObjects),
        /// Added in 15: `DROP pub_obj_list`.
        // A widening, as `PublicationForClause::Objects`.
        #[cfg(feature = "since-pg15")]
        DropObjs(AlterPublicationDropObjects),
        SetDef(SetDefinitionClause),
        /// Added in 15: `SET pub_obj_list`.
        // A widening, as `PublicationForClause::Objects`.
        #[cfg(feature = "since-pg15")]
        SetObjs(AlterPublicationSetObjects),
        /// Removed in 15: `{ ADD | SET | DROP } TABLE relation_expr_list`
        /// (REL_14_24 gram.y `AlterPublicationStmt`).
        #[config(before = pg15)]
        Tables(AlterPublicationTables),
        /// Added in 19: `ALTER PUBLICATION name SET pub_all_obj_type_list`
        /// (gram.y b73d13c:11003; research PostgreSQL 19, "Changes to
        /// existing statements").
        #[config(since = pg19)]
        SetAllObjs(AlterPublicationSetAllObjects),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `SET pub_all_obj_type_list` on ALTER PUBLICATION, added in 19.
    #[derive(Debug)]
    #[tok(SET, this)]
    pub struct AlterPublicationSetAllObjects {
        /// Boxed so that `Statement` stays small.
        pub objects: boxed!(PublicationAllObjects),
    }
}

// Removed in 15: research, PostgreSQL 15, "Changes to existing statements".
// REL_14_24 gram.y `AlterPublicationStmt`: `ALTER PUBLICATION name { ADD_P |
// SET | DROP } TABLE relation_expr_list`.
#[cfg(not(feature = "since-pg15"))]
recursa::ast_node! {
    /// `ADD`, `SET` or `DROP` before `TABLE` in ALTER PUBLICATION before 15.
    #[derive(Debug)]
    pub enum AlterPublicationTablesVerb {
        #[tok(ADD)]
        Add,
        #[tok(SET)]
        Set,
        #[tok(DROP)]
        Drop,
    }
}

#[cfg(not(feature = "since-pg15"))]
recursa::ast_node! {
    /// `TABLE relation_expr [, ...]` after the verb of ALTER PUBLICATION
    /// before 15.
    #[derive(Debug)]
    #[tok(TABLE, this)]
    pub struct AlterPublicationTableList {
        #[sep(COMMA)]
        pub relations: one_or_many!(crate::ast::shared::names::RelationExpr),
    }
}

#[cfg(not(feature = "since-pg15"))]
recursa::ast_node! {
    /// `{ ADD | SET | DROP } TABLE relation_expr [, ...]` before 15.
    #[derive(Debug)]
    pub struct AlterPublicationTables {
        pub verb: AlterPublicationTablesVerb,
        pub tables: AlterPublicationTableList,
    }
}

recursa::ast_node! {
    /// `ALTER PUBLICATION name action` — Postgres' `AlterPublicationStmt`
    /// plus the publication branches of `RenameStmt` / `AlterOwnerStmt`.
    #[derive(Debug)]
    pub struct AlterPublicationStmt {
        #[tok(ALTER, PUBLICATION, this)]
        pub name: crate::tokens::ColId,
        pub action: AlterPublicationAction,
    }
}
