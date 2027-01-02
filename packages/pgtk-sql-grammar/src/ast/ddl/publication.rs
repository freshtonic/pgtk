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
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-createpublication: FOR TABLE")]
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
    #[meta(docs = "sql-createpublication: FOR TABLE")]
    pub struct PublicationWhereClause {
        #[prefix(WHERE LPAREN)]
        #[suffix(RPAREN)]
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
    #[meta(since = "pg14", docs = "sql-createpublication: FOR TABLE")]
    pub struct PublicationObjTable {
        /// gram.y `PublicationObjSpec: TABLE relation_expr ...`.
        #[prefix(TABLE)]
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
    #[meta(docs = "sql-createpublication: FOR TABLES IN SCHEMA")]
    pub struct PublicationObjTablesInSchema {
        #[prefix(TABLES IN SCHEMA)]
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
        #[token(CURRENT_SCHEMA)]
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
    #[reject(
        variant(WithoutKind),
        code = "42601",
        message = "invalid publication object list",
        cite = "REL_15_19 gram.y 18816; REL_17_11 gram.y 19372; REL_19_0 gram.y 19925, preprocess_pubobj_list",
    )]
    pub enum PublicationObjGroup {
        Table(boxed!(PublicationTableGroup)),
        #[config(since = pg15)]
        TablesInSchema(boxed!(PublicationSchemaGroup)),
        /// A list that starts with no `TABLE` and no `TABLES IN SCHEMA`, which
        /// PostgreSQL refuses.
        WithoutKind(boxed!(PublicationListWithoutKind)),
    }
}

// Added in 15: see `PublicationObjGroup`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// A list that starts with a bare object. PostgreSQL refuses it, so no
    /// parsed statement has it.
    #[derive(Debug)]
    pub struct PublicationListWithoutKind {
        pub first: PublicationStandaloneObj,
        pub more: zero_or_many!(PublicationAnyObj),
    }
}

// Added in 15: see `PublicationObjGroup`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// The arms of gram.y `PublicationObjSpec` with no leading keyword.
    #[derive(Debug)]
    pub enum PublicationStandaloneObj {
        #[token(CURRENT_SCHEMA)]
        CurrentSchema,
        Only(PublicationObjOnly),
        Bare(PublicationObjBare),
    }
}

// Added in 15: see `PublicationObjGroup`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `, object`, for each arm of gram.y `PublicationObjSpec`.
    #[derive(Debug)]
    pub enum PublicationAnyObj {
        Table(#[prefix(COMMA)] PublicationObjTable),
        TablesInSchema(#[prefix(COMMA)] PublicationObjTablesInSchema),
        Standalone(#[prefix(COMMA)] PublicationStandaloneObj),
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `PublicationObjSpec`, `pub_obj_list`). REL_14_24 gram.y
// has only `FOR TABLE relation_expr_list` and `FOR ALL TABLES`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `TABLE relation [(cols)] [WHERE (expr)]` and the objects after it.
    #[derive(Debug)]
    #[meta(since = "pg14")]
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
        #[prefix(COMMA)]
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
    /// Variant ordering: `TableGroup` starts with `TABLE`, `SchemaGroup` with
    /// `TABLES IN SCHEMA`; `TABLES` is also a `ColId`, and the token after it
    /// decides.
    #[derive(Debug)]
    pub enum PublicationTableNext {
        #[config(since = pg15)]
        TableGroup(boxed!(PublicationTableGroup)),
        #[config(since = pg15)]
        SchemaGroup(boxed!(PublicationSchemaGroup)),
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
    /// extended_relation_expr ... | CURRENT_SCHEMA`.
    ///
    /// Variant ordering: `Only` starts with `ONLY`; `Bare` with a name.
    #[derive(Debug)]
    #[reject(
        variant(CurrentSchema),
        code = "42601",
        message = "invalid table name",
        cite = "REL_15_19 gram.y 18816; REL_17_11 gram.y 19372; REL_19_0 gram.y 19925, preprocess_pubobj_list",
    )]
    #[meta(since = "pg14")]
    pub enum PublicationTableName {
        /// `CURRENT_SCHEMA`, which is no table, so PostgreSQL refuses it.
        #[token(CURRENT_SCHEMA)]
        CurrentSchema,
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
        #[prefix(COMMA)]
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
        TableGroup(boxed!(PublicationTableGroup)),
        SchemaGroup(boxed!(PublicationSchemaGroup)),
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
        pub schema: PublicationSchemaObj,
        pub rest: Option<PublicationSchemaRest>,
    }
}

// Added in 15: see `PublicationObjGroup`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// An object after a schema object. gram.y parses the arms of a table here
    /// too, and `preprocess_pubobj_list` refuses each one that is no schema.
    #[derive(Debug)]
    #[reject(
        variant(Where),
        code = "42601",
        message = "WHERE clause not allowed for schema",
        cite = "REL_15_19 gram.y 18816; REL_17_11 gram.y 19372; REL_19_0 gram.y 19925, preprocess_pubobj_list",
    )]
    #[reject(
        variant(Columns),
        code = "42601",
        message = "column specification not allowed for schema",
        cite = "REL_15_19 gram.y 18816; REL_17_11 gram.y 19372; REL_19_0 gram.y 19925, preprocess_pubobj_list",
    )]
    #[reject(
        variant(Relation),
        code = "42601",
        message = "invalid schema name",
        cite = "REL_15_19 gram.y 18816; REL_17_11 gram.y 19372; REL_19_0 gram.y 19925, preprocess_pubobj_list",
    )]
    pub enum PublicationSchemaObj {
        Schema(PublicationSchemaName),
        /// `name.name`, `name *` or `ONLY name`, which PostgreSQL refuses.
        Relation(PublicationNoSchema),
        /// `name (columns)`, which PostgreSQL refuses.
        Columns(PublicationNoSchemaColumns),
        /// `name [(columns)] WHERE (expr)`, which PostgreSQL refuses.
        Where(PublicationNoSchemaWhere),
    }
}

