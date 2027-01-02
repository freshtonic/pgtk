//! DOMAIN DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// `[CONSTRAINT name]` prefix of an `ALTER DOMAIN ... ADD` constraint —
    /// gram.y `DomainConstraint: CONSTRAINT name DomainConstraintElem`.
    #[derive(Debug)]
    #[meta(since = "pg14", docs = "sql-createdomain: CONSTRAINT constraint_name")]
    pub struct DomainConstraintName {
        #[prefix(CONSTRAINT)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `CREATE DOMAIN name [AS] Typename ColQualList` — gram.y
    /// `CreateDomainStmt` (REL_17_11 gram.y 11510). The qualifier list is the
    /// one of a table column, so `COLLATE` is an entry of the list and can
    /// come after `DEFAULT` or a constraint. Execution, not the raw parser,
    /// rejects the constraint kinds that a domain cannot hold.
    #[derive(Debug)]
    #[meta(description = "Define a new domain.", docs = "sql-createdomain")]
    pub struct CreateDomainStmt {
        #[prefix(CREATE DOMAIN)]
        pub name: crate::ast::shared::names::AnyName,
        #[prefix(optional(AS))]
        pub type_name: CastType,
        pub quals: crate::ast::ddl::table::ColQualList,
    }
}

recursa::ast_node! {
    /// `DROP DOMAIN [IF EXISTS] type [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP DOMAIN)]
    #[meta(description = "Remove a domain.", docs = "sql-dropdomain")]
    pub struct DropDomainStmt {
        pub if_exists: Option<IfExists>,
        pub types: TypeNameList,
        pub behavior: Option<DropBehavior>,
    }
}

// Added in 17: `DomainConstraint` (research, PostgreSQL 17, "Changes to existing
// statements"; REL_17_11 gram.y 4254-4307, 11552).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// The `ConstraintAttributeSpec` entries that gram.y's `DomainConstraintElem`
    /// accepts after `CHECK (expr)`. `processCASbits` gets no `deferrable` and
    /// no `initdeferred` pointer, so `DEFERRABLE` and `INITIALLY DEFERRED` are
    /// raw-parser errors; from 18 it gets no `is_enforced` pointer either
    /// (REL_17_11 gram.y 4286-4288; REL_18_6 gram.y 4384-4386).
    ///
    /// Variant ordering: multi-keyword forms first.
    #[derive(Debug)]
    #[reject(
        variant(Deferrable),
        code = "0A000",
        message = "CHECK constraints cannot be marked DEFERRABLE",
        cite = "REL_17_11 gram.y 4286, DomainConstraintElem and 19280, processCASbits",
    )]
    #[reject(
        variant(InitiallyDeferred),
        code = "0A000",
        message = "CHECK constraints cannot be marked DEFERRABLE",
        cite = "REL_17_11 gram.y 4286, DomainConstraintElem and 19280, processCASbits",
    )]
    #[config_attr(since = pg18, reject(
        variant(NotEnforced),
        code = "0A000",
        message = "CHECK constraints cannot be marked NOT ENFORCED",
        cite = "REL_18_6 gram.y 4384 and 4399, DomainConstraintElem and 19447, processCASbits",
    ))]
    #[config_attr(since = pg18, reject(
        variant(Enforced),
        code = "0A000",
        message = "CHECK constraints cannot be marked ENFORCED",
        cite = "REL_18_6 gram.y 4384 and 4399, DomainConstraintElem and 19447, processCASbits",
    ))]
    #[meta(since = "pg14")]
    pub enum DomainCheckAttr {
        #[token(NOT DEFERRABLE)]
        NotDeferrable,
        #[token(NOT VALID)]
        NotValid,
        #[token(NO INHERIT)]
        NoInherit,
        #[token(INITIALLY IMMEDIATE)]
        InitiallyImmediate,
        /// Refused: see the declared rejections of this enum.
        #[token(DEFERRABLE)]
        Deferrable,
        /// Refused, as `DEFERRABLE`.
        #[token(INITIALLY DEFERRED)]
        InitiallyDeferred,
        /// Refused. The word is a keyword only from 18.
        #[cfg(feature = "since-pg18")]
        #[token(NOT ENFORCED)]
        NotEnforced,
        /// Refused. The word is a keyword only from 18.
        #[cfg(feature = "since-pg18")]
        #[token(ENFORCED)]
        Enforced,
    }
}

