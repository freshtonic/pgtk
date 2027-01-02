//! LANGUAGE DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// `INLINE name` — optional inline handler in `CREATE LANGUAGE`.
    #[derive(Debug)]
    #[meta(docs = "sql-createlanguage: INLINE inline_handler")]
    pub struct LanguageInlineHandler {
        #[prefix(INLINE)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `VALIDATOR name | NO VALIDATOR` — Postgres' `validator_clause`.
    ///
    /// Variant ordering: the two-token `NO VALIDATOR` before the
    /// `VALIDATOR name` so the longer match wins on a leading `NO`.
    #[derive(Debug)]
    pub enum LanguageValidatorClause {
        #[token(NO VALIDATOR)]
        None,
        Some(LanguageValidator),
    }
}

recursa::ast_node! {
    /// `VALIDATOR name` — the populated validator branch.
    #[derive(Debug)]
    #[meta(docs = "sql-createlanguage: VALIDATOR valfunction")]
    pub struct LanguageValidator {
        #[prefix(VALIDATOR)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `HANDLER name [INLINE name] [VALIDATOR name | NO VALIDATOR]` — the
    /// populated CREATE LANGUAGE handler clause.
    #[derive(Debug)]
    #[meta(docs = "sql-createlanguage: HANDLER call_handler")]
    pub struct LanguageHandlerClause {
        #[prefix(HANDLER)]
        pub name: crate::ast::shared::names::AnyName,
        pub inline: Option<LanguageInlineHandler>,
        pub validator: Option<LanguageValidatorClause>,
    }
}

recursa::ast_node! {
    /// `CREATE [OR REPLACE] [TRUSTED] [PROCEDURAL] LANGUAGE name
    /// [HANDLER name [INLINE name] [VALIDATOR name | NO VALIDATOR]]` —
    /// Postgres' `CreatePLangStmt`. The handler-less form is silently treated as
    /// `CREATE EXTENSION` by PG; structurally it is still a CREATE LANGUAGE.
    #[derive(Debug)]
    #[meta(description = "Define a new procedural language.", docs = "sql-createlanguage")]
    pub struct CreateLanguageStmt {
        #[prefix(CREATE)]
        #[presence(OR REPLACE)]
        pub or_replace: bool,
        #[suffix(optional(PROCEDURAL) LANGUAGE)]
        #[presence(TRUSTED)]
        pub trusted: bool,
        pub name: crate::tokens::ColId,
        pub handler: Option<LanguageHandlerClause>,
    }
}

recursa::ast_node! {
    /// `DROP [PROCEDURAL] LANGUAGE [IF EXISTS] name [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP optional(PROCEDURAL) LANGUAGE)]
    #[meta(description = "Remove a procedural language.", docs = "sql-droplanguage")]
    pub struct DropLanguageStmt {
        pub if_exists: Option<IfExists>,
        pub names: crate::ast::shared::names::ColIdList,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// One action on `ALTER [PROCEDURAL] LANGUAGE name action` — covers
    /// Postgres' `RenameStmt` and `AlterOwnerStmt` branches for
    /// procedural languages. Languages have no SET SCHEMA action.
    ///
    /// Variant ordering: each variant has a distinct leading keyword
    /// (`RENAME`, `OWNER`), so order is for clarity.
    #[derive(Debug)]
    pub enum AlterLanguageAction {
        Rename(RenameTo),
        Owner(OwnerTo),
    }
}

recursa::ast_node! {
    /// `ALTER [PROCEDURAL] LANGUAGE name action` — Postgres' `RenameStmt`
    /// and `AlterOwnerStmt` branches for procedural languages.
    #[derive(Debug)]
    #[meta(description = "Change the definition of a procedural language.", docs = "sql-alterlanguage")]
    pub struct AlterLanguageStmt {
        #[prefix(ALTER optional(PROCEDURAL) LANGUAGE)]
        pub name: crate::tokens::ColId,
        pub action: AlterLanguageAction,
    }
}