// Added in 15: see `PublicationObjGroup`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// A relation that cannot be read as a schema.
    #[derive(Debug)]
    pub enum PublicationNoSchema {
        Only(crate::ast::shared::names::OnlyRelation),
        Qualified(PublicationDottedName),
        Star(#[suffix(STAR)] crate::tokens::ColId),
    }
}

// Added in 15: see `PublicationObjGroup`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `name.name...` with an optional `*`.
    #[derive(Debug)]
    pub struct PublicationDottedName {
        pub head: crate::tokens::ColId,
        #[prefix(DOT)]
        pub name: crate::tokens::ColLabel,
        pub more: zero_or_many!(PublicationDottedMore),
        #[presence(STAR)]
        pub star: bool,
    }
}

// Added in 15: see `PublicationObjGroup`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `.name` after the second name.
    #[derive(Debug)]
    pub struct PublicationDottedMore {
        #[prefix(DOT)]
        pub name: crate::tokens::ColLabel,
    }
}

// Added in 15: see `PublicationObjGroup`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// The object before a column list or a `WHERE` clause.
    #[derive(Debug)]
    pub enum PublicationNoSchemaName {
        Relation(PublicationNoSchema),
        Name(crate::tokens::ColId),
    }
}

// Added in 15: see `PublicationObjGroup`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `name (columns)` after a schema object.
    #[derive(Debug)]
    pub struct PublicationNoSchemaColumns {
        pub name: PublicationNoSchemaName,
        pub columns: PublicationColumnList,
    }
}

// Added in 15: see `PublicationObjGroup`.
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `name [(columns)] WHERE (expr)` after a schema object.
    #[derive(Debug)]
    pub struct PublicationNoSchemaWhere {
        pub name: PublicationNoSchemaName,
        pub columns: Option<PublicationColumnList>,
        pub r#where: PublicationWhereClause,
    }
}

#[cfg(not(feature = "since-pg19"))]
recursa::ast_node! {
    /// `FOR ALL TABLES` — Postgres' `CREATE PUBLICATION ... FOR ALL TABLES`.
    #[derive(Debug)]
    pub enum PublicationForAllTables {
        #[token(FOR ALL TABLES)]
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
    #[prefix(FOR)]
    #[meta(since = "pg14")]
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
    #[prefix(FOR TABLE)]
    pub struct PublicationForTables {
        #[sep(COMMA)]
        pub relations: one_or_many!(crate::ast::shared::names::RelationExpr),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `FOR pub_all_obj_type_list` on CREATE PUBLICATION, added in 19.
    #[derive(Debug)]
    #[prefix(FOR)]
    #[meta(since = "pg14")]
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
    #[prefix(COMMA)]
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
    #[prefix(EXCEPT LPAREN TABLE)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-createpublication: EXCEPT")]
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
    #[prefix(ALL TABLES)]
    #[meta(since = "pg14", docs = "sql-createpublication: FOR ALL TABLES")]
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
    #[meta(since = "pg14")]
    pub struct PublicationAllTablesFirst {
        pub tables: PublicationAllTables,
        /// Added in 19: `ALL SEQUENCES` beside `ALL TABLES` (gram.y
        /// b73d13c:10923). `FOR ALL TABLES` alone parses in every version.
        #[config(since = pg19)]
        #[presence(COMMA ALL SEQUENCES)]
        pub sequences: bool,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `ALL SEQUENCES [, ALL TABLES [EXCEPT (...)]]`.
    #[derive(Debug)]
    #[prefix(ALL SEQUENCES)]
    #[meta(docs = "sql-createpublication: FOR ALL SEQUENCES")]
    pub struct PublicationAllSequencesFirst {
        #[prefix(COMMA)]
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
    #[reject(
        variant(TablesRepeated),
        code = "42601",
        message = "invalid publication object list",
        cite = "REL_19_0 gram.y 19882, preprocess_pub_all_objtype_list",
    )]
    #[reject(
        variant(SequencesRepeated),
        code = "42601",
        message = "invalid publication object list",
        cite = "REL_19_0 gram.y 19882, preprocess_pub_all_objtype_list",
    )]
    #[meta(since = "pg14")]
    pub enum PublicationAllObjects {
        /// A list that starts with `ALL TABLES` and names a kind twice, which
        /// PostgreSQL refuses.
        TablesRepeated(PublicationAllTablesRepeated),
        /// A list that starts with `ALL SEQUENCES` and names a kind twice,
        /// which PostgreSQL refuses.
        SequencesRepeated(PublicationAllSequencesRepeated),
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
        #[prefix(WITH)]
        pub list: DefList,
    }
}