// Added in 17: see `DomainCheckAttr`.
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// The `ConstraintAttributeSpec` entries that gram.y's `DomainConstraintElem`
    /// accepts after `NOT NULL`. `processCASbits` gets only a `no_inherit`
    /// pointer (REL_17_11 gram.y 4300-4302), and from 18 no pointer at all, so
    /// `NO INHERIT` is a raw-parser error there (REL_18_6 gram.y 4399-4401).
    ///
    /// Variant ordering: multi-keyword forms first.
    #[derive(Debug)]
    #[reject(
        variant(Deferrable),
        code = "0A000",
        message = "NOT NULL constraints cannot be marked DEFERRABLE",
        cite = "REL_17_11 gram.y 4300, DomainConstraintElem and 19280, processCASbits",
    )]
    #[reject(
        variant(InitiallyDeferred),
        code = "0A000",
        message = "NOT NULL constraints cannot be marked DEFERRABLE",
        cite = "REL_17_11 gram.y 4300, DomainConstraintElem and 19280, processCASbits",
    )]
    #[reject(
        variant(NotValid),
        code = "0A000",
        message = "NOT NULL constraints cannot be marked NOT VALID",
        cite = "REL_17_11 gram.y 4300, DomainConstraintElem and 19280, processCASbits",
    )]
    #[config_attr(since = pg18, reject(
        variant(NoInherit),
        code = "0A000",
        message = "NOT NULL constraints cannot be marked NO INHERIT",
        cite = "REL_18_6 gram.y 4384 and 4399, DomainConstraintElem and 19447, processCASbits",
    ))]
    #[config_attr(since = pg18, reject(
        variant(NotEnforced),
        code = "0A000",
        message = "NOT NULL constraints cannot be marked NOT ENFORCED",
        cite = "REL_18_6 gram.y 4384 and 4399, DomainConstraintElem and 19447, processCASbits",
    ))]
    #[config_attr(since = pg18, reject(
        variant(Enforced),
        code = "0A000",
        message = "NOT NULL constraints cannot be marked ENFORCED",
        cite = "REL_18_6 gram.y 4384 and 4399, DomainConstraintElem and 19447, processCASbits",
    ))]
    pub enum DomainNotNullAttr {
        #[token(NOT DEFERRABLE)]
        NotDeferrable,
        /// Removed in 18: REL_18_6 gram.y `DomainConstraintElem` passes no
        /// `no_inherit` pointer for `NOT NULL` (commit 14e87ffa5), so it is
        /// refused there.
        #[token(NO INHERIT)]
        NoInherit,
        #[token(INITIALLY IMMEDIATE)]
        InitiallyImmediate,
        /// Refused: see the declared rejections of this enum.
        #[token(DEFERRABLE)]
        Deferrable,
        /// Refused, as `DEFERRABLE`.
        #[token(INITIALLY DEFERRED)]
        InitiallyDeferred,
        /// Refused.
        #[token(NOT VALID)]
        NotValid,
        /// Refused. The word is a keyword only from 18.
        #[cfg(feature = "since-pg18")]
        #[token(NOT ENFORCED)]
        NotEnforced,
        /// Refused. The word is a keyword only from 18.
        #[cfg(feature = "since-pg18")]
        #[token(ENFORCED)]
        Enforced,
    }
}

// Added in 17: `DomainConstraint` (research, PostgreSQL 17, "Changes to existing
// statements"; REL_17_11 gram.y 4254-4307, 11552).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `CHECK (expr) ConstraintAttributeSpec` — Postgres' CHECK arm of
    /// `DomainConstraintElem` (the ALTER DOMAIN-specific form). Differs from
    /// CREATE DOMAIN's `ColConstraintElem` CHECK by carrying the full
    /// `ConstraintAttributeSpec` (e.g. `NOT VALID`) instead of `opt_no_inherit`.
    #[derive(Debug)]
    #[meta(since = "pg14", docs = "sql-createdomain: CHECK (expression)")]
    pub struct AlterDomainCheckConstraint {
        #[prefix(CHECK LPAREN)]
        #[suffix(RPAREN)]
        pub expr: boxed!(Expr),
        pub attrs: zero_or_many!(DomainCheckAttr),
    }
}

