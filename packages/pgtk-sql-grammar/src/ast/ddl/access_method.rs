//! ACCESS METHOD DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// `INDEX | TABLE` — the access-method type keyword in `CREATE ACCESS METHOD`.
    #[derive(Debug)]
    #[meta(docs = "sql-create-access-method: access_method_type")]
    pub enum AccessMethodType {
        #[token(INDEX)]
        Index,
        #[token(TABLE)]
        Table,
    }
}

recursa::ast_node! {
    /// `CREATE ACCESS METHOD name TYPE { INDEX | TABLE } HANDLER handler_name` —
    /// Postgres' `CreateAmStmt`. `handler_name` is a possibly-qualified function
    /// name (`name [.name …]`).
    #[derive(Debug)]
    #[meta(description = "Define a new access method.", docs = "sql-create-access-method")]
    pub struct CreateAccessMethodStmt {
        #[prefix(CREATE ACCESS METHOD)]
        pub name: crate::tokens::ColId,
        #[prefix(TYPE)]
        pub am_type: AccessMethodType,
        #[prefix(HANDLER)]
        pub handler_name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `DROP ACCESS METHOD [IF EXISTS] name [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP ACCESS METHOD)]
    #[meta(description = "Remove an access method.", docs = "sql-drop-access-method")]
    pub struct DropAccessMethodStmt {
        pub if_exists: Option<IfExists>,
        pub names: crate::ast::shared::names::ColIdList,
        pub behavior: Option<DropBehavior>,
    }
}