recursa::ast_node! {
    /// `CREATE PUBLICATION name [FOR ALL TABLES | FOR pub_obj_list]
    /// [WITH (def_list)]` — Postgres' `CreatePublicationStmt`.
    #[derive(Debug)]
    #[meta(description = "Define a new publication.", docs = "sql-createpublication")]
    pub struct CreatePublicationStmt {
        #[prefix(CREATE PUBLICATION)]
        pub name: crate::tokens::ColId,
        pub r#for: Option<PublicationForClause>,
        pub with: Option<WithDefinition>,
    }
}

recursa::ast_node! {
    /// `DROP PUBLICATION [IF EXISTS] name [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP PUBLICATION)]
    #[meta(description = "Remove a publication.", docs = "sql-droppublication")]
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
    #[prefix(SET LPAREN)]
    #[suffix(RPAREN)]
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
    #[prefix(SET)]
    #[meta(since = "pg14")]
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
    #[prefix(ADD)]
    #[meta(since = "pg14")]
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
    #[prefix(DROP)]
    #[meta(since = "pg14")]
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
    #[prefix(SET)]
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
        #[token(ADD)]
        Add,
        #[token(SET)]
        Set,
        #[token(DROP)]
        Drop,
    }
}

#[cfg(not(feature = "since-pg15"))]
recursa::ast_node! {
    /// `TABLE relation_expr [, ...]` after the verb of ALTER PUBLICATION
    /// before 15.
    #[derive(Debug)]
    #[prefix(TABLE)]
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
    #[meta(description = "Change the definition of a publication.", docs = "sql-alterpublication")]
    pub struct AlterPublicationStmt {
        #[prefix(ALTER PUBLICATION)]
        pub name: crate::tokens::ColId,
        pub action: AlterPublicationAction,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `ALL TABLES` and a list that repeats a kind.
    #[derive(Debug)]
    pub struct PublicationAllTablesRepeated {
        pub tables: PublicationAllTables,
        pub repeat: PublicationAllTablesRepeat,
        pub more: zero_or_many!(PublicationAllMore),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// The part up to the kind that `ALL TABLES` or `ALL SEQUENCES` repeats.
    #[derive(Debug)]
    pub enum PublicationAllTablesRepeat {
        Tables(#[prefix(COMMA)] PublicationAllTables),
        AfterSequences(#[prefix(COMMA ALL SEQUENCES)] PublicationAllMore),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `ALL SEQUENCES` and a list that repeats a kind.
    #[derive(Debug)]
    #[prefix(ALL SEQUENCES)]
    pub struct PublicationAllSequencesRepeated {
        pub repeat: PublicationAllSequencesRepeat,
        pub more: zero_or_many!(PublicationAllMore),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// The part up to the kind that is repeated.
    #[derive(Debug)]
    pub enum PublicationAllSequencesRepeat {
        #[token(COMMA ALL SEQUENCES)]
        Sequences,
        AfterTables(PublicationAllAfterTables),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `, ALL TABLES` and one more kind.
    #[derive(Debug)]
    pub struct PublicationAllAfterTables {
        #[prefix(COMMA)]
        pub tables: PublicationAllTables,
        pub next: PublicationAllMore,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `, ALL TABLES [EXCEPT (...)]` or `, ALL SEQUENCES`.
    #[derive(Debug)]
    pub enum PublicationAllMore {
        Tables(#[prefix(COMMA)] PublicationAllTables),
        #[token(COMMA ALL SEQUENCES)]
        Sequences,
    }
}