// Added in 17: `DomainConstraint` (research, PostgreSQL 17, "Changes to existing
// statements"; REL_17_11 gram.y 4254-4307, 11552).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `NOT NULL ConstraintAttributeSpec` — Postgres' NOT NULL arm of
    /// `DomainConstraintElem` (ALTER DOMAIN-specific form). The corpus
    /// exercises the bare `NOT NULL` form as well as the optional
    /// `ConstraintAttributeSpec` trailer the grammar allows.
    ///
    /// The `NOT NULL` keywords sit on the struct, not on the `attrs` field: a
    /// field-level `#[prefix(...)]` on a repeated field binds to each element, so
    /// it would demand one `NOT NULL` per attribute and reject the bare form
    /// (which has no attributes at all).
    #[derive(Debug)]
    #[prefix(NOT NULL)]
    #[meta(docs = "sql-createdomain: NOT NULL")]
    pub struct AlterDomainNotNullConstraint {
        pub attrs: zero_or_many!(DomainNotNullAttr),
    }
}

// Added in 17: `DomainConstraint` (research, PostgreSQL 17, "Changes to existing
// statements"; REL_17_11 gram.y 4254-4307, 11552).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// One body of an ALTER DOMAIN ADD constraint — Postgres'
    /// `DomainConstraintElem`.
    ///
    /// Variant ordering: variants begin with distinct keywords (`CHECK` /
    /// `NOT`), so order is for clarity only.
    #[derive(Debug)]
    #[meta(since = "pg14")]
    pub enum AlterDomainConstraintElem {
        Check(AlterDomainCheckConstraint),
        /// Added in 17: the shape that the widening of `ALTER DOMAIN ... ADD`
        /// adds. Before 17 the body is a `TableConstraint`, whose
        /// `ConstraintElem` has no bare `NOT NULL` (REL_16_15 gram.y 11392;
        /// REL_17_11 gram.y 4254-4307, 11552).
        #[config(since = pg17)]
        NotNull(AlterDomainNotNullConstraint),
    }
}

// Added in 17: `DomainConstraint` (research, PostgreSQL 17, "Changes to existing
// statements"; REL_17_11 gram.y 4254-4307, 11552).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `[CONSTRAINT name] DomainConstraintElem` on ALTER DOMAIN ADD —
    /// reuses the shared `DomainConstraintName` prefix from CREATE DOMAIN.
    #[derive(Debug)]
    #[meta(since = "pg14", docs = "sql-alterdomain: domain_constraint")]
    pub struct AlterDomainConstraint {
        pub name: Option<DomainConstraintName>,
        pub elem: AlterDomainConstraintElem,
    }
}

recursa::ast_node! {
    /// `ADD [CONSTRAINT name] DomainConstraintElem` — ADD action on ALTER DOMAIN.
    /// Before 17 it is `ADD TableConstraint`.
    #[derive(Debug)]
    #[meta(docs = "sql-alterdomain: ADD domain_constraint")]
    pub struct AlterDomainAdd {
        // Changed in 17: research, PostgreSQL 17, "Changes to existing
        // statements". REL_17_11 gram.y 11552 takes `DomainConstraint`;
        // REL_16_15 gram.y 11392 takes `TableConstraint`, and execution
        // rejects the kinds other than `CHECK`.
        // A widening, not an addition (ADR 0010, `docs/minimum-version.md`):
        // the newer type accepts everything the older one does, so both arms
        // only remove and neither records. The gate for what 17 adds belongs
        // to those shapes.
        #[cfg(feature = "since-pg17")]
        #[prefix(ADD)]
        pub constraint: AlterDomainConstraint,
        #[cfg(not(feature = "since-pg17"))]
        #[prefix(ADD)]
        pub constraint: crate::ast::ddl::table::TableConstraint,
    }
}

