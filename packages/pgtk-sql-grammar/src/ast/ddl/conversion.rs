//! CONVERSION DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// `CREATE [DEFAULT] CONVERSION name FOR 'src_enc' TO 'dst_enc' FROM func`.
    #[derive(Debug)]
    #[meta(description = "Define a new encoding conversion.", docs = "sql-createconversion")]
    pub struct CreateConversionStmt {
        #[prefix(CREATE)]
        #[suffix(CONVERSION)]
        #[presence(DEFAULT)]
        pub default: bool,
        pub name: crate::ast::shared::names::AnyName,
        #[prefix(FOR)]
        pub src_encoding: crate::ast::shared::expr::Sconst,
        #[prefix(TO)]
        pub dest_encoding: crate::ast::shared::expr::Sconst,
        #[prefix(FROM)]
        pub func_name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `DROP CONVERSION [IF EXISTS] name [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP CONVERSION)]
    #[meta(description = "Remove a conversion.", docs = "sql-dropconversion")]
    pub struct DropConversionStmt {
        pub if_exists: Option<IfExists>,
        pub names: NameList,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// One action on `ALTER CONVERSION any_name action` — Postgres'
    /// `RenameStmt`, `AlterOwnerStmt`, and `AlterObjectSchemaStmt` branches
    /// for conversions.
    ///
    /// Variant ordering: each variant has a distinct leading keyword
    /// (`RENAME`, `OWNER`, `SET`), so order is for clarity.
    #[derive(Debug)]
    pub enum AlterConversionAction {
        Rename(RenameTo),
        Owner(OwnerTo),
        SetSchema(SetSchemaClause),
    }
}

recursa::ast_node! {
    /// `ALTER CONVERSION any_name action` — Postgres' `RenameStmt` /
    /// `AlterOwnerStmt` / `AlterObjectSchemaStmt` branches for conversions.
    #[derive(Debug)]
    #[meta(description = "Change the definition of a conversion.", docs = "sql-alterconversion")]
    pub struct AlterConversionStmt {
        #[prefix(ALTER CONVERSION)]
        pub name: crate::ast::shared::names::AnyName,
        pub action: AlterConversionAction,
    }
}
