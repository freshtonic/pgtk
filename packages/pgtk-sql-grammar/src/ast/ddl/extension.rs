//! EXTENSION DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::shared::expr::Sconst;
use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::ast::utility::comment::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// `SCHEMA name` option on `CREATE EXTENSION`.
    #[derive(Debug)]
    #[meta(docs = "sql-createextension: schema_name")]
    pub struct ExtensionSchemaOption {
        #[prefix(SCHEMA)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// An extension version: gram.y `NonReservedWord_or_Sconst`, a string
    /// constant or a word that is not a reserved keyword (REL_17_11 gram.y
    /// 1885). `CREATE EXTENSION ... VERSION` and `ALTER EXTENSION ... UPDATE
    /// TO` take it (`create_extension_opt_item`, `alter_extension_opt_item`).
    #[derive(Debug)]
    pub enum ExtensionVersionValue {
        String(Sconst),
        Word(crate::tokens::NonReservedWord),
    }
}

recursa::ast_node! {
    /// `VERSION value` option on `CREATE EXTENSION`.
    #[derive(Debug)]
    #[meta(docs = "sql-createextension: version")]
    pub struct ExtensionVersionOption {
        #[prefix(VERSION)]
        pub value: ExtensionVersionValue,
    }
}

recursa::ast_node! {
    /// A single CREATE EXTENSION option — Postgres' `create_extension_opt_item`.
    /// Options are unordered and repeatable.
    #[derive(Debug)]
    pub enum ExtensionOption {
        Schema(ExtensionSchemaOption),
        Version(ExtensionVersionOption),
        #[token(CASCADE)]
        Cascade,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[prefix(CREATE EXTENSION)]
    #[meta(description = "Install an extension.", docs = "sql-createextension")]
    pub struct CreateExtensionStmt {
        pub if_not_exists: Option<crate::ast::shared::flags::IfNotExists>,
        pub name: crate::tokens::ColId,
        /// gram.y `CreateExtensionStmt: CREATE EXTENSION name opt_with
        /// create_extension_opt_list` (REL_17_11 gram.y 5111): one optional
        /// `WITH` before the whole list (issue #24).
        #[presence(WITH)]
        pub with: bool,
        pub options: zero_or_many!(ExtensionOption),
    }
}

recursa::ast_node! {
    /// `DROP EXTENSION [IF EXISTS] name [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP EXTENSION)]
    #[meta(description = "Remove an extension.", docs = "sql-dropextension")]
    pub struct DropExtensionStmt {
        pub if_exists: Option<IfExists>,
        pub names: crate::ast::shared::names::ColIdList,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `TO version` (`NonReservedWord_or_Sconst`) — the version target on
    /// `ALTER EXTENSION name UPDATE`. Postgres' `alter_extension_opt_item`
    /// (REL_17_11 gram.y 5183).
    #[derive(Debug)]
    #[meta(docs = "sql-alterextension: new_version")]
    pub struct AlterExtensionUpdateTo {
        #[prefix(TO)]
        pub version: ExtensionVersionValue,
    }
}

recursa::ast_node! {
    /// `UPDATE [TO version ...]`: Postgres' `AlterExtensionStmt`. gram.y
    /// `alter_extension_opt_list` takes any number of versions, and the server
    /// refuses the second one when it runs.
    #[derive(Debug)]
    #[prefix(UPDATE)]
    #[meta(docs = "sql-alterextension: UPDATE")]
    pub struct AlterExtensionUpdate {
        pub to: zero_or_many!(AlterExtensionUpdateTo),
    }
}

recursa::ast_node! {
    /// `MATERIALIZED VIEW` / `FOREIGN TABLE` / `TEXT SEARCH PARSER` etc. —
    /// the multi-word entries of Postgres' `object_type_any_name` (any-name
    /// objects whose type label is more than one keyword).
    ///
    /// Variant ordering: longer multi-keyword variants first (e.g.
    /// `MATERIALIZED VIEW` before `VIEW`).
    #[derive(Debug)]
    pub enum ExtensionObjectTypeAnyName {
        #[token(MATERIALIZED VIEW)]
        MaterializedView,
        #[token(FOREIGN TABLE)]
        ForeignTable,
        #[token(TEXT SEARCH PARSER)]
        TextSearchParser,
        #[token(TEXT SEARCH DICTIONARY)]
        TextSearchDictionary,
        #[token(TEXT SEARCH TEMPLATE)]
        TextSearchTemplate,
        #[token(TEXT SEARCH CONFIGURATION)]
        TextSearchConfiguration,
        #[token(TABLE)]
        Table,
        #[token(SEQUENCE)]
        Sequence,
        #[token(VIEW)]
        View,
        #[token(INDEX)]
        Index,
        #[token(COLLATION)]
        Collation,
        #[token(CONVERSION)]
        Conversion,
        #[token(STATISTICS)]
        Statistics,
    }
}

recursa::ast_node! {
    /// `ACCESS METHOD` / `EVENT TRIGGER` / `FOREIGN DATA WRAPPER` / etc. —
    /// Postgres' `drop_type_name` / `object_type_name` (`name`-taking
    /// objects). Excludes the qualified-name `LANGUAGE` form (covered by
    /// the dedicated `ALTER EXTENSION ... LANGUAGE` branch below).
    ///
    /// Variant ordering: longest multi-keyword forms first.
    #[derive(Debug)]
    pub enum ExtensionObjectTypeName {
        #[token(FOREIGN DATA WRAPPER)]
        ForeignDataWrapper,
        #[token(ACCESS METHOD)]
        AccessMethod,
        #[token(EVENT TRIGGER)]
        EventTrigger,
        #[token(DATABASE)]
        Database,
        #[token(ROLE)]
        Role,
        #[token(SUBSCRIPTION)]
        Subscription,
        #[token(TABLESPACE)]
        Tablespace,
        #[token(EXTENSION)]
        Extension,
        #[token(PUBLICATION)]
        Publication,
        #[token(SCHEMA)]
        Schema,
        #[token(SERVER)]
        Server,
    }
}

recursa::ast_node! {
    /// `add_drop object_type_any_name any_name` — the dotted-name branch of
    /// Postgres' `AlterExtensionContentsStmt`.
    #[derive(Debug)]
    pub struct AlterExtensionAnyNameMember {
        pub object_type: ExtensionObjectTypeAnyName,
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `add_drop object_type_name name` — the simple-name branch of
    /// Postgres' `AlterExtensionContentsStmt`.
    #[derive(Debug)]
    pub struct AlterExtensionNameMember {
        pub object_type: ExtensionObjectTypeName,
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `add_drop [PROCEDURAL] LANGUAGE name` — Postgres'
    /// `AlterExtensionContentsStmt` LANGUAGE branch (via the
    /// `opt_procedural LANGUAGE` arm of `drop_type_name`).
    #[derive(Debug)]
    pub struct AlterExtensionLanguageMember {
        #[prefix(optional(PROCEDURAL) LANGUAGE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// One `add_drop object` body: every object kind of gram.y
    /// `AlterExtensionContentsStmt` (REL_17_11), which has the same kinds in
    /// each version from 14 to 19. The kinds that have a grammar of their own
    /// (`FUNCTION function_with_argtypes`, `CAST '(' Typename AS Typename
    /// ')'`, …) share the nodes of `COMMENT ON`.
    ///
    /// Variant ordering: `[PROCEDURAL] LANGUAGE` first so the optional
    /// `PROCEDURAL` keyword is consumed before the simple-name branch tries
    /// to match `LANGUAGE` as part of `ExtensionObjectTypeName`. The
    /// any-name branch is then listed before the name branch so the
    /// `TEXT SEARCH …` / `MATERIALIZED VIEW` / `FOREIGN TABLE` multi-keyword
    /// forms win over their single-keyword cousins in
    /// `ExtensionObjectTypeName`. `OPERATOR CLASS` / `OPERATOR FAMILY` precede
    /// `OPERATOR`, as in `CommentObject`.
    #[derive(Debug)]
    pub enum AlterExtensionMember {
        Language(AlterExtensionLanguageMember),
        AnyName(AlterExtensionAnyNameMember),
        Name(AlterExtensionNameMember),
        Type(CommentTypeObject),
        Domain(CommentDomainObject),
        Aggregate(CommentAggregateObject),
        Function(CommentFunctionObject),
        Procedure(CommentProcedureObject),
        Routine(CommentRoutineObject),
        OperatorClass(CommentOperatorClassObject),
        OperatorFamily(CommentOperatorFamilyObject),
        Operator(boxed!(CommentOperatorObject)),
        Cast(boxed!(CommentCastObject)),
        Transform(CommentTransformObject),
    }
}

recursa::ast_node! {
    /// `ADD member` — Postgres' `AlterExtensionContentsStmt` ADD branch.
    #[derive(Debug)]
    #[meta(docs = "sql-alterextension: ADD member_object")]
    pub struct AlterExtensionAdd {
        #[prefix(ADD)]
        pub member: AlterExtensionMember,
    }
}

recursa::ast_node! {
    /// `DROP member` — Postgres' `AlterExtensionContentsStmt` DROP branch.
    #[derive(Debug)]
    #[meta(docs = "sql-alterextension: DROP member_object")]
    pub struct AlterExtensionDrop {
        #[prefix(DROP)]
        pub member: AlterExtensionMember,
    }
}

recursa::ast_node! {
    /// One action on `ALTER EXTENSION name action` — Postgres'
    /// `AlterExtensionStmt` (UPDATE [TO version]),
    /// `AlterExtensionContentsStmt` (ADD/DROP object), and the extension
    /// branch of `AlterObjectSchemaStmt` (SET SCHEMA).
    ///
    /// Variant ordering: each variant has a distinct leading keyword
    /// (`UPDATE`, `ADD`, `DROP`, `SET`), so order is for clarity.
    #[derive(Debug)]
    pub enum AlterExtensionAction {
        Update(AlterExtensionUpdate),
        Add(AlterExtensionAdd),
        Drop(AlterExtensionDrop),
        SetSchema(SetSchemaClause),
    }
}

recursa::ast_node! {
    /// `ALTER EXTENSION name action` — Postgres' `AlterExtensionStmt` and
    /// `AlterExtensionContentsStmt` plus the extension branch of
    /// `AlterObjectSchemaStmt`.
    #[derive(Debug)]
    #[meta(description = "Change the definition of an extension.", docs = "sql-alterextension")]
    pub struct AlterExtensionStmt {
        #[prefix(ALTER EXTENSION)]
        pub name: crate::tokens::ColId,
        pub action: AlterExtensionAction,
    }
}