recursa::ast_node! {
    /// `DROP CONSTRAINT [IF EXISTS] name [CASCADE | RESTRICT]` — DROP CONSTRAINT
    /// action on ALTER DOMAIN.
    #[derive(Debug)]
    #[prefix(DROP CONSTRAINT)]
    #[meta(docs = "sql-alterdomain: DROP CONSTRAINT")]
    pub struct AlterDomainDropConstraint {
        pub if_exists: Option<IfExists>,
        pub name: crate::tokens::ColId,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `VALIDATE CONSTRAINT name` — VALIDATE action on ALTER DOMAIN.
    #[derive(Debug)]
    #[meta(docs = "sql-alterdomain: VALIDATE CONSTRAINT")]
    pub struct AlterDomainValidate {
        #[prefix(VALIDATE CONSTRAINT)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `RENAME CONSTRAINT old TO new` — RenameStmt branch for domain constraints.
    #[derive(Debug)]
    #[meta(docs = "sql-alterdomain: RENAME CONSTRAINT")]
    pub struct AlterDomainRenameConstraint {
        #[prefix(RENAME CONSTRAINT)]
        pub old_name: crate::tokens::ColId,
        #[prefix(TO)]
        pub new_name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `SET DEFAULT expr` — SET DEFAULT action on ALTER DOMAIN.
    #[derive(Debug)]
    #[meta(docs = "sql-alterdomain: SET/DROP DEFAULT")]
    pub struct AlterDomainSetDefault {
        #[prefix(SET DEFAULT)]
        pub expr: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `DROP DEFAULT` — DROP DEFAULT action on ALTER DOMAIN.
    #[derive(Debug)]
    #[meta(docs = "sql-alterdomain: SET/DROP DEFAULT")]
    pub enum AlterDomainDropDefault {
        #[token(DROP DEFAULT)]
        Value,
    }
}

recursa::ast_node! {
    /// `SET NOT NULL` — SET NOT NULL action on ALTER DOMAIN.
    #[derive(Debug)]
    #[meta(docs = "sql-alterdomain: SET/DROP NOT NULL")]
    pub enum AlterDomainSetNotNull {
        #[token(SET NOT NULL)]
        Value,
    }
}

recursa::ast_node! {
    /// `DROP NOT NULL` — DROP NOT NULL action on ALTER DOMAIN.
    #[derive(Debug)]
    #[meta(docs = "sql-alterdomain: SET/DROP NOT NULL")]
    pub enum AlterDomainDropNotNull {
        #[token(DROP NOT NULL)]
        Value,
    }
}

recursa::ast_node! {
    /// One action on `ALTER DOMAIN any_name action` — Postgres' `AlterDomainStmt`,
    /// `RenameStmt`, `AlterOwnerStmt` and `AlterObjectSchemaStmt` branches for
    /// domains.
    ///
    /// Variant ordering:
    /// - `SetNotNull` / `SetDefault` / `SetSchema` all begin with `SET`; the
    ///   two-token forms (`SetNotNull` = `SET NOT NULL`, `SetSchema` = `SET
    ///   SCHEMA`, `SetDefault` = `SET DEFAULT`) have distinct second tokens.
    /// - `DropNotNull` / `DropDefault` / `DropConstraint` all begin with
    ///   `DROP`; their second tokens (`NOT`, `DEFAULT`, `CONSTRAINT`) are
    ///   distinct.
    /// - `RenameConstraint` (two-token `RENAME CONSTRAINT`) must precede the
    ///   single-keyword `Rename` (`RENAME TO`) since both start with `RENAME`.
    // A large variant in some target versions: boxing it would change the AST of a published
    // crate.
    #[allow(clippy::large_enum_variant)]
    #[derive(Debug)]
    pub enum AlterDomainAction {
        Add(AlterDomainAdd),
        DropConstraint(AlterDomainDropConstraint),
        DropNotNull(AlterDomainDropNotNull),
        DropDefault(AlterDomainDropDefault),
        SetNotNull(AlterDomainSetNotNull),
        SetDefault(AlterDomainSetDefault),
        SetSchema(SetSchemaClause),
        Validate(AlterDomainValidate),
        RenameConstraint(AlterDomainRenameConstraint),
        Rename(RenameTo),
        Owner(OwnerTo),
    }
}

recursa::ast_node! {
    /// `ALTER DOMAIN any_name action` — Postgres' `AlterDomainStmt`,
    /// `RenameStmt`, `AlterOwnerStmt`, and `AlterObjectSchemaStmt` branches.
    #[derive(Debug)]
    #[meta(description = "Change the definition of a domain.", docs = "sql-alterdomain")]
    pub struct AlterDomainStmt {
        #[prefix(ALTER DOMAIN)]
        pub name: crate::ast::shared::names::AnyName,
        pub action: AlterDomainAction,
    }
}
