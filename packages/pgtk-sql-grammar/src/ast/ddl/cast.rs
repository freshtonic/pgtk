//! CAST DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// The `(source AS target)` type pair inside a `CREATE CAST` statement. Each
    /// type is gram.y's `Typename`.
    #[derive(Debug)]
    pub struct CreateCastSignature {
        pub source: CastType,
        #[prefix(AS)]
        pub target: CastType,
    }
}

recursa::ast_node! {
    /// `WITH FUNCTION function_with_argtypes` — the function-coercion branch of
    /// `CREATE CAST`.
    #[derive(Debug)]
    #[meta(docs = "sql-createcast: function_name")]
    pub struct CastWithFunction {
        #[prefix(WITH FUNCTION)]
        pub func: crate::ast::ddl::function::DropFunctionTarget,
    }
}

recursa::ast_node! {
    /// The coercion implementation chosen by `CREATE CAST`: a function, no
    /// function (binary-compatible), or the type's I/O functions.
    ///
    /// Variant ordering: `WithInout` (`WITH INOUT`) and `WithFunction`
    /// (`WITH FUNCTION ...`) — both start with `WITH`. `WithInout` is two
    /// keywords + nothing, `WithFunction` is `WITH FUNCTION ...`. PG
    /// disambiguates on the second token (`INOUT` vs `FUNCTION`). Variant order
    /// here is `WithFunction` then `WithInout` because `WithFunction` has the
    /// longer specific match; the actual second-token disambiguation is handled
    /// by the combined peek regex.
    #[derive(Debug)]
    #[meta(name = "Cast Implementation", docs = "sql-createcast: WITH INOUT; sql-createcast: WITHOUT FUNCTION")]
    pub enum CastImpl {
        WithFunction(CastWithFunction),
        #[token(WITH INOUT)]
        WithInout,
        #[token(WITHOUT FUNCTION)]
        WithoutFunction,
    }
}

recursa::ast_node! {
    /// `AS { IMPLICIT | ASSIGNMENT }` — the trailing `cast_context` keyword on
    /// `CREATE CAST`. Absent ⇒ `EXPLICIT` (the default).
    #[derive(Debug)]
    #[meta(docs = "sql-createcast: AS ASSIGNMENT; sql-createcast: AS IMPLICIT")]
    pub enum CastContextKind {
        #[token(IMPLICIT)]
        Implicit,
        #[token(ASSIGNMENT)]
        Assignment,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createcast: AS ASSIGNMENT; sql-createcast: AS IMPLICIT")]
    pub struct CastContext {
        #[prefix(AS)]
        pub kind: CastContextKind,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(description = "Define a new cast.", docs = "sql-createcast")]
    pub struct CreateCastStmt {
        #[prefix(CREATE CAST LPAREN)]
        #[suffix(RPAREN)]
        pub signature: CreateCastSignature,
        pub r#impl: CastImpl,
        pub context: Option<CastContext>,
    }
}

recursa::ast_node! {
    /// The `(source AS target)` type pair inside a `DROP CAST` statement.
    #[derive(Debug)]
    pub struct CastSignature {
        pub source: crate::ast::shared::expr::CastType,
        #[prefix(AS)]
        pub target: crate::ast::shared::expr::CastType,
    }
}

recursa::ast_node! {
    /// `DROP CAST [IF EXISTS] (source AS target) [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP CAST)]
    #[meta(description = "Remove a cast.", docs = "sql-dropcast")]
    pub struct DropCastStmt {
        pub if_exists: Option<IfExists>,
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub signature: CastSignature,
        pub behavior: Option<DropBehavior>,
    }
}
