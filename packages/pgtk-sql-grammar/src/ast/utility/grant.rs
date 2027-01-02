//! GRANT, REVOKE, and ALTER DEFAULT PRIVILEGES.
//!
//! These statements share the privilege/grantee/target/role vocabulary;
//! ALTER DEFAULT PRIVILEGES wraps a grant or revoke body and reuses the
//! same `Privileges`/`GrantOption`/`RevokeGrantOptionFor` machinery, so
//! all three live in this file.

use crate::ast::shared::flags::DropBehavior;
use crate::ast::shared::names::{NameList, QualifiedName, RoleList, RoleSpec};

// --- GRANT / REVOKE / ALTER DEFAULT PRIVILEGES ---
//
// PostgreSQL has two related grammars sharing the GRANT/REVOKE keywords:
//
//   * Privilege grants:    `GRANT privileges ON target TO grantees …`
//                          `REVOKE [GRANT OPTION FOR] privileges ON target FROM …`
//   * Role-membership:     `GRANT roles TO roles [WITH …]`
//                          `REVOKE [{ADMIN|INHERIT|SET} OPTION FOR] roles FROM …`
//
// Both share `GRANT privileges` as the leading shape because `privilege_list`
// in the grammar accepts arbitrary ColIds (so role names parse as privileges).
// The disambiguator is the keyword after the leading list: `ON` →
// privilege-grant, `TO`/`FROM` → role-grant. Modeled by a common `Privileges`
// head followed by an alt body that peeks `ON` vs `TO`/`FROM`.
//
// ALTER DEFAULT PRIVILEGES embeds a privilege-only GRANT/REVOKE (no role
// membership form). The target is one of TABLES/SEQUENCES/FUNCTIONS/
// ROUTINES/SCHEMAS/TYPES (Postgres' `defacl_privilege_target`)
// and there are no `objects` — only the object-kind keyword.

recursa::ast_node! {
    /// `'(' column [, …] ')'` — the optional column list on `SELECT (a, b)` and
    /// related column-level privileges (Postgres' `opt_column_list` / `columnList`).
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct PrivColumnList {
        #[sep(COMMA)]
        pub cols: one_or_many!(crate::tokens::ColId),
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `privilege: ALTER SYSTEM_P`).
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `ALTER SYSTEM` privilege keyword — Postgres' `privilege: ALTER SYSTEM_P`.
    ///
    /// Modeled as its own struct so the multi-keyword form sorts before the
    /// `Named` variant in `Privilege` (longest-match-wins).
    #[derive(Debug)]
    #[meta(docs = "ddl-priv-alter-system")]
    pub enum AlterSystemPriv {
        #[token(ALTER SYSTEM)]
        Value,
    }
}

recursa::ast_node! {
    /// `SELECT [(columns)]` privilege.
    #[derive(Debug)]
    #[prefix(SELECT)]
    #[meta(docs = "ddl-priv-select")]
    pub struct SelectPriv {
        pub cols: Option<PrivColumnList>,
    }
}

recursa::ast_node! {
    /// `REFERENCES [(columns)]` privilege.
    #[derive(Debug)]
    #[prefix(REFERENCES)]
    #[meta(docs = "ddl-priv-references")]
    pub struct ReferencesPriv {
        pub cols: Option<PrivColumnList>,
    }
}

recursa::ast_node! {
    /// `CREATE [(columns)]` privilege.
    #[derive(Debug)]
    #[prefix(CREATE)]
    #[meta(docs = "ddl-priv-create")]
    pub struct CreatePriv {
        pub cols: Option<PrivColumnList>,
    }
}

recursa::ast_node! {
    /// `name [(columns)]` privilege — Postgres' `privilege: ColId opt_column_list`.
    ///
    /// Covers INSERT/UPDATE/DELETE/TRUNCATE/USAGE/EXECUTE/CONNECT/TEMPORARY/TEMP/
    /// MAINTAIN/TRIGGER and any role-name-as-privilege in the role-membership form.
    /// A `ColId` is no `RoleSpec`: `GRANT left TO a` is a syntax error, and
    /// `GRANT a TO left` is not (issue #261).
    #[derive(Debug)]
    pub struct NamedPriv {
        pub name: crate::tokens::ColId,
        pub cols: Option<PrivColumnList>,
    }
}

recursa::ast_node! {
    /// A single privilege — Postgres' `privilege` rule.
    ///
    /// Variant ordering: `AlterSystem` (two-keyword) before any single-token
    /// form so the longest match wins. SELECT/REFERENCES/CREATE come before
    /// `Named` because they are reserved keywords (so `Named`'s `Ident` won't
    /// accept them anyway) but listing them first makes the disambiguation
    /// explicit.
    #[derive(Debug)]
    pub enum Privilege {
        /// Added in 15: research, PostgreSQL 15, "Changes to existing statements".
        #[config(since = pg15)]
        AlterSystem(AlterSystemPriv),
        Select(SelectPriv),
        References(ReferencesPriv),
        Create(CreatePriv),
        Named(NamedPriv),
    }
}

recursa::ast_node! {
    /// `ALL` with no follow-up keyword or column list.
    #[derive(Debug)]
    #[meta(docs = "sql-grant: ALL PRIVILEGES")]
    pub enum AllBarePrivs {
        #[token(ALL)]
        Value,
    }
}

recursa::ast_node! {
    /// `ALL PRIVILEGES`.
    #[derive(Debug)]
    #[meta(docs = "sql-grant: ALL PRIVILEGES")]
    pub enum AllPrivilegesPrivs {
        #[token(ALL PRIVILEGES)]
        Value,
    }
}

recursa::ast_node! {
    /// `ALL (columns)` — column-scoped variant of `ALL`.
    #[derive(Debug)]
    pub struct AllColsPrivs {
        #[prefix(ALL)]
        pub cols: PrivColumnList,
    }
}

recursa::ast_node! {
    /// `ALL PRIVILEGES (columns)`.
    #[derive(Debug)]
    pub struct AllPrivilegesColsPrivs {
        #[prefix(ALL PRIVILEGES)]
        pub cols: PrivColumnList,
    }
}

recursa::ast_node! {
    /// `privilege [, …]` — non-`ALL` privilege list.
    #[derive(Debug)]
    pub struct PrivilegeList {
        #[sep(COMMA)]
        pub items: one_or_many!(Privilege),
    }
}

recursa::ast_node! {
    /// The leading privileges/role list of a GRANT/REVOKE — Postgres' `privileges`.
    ///
    /// Variant ordering: longest `ALL …` forms first; bare `ALL` last among the
    /// ALL-prefixed forms. `List` is the catch-all and must come after every
    /// `ALL`-prefixed variant because `ALL` is a hard keyword that `Privilege`'s
    /// `Named` won't accept anyway.
    #[derive(Debug)]
    pub enum Privileges {
        AllPrivilegesCols(AllPrivilegesColsPrivs),
        AllPrivileges(AllPrivilegesPrivs),
        AllCols(AllColsPrivs),
        All(AllBarePrivs),
        List(PrivilegeList),
    }
}

recursa::ast_node! {
    /// `TABLE name [, …]` — explicit-keyword table target.
    #[derive(Debug)]
    #[prefix(TABLE)]
    pub struct TableTarget {
        #[sep(COMMA)]
        pub names: one_or_many!(QualifiedName),
    }
}

recursa::ast_node! {
    /// `SEQUENCE name [, …]`.
    #[derive(Debug)]
    #[prefix(SEQUENCE)]
    pub struct SequenceTarget {
        #[sep(COMMA)]
        pub names: one_or_many!(QualifiedName),
    }
}

recursa::ast_node! {
    /// `FOREIGN DATA WRAPPER name [, …]`.
    #[derive(Debug)]
    pub struct ForeignDataWrapperTarget {
        #[prefix(FOREIGN DATA WRAPPER)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `FOREIGN SERVER name [, …]`.
    #[derive(Debug)]
    pub struct ForeignServerTarget {
        #[prefix(FOREIGN SERVER)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `FUNCTION sig [, …]` — uses the same `(name(args))` shape as `DROP FUNCTION`.
    #[derive(Debug)]
    #[prefix(FUNCTION)]
    pub struct FunctionTarget {
        #[sep(COMMA)]
        pub sigs: one_or_many!(crate::ast::ddl::function::DropFunctionTarget),
    }
}

recursa::ast_node! {
    /// `PROCEDURE sig [, …]`.
    #[derive(Debug)]
    #[prefix(PROCEDURE)]
    pub struct ProcedureTarget {
        #[sep(COMMA)]
        pub sigs: one_or_many!(crate::ast::ddl::function::DropFunctionTarget),
    }
}

recursa::ast_node! {
    /// `ROUTINE sig [, …]`.
    #[derive(Debug)]
    #[prefix(ROUTINE)]
    pub struct RoutineTarget {
        #[sep(COMMA)]
        pub sigs: one_or_many!(crate::ast::ddl::function::DropFunctionTarget),
    }
}

recursa::ast_node! {
    /// `DATABASE name [, …]`.
    #[derive(Debug)]
    pub struct DatabaseTarget {
        #[prefix(DATABASE)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `DOMAIN any_name [, …]`.
    #[derive(Debug)]
    pub struct DomainTarget {
        #[prefix(DOMAIN)]
        pub names: NameList,
    }
}

recursa::ast_node! {
    /// `LANGUAGE name [, …]`.
    #[derive(Debug)]
    pub struct LanguageTarget {
        #[prefix(LANGUAGE)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `LARGE OBJECT oid [, …]` — gram.y `LARGE_P OBJECT_P NumericOnly_list`
    /// (REL_17_11 gram.y 7796). An OID above `int32` lexes as an `FCONST`,
    /// so the list takes `NumericOnly`, not an integer (issue #88).
    #[derive(Debug)]
    #[prefix(LARGE OBJECT)]
    pub struct LargeObjectTarget {
        #[sep(COMMA)]
        pub oids: one_or_many!(crate::ast::shared::numbers::NumericOnly),
    }
}

recursa::ast_node! {
    /// `SCHEMA name [, …]`.
    #[derive(Debug)]
    pub struct SchemaTarget {
        #[prefix(SCHEMA)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `TABLESPACE name [, …]`.
    #[derive(Debug)]
    pub struct TablespaceTarget {
        #[prefix(TABLESPACE)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `TYPE any_name [, …]`.
    #[derive(Debug)]
    pub struct TypeTarget {
        #[prefix(TYPE)]
        pub names: NameList,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `privilege_target: PARAMETER parameter_name_list`).
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `PARAMETER name [, …]`.
    #[derive(Debug)]
    #[prefix(PARAMETER)]
    pub struct ParameterTarget {
        #[sep(COMMA)]
        pub names: one_or_many!(crate::ast::shared::names::ParameterName),
    }
}

recursa::ast_node! {
    /// `ALL TABLES IN SCHEMA name [, …]`.
    #[derive(Debug)]
    pub struct AllTablesInSchemaTarget {
        #[prefix(ALL TABLES IN SCHEMA)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `ALL SEQUENCES IN SCHEMA name [, …]`.
    #[derive(Debug)]
    pub struct AllSequencesInSchemaTarget {
        #[prefix(ALL SEQUENCES IN SCHEMA)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `ALL FUNCTIONS IN SCHEMA name [, …]`.
    #[derive(Debug)]
    pub struct AllFunctionsInSchemaTarget {
        #[prefix(ALL FUNCTIONS IN SCHEMA)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `ALL PROCEDURES IN SCHEMA name [, …]`.
    #[derive(Debug)]
    pub struct AllProceduresInSchemaTarget {
        #[prefix(ALL PROCEDURES IN SCHEMA)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `ALL ROUTINES IN SCHEMA name [, …]`.
    #[derive(Debug)]
    pub struct AllRoutinesInSchemaTarget {
        #[prefix(ALL ROUTINES IN SCHEMA)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// `qualified_name [, …]` — the bare-table form (no `TABLE` keyword).
    ///
    /// Postgres' grammar accepts this as `privilege_target: qualified_name_list`
    /// (OBJECT_TABLE). It must be the last `PrivilegeTarget` variant because the
    /// first token is an identifier — anything earlier whose first set is an
    /// identifier (none exist here, all targets start with keywords) would
    /// otherwise win.
    #[derive(Debug)]
    pub struct BareTablesTarget {
        #[sep(COMMA)]
        pub names: one_or_many!(QualifiedName),
    }
}

recursa::ast_node! {
    /// `privilege_target` — what comes between `ON` and `TO`/`FROM` in
    /// GRANT/REVOKE.
    ///
    /// Variant ordering: every `ALL X IN SCHEMA` form (multi-token) is first; then
    /// the keyword-prefixed object kinds in arbitrary order (each starts with a
    /// distinct keyword); finally `Bare` because its first set is an identifier,
    /// so it must not eat a keyword-led variant. `FOREIGN DATA WRAPPER` is listed
    /// before `FOREIGN SERVER` so the longer match wins (both start with
    /// `FOREIGN`).
    #[derive(Debug)]
    pub enum PrivilegeTarget {
        AllTablesInSchema(AllTablesInSchemaTarget),
        AllSequencesInSchema(AllSequencesInSchemaTarget),
        AllFunctionsInSchema(AllFunctionsInSchemaTarget),
        AllProceduresInSchema(AllProceduresInSchemaTarget),
        AllRoutinesInSchema(AllRoutinesInSchemaTarget),
        Table(TableTarget),
        Sequence(SequenceTarget),
        ForeignDataWrapper(ForeignDataWrapperTarget),
        ForeignServer(ForeignServerTarget),
        Function(FunctionTarget),
        Procedure(ProcedureTarget),
        Routine(RoutineTarget),
        Database(DatabaseTarget),
        Domain(DomainTarget),
        Language(LanguageTarget),
        LargeObject(LargeObjectTarget),
        Schema(SchemaTarget),
        Tablespace(TablespaceTarget),
        Type(TypeTarget),
        /// Added in 15: research, PostgreSQL 15, "Changes to existing statements".
        #[config(since = pg15)]
        Parameter(ParameterTarget),
        Bare(BareTablesTarget),
    }
}

recursa::ast_node! {
    /// `GROUP role` — a grantee with explicit `GROUP` prefix.
    #[derive(Debug)]
    pub struct GroupGrantee {
        #[prefix(GROUP)]
        pub role: RoleSpec,
    }
}

recursa::ast_node! {
    /// `grantee` — Postgres' grammar accepts either `[GROUP] RoleSpec` or `PUBLIC`.
    ///
    /// `PUBLIC` and the pseudo-roles `CURRENT_USER`/`CURRENT_ROLE`/`SESSION_USER`
    /// are scanned as plain `Ident`s by pgtk-sql's lexer (none are tokens here), so
    /// they round-trip through `RoleSpec` byte-faithfully. PostgreSQL's own
    /// `RoleSpec` rule recognises them by string match at parse time, giving an
    /// equivalent tree.
    ///
    /// Variant ordering: `Group` (two-token) before `Role` so longest match wins.
    #[derive(Debug)]
    pub enum Grantee {
        Group(GroupGrantee),
        Role(RoleSpec),
    }
}

recursa::ast_node! {
    /// `grantee [, …]` — comma-separated grantees.
    #[derive(Debug)]
    pub struct GranteeList {
        #[sep(COMMA)]
        pub items: one_or_many!(Grantee),
    }
}

recursa::ast_node! {
    /// `WITH GRANT OPTION` — privilege-grant trailing clause.
    #[derive(Debug)]
    #[meta(docs = "sql-grant-description-objects")]
    pub enum WithGrantOption {
        #[token(WITH GRANT OPTION)]
        Value,
    }
}

recursa::ast_node! {
    /// `GRANTED BY role` — optional grantor reference.
    #[derive(Debug)]
    pub struct GrantedBy {
        #[prefix(GRANTED BY)]
        pub role: RoleSpec,
    }
}

// Changed in 16: research, PostgreSQL 16, "Changes to existing statements"
// (REL_16_15 gram.y `grant_role_opt_list`, commits e3ce2de09, 3d14e171e).
// REL_15_19 gram.y 7752 has only `opt_grant_admin_option: WITH ADMIN OPTION`,
// which is this node with the `Admin` name and the `OPTION` value.
recursa::ast_node! {
    /// `{OPTION|TRUE|FALSE}` — the value of a role-grant `WITH` option.
    #[derive(Debug)]
    pub enum WithRoleOptValue {
        // `OPTION` alone is the 14 shape `WITH ADMIN OPTION`, so it records
        // nothing. `TRUE` and `FALSE` are the shapes that 16 adds (REL_15_19
        // gram.y `opt_grant_admin_option: WITH ADMIN OPTION`; REL_16_15
        // `grant_role_opt_value`, commit e3ce2de09).
        #[token(OPTION)]
        Option,
        #[config(since = pg16)]
        #[token(TRUE)]
        True,
        #[config(since = pg16)]
        #[token(FALSE)]
        False,
    }
}

recursa::ast_node! {
    /// The name of one role-grant `WITH` option — gram.y `grant_role_opt`'s
    /// `ColLabel` (REL_16_15 7827, REL_17_11 7970). The grammar takes any
    /// `ColLabel`; only `user.c` rejects a name other than `ADMIN`, `INHERIT`
    /// or `SET`, and parse analysis is not part of version parity
    /// (principle 9).
    ///
    /// REL_15_19 gram.y 7752 spells only `WITH ADMIN OPTION`, so `ADMIN` is the
    /// 14 shape and every other spelling is what 16 adds. The two variants
    /// together are gram.y's `ColLabel`, which is why neither widens an
    /// admission set.
    ///
    /// Variant ordering: `Admin` is one fixed keyword and `Other` admits
    /// `ColLabel` without it, so the two never overlap.
    #[derive(Debug)]
    pub enum GrantRoleOptionName {
        #[token(ADMIN)]
        Admin,
        /// Added in 16: research, PostgreSQL 16, "Changes to existing
        /// statements" (REL_16_15 gram.y 7827 `grant_role_opt: ColLabel
        /// grant_role_opt_value`, commits e3ce2de09, 3d14e171e).
        #[config(since = pg16)]
        Other(crate::tokens::RoleGrantOptionWord),
    }
}

recursa::ast_node! {
    /// `name value` pair — gram.y `grant_role_opt: ColLabel
    /// grant_role_opt_value` (REL_17_11 7970).
    #[derive(Debug)]
    pub struct WithRoleOpt {
        pub name: GrantRoleOptionName,
        pub value: WithRoleOptValue,
    }
}

recursa::ast_node! {
    /// `, opt` — one more option of a role-grant `WITH` list.
    #[derive(Debug)]
    #[prefix(COMMA)]
    pub struct WithRoleOptMore {
        pub opt: WithRoleOpt,
    }
}

// Changed in 16: 16 replaces REL_15_19 gram.y 7752
// `opt_grant_admin_option: WITH ADMIN OPTION` with `WITH grant_role_opt_list`
// (research, PostgreSQL 16, "Changes to existing statements"; REL_16_15 gram.y
// 7778, 7821). The newer form accepts the older one, so the gates sit on the
// two shapes it adds: a name other than `ADMIN`, and a second option.
recursa::ast_node! {
    /// `WITH opt [, …]` — role-grant trailing options block.
    #[derive(Debug)]
    pub struct WithRoleOpts {
        /// gram.y `WITH grant_role_opt_list` (REL_17_11 7921) has no `WITH_LA`
        /// twin, so `time` and `ordinality` can't name the first option.
        pub with: crate::ast::shared::flags::BareWith,
        pub first: WithRoleOpt,
        /// Added in 16: REL_15_19 gram.y 7752 takes one option and no comma,
        /// so a second option is what needs 16 (REL_16_15 gram.y 7821
        /// `grant_role_opt_list`).
        #[config(since = pg16)]
        pub more: zero_or_many!(WithRoleOptMore),
    }
}

recursa::ast_node! {
    /// `privileges ON target TO grantees …` — the privilege-grant body of
    /// GRANT, gram.y `GrantStmt` after `GRANT`.
    #[derive(Debug)]
    #[meta(docs = "sql-grant-description-objects")]
    pub struct GrantPrivilegeBody {
        pub privileges: Privileges,
        #[prefix(ON)]
        pub target: PrivilegeTarget,
        #[prefix(TO)]
        pub grantees: GranteeList,
        pub grant_option: Option<WithGrantOption>,
        pub granted_by: Option<GrantedBy>,
    }
}

recursa::ast_node! {
    /// `roles TO roles [WITH …] [GRANTED BY …]` — the role-membership body of
    /// GRANT, gram.y `GrantRoleStmt: GRANT privilege_list TO role_list …`
    /// (REL_17_11 gram.y 7910).
    ///
    /// The granted roles are a `privilege_list`, not `privileges`, so `ALL`
    /// is not a role list: `GRANT ALL TO r` is a syntax error (issue #53).
    #[derive(Debug)]
    #[meta(docs = "sql-grant-description-roles")]
    pub struct GrantRoleBody {
        pub granted: PrivilegeList,
        #[prefix(TO)]
        pub roles: RoleList,
        // A widening, not an addition (ADR 0010, `docs/minimum-version.md`):
        // `WITH ADMIN OPTION` parses in 14, so the field records nothing and
        // the gates sit inside `WithRoleOpts` on the shapes 16 adds.
        pub with: Option<WithRoleOpts>,
        pub granted_by: Option<GrantedBy>,
    }
}

recursa::ast_node! {
    /// The body of a `GRANT` — either the privilege-grant `privileges ON …
    /// TO …` or the role-membership `privilege_list TO …`.
    ///
    /// Variant ordering: the two bodies share a leading privilege list and
    /// part on the `ON` or `TO` after it.
    #[derive(Debug)]
    pub enum GrantBody {
        Privilege(GrantPrivilegeBody),
        Role(GrantRoleBody),
    }
}

recursa::ast_node! {
    /// `GRANT privileges ON target TO … | GRANT privilege_list TO roles …` —
    /// Postgres' `GrantStmt`/`GrantRoleStmt` unified.
    #[derive(Debug)]
    #[meta(description = "Define access privileges.", docs = "sql-grant")]
    pub struct GrantStmt {
        #[prefix(GRANT)]
        pub body: GrantBody,
    }
}

recursa::ast_node! {
    /// `GRANT privileges ON target TO …` — gram.y `GrantStmt` alone, the
    /// GRANT that a `CREATE SCHEMA` element can be (REL_17_11 gram.y 1598
    /// `schema_stmt`). A role grant is `GrantRoleStmt`, which is no schema
    /// element (issue #53).
    #[derive(Debug)]
    #[meta(docs = "sql-grant")]
    pub struct GrantPrivilegeStmt {
        #[prefix(GRANT)]
        pub body: GrantPrivilegeBody,
    }
}

recursa::ast_node! {
    /// `ON target FROM grantees …` — the privilege-revoke body.
    #[derive(Debug)]
    pub struct RevokePrivilegeBody {
        #[prefix(ON)]
        pub target: PrivilegeTarget,
        #[prefix(FROM)]
        pub grantees: GranteeList,
        pub granted_by: Option<GrantedBy>,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `FROM roles …` — the role-membership revoke body.
    #[derive(Debug)]
    pub struct RevokeRoleBody {
        #[prefix(FROM)]
        pub roles: RoleList,
        pub granted_by: Option<GrantedBy>,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `GRANT OPTION FOR` — the leading "revoke only the grant option" prefix on
    /// the privilege-revoke form.
    #[derive(Debug)]
    pub enum RevokeGrantOptionFor {
        #[token(GRANT OPTION FOR)]
        Value,
    }
}

// Changed in 16: research, PostgreSQL 16, "Changes to existing statements"
// (REL_16_15 gram.y 7805 `RevokeRoleStmt: REVOKE ColId OPTION FOR …`, commit
// e3ce2de09). REL_15_19 gram.y 7738 has only `REVOKE ADMIN OPTION FOR`. The
// newer form accepts the older one, so the gate sits on the spelling it adds.
recursa::ast_node! {
    /// The name of the option that `REVOKE … OPTION FOR` strips — gram.y's
    /// `ColId` (REL_16_15 7805). gram.y takes any `ColId` here and the catalog
    /// rejects a name other than `ADMIN`, `INHERIT` or `SET`.
    ///
    /// `ADMIN` is the one spelling REL_15_19 gram.y 7738 accepts, so it is its
    /// own variant and `Other` admits the rest of `ColId`. The two together are
    /// gram.y's `ColId`, so neither variant widens an admission set.
    ///
    /// Variant ordering: `Admin` is one fixed keyword and `Other` admits
    /// `ColId` without it, so the two never overlap.
    #[derive(Debug)]
    pub enum RevokeRoleOptionName {
        #[token(ADMIN)]
        Admin,
        /// Added in 16: see the comment above this node.
        #[config(since = pg16)]
        Other(crate::tokens::RoleRevokeOptionWord),
    }
}

recursa::ast_node! {
    /// `ColId OPTION FOR` — the role-revoke prefix that strips one option of
    /// an existing role grant.
    #[derive(Debug)]
    pub struct RevokeRoleOptionFor {
        #[suffix(OPTION FOR)]
        pub name: RevokeRoleOptionName,
    }
}

recursa::ast_node! {
    /// `REVOKE GRANT OPTION FOR privileges ON target FROM …` — gram.y
    /// `RevokeStmt`'s second arm. `GRANT` is a reserved keyword, so the role
    /// arm's `ColId` never spells it, and the prefix reaches only the
    /// privilege body.
    #[derive(Debug)]
    pub struct RevokeGrantOptionForm {
        #[prefix(GRANT OPTION FOR)]
        pub privileges: Privileges,
        pub body: RevokePrivilegeBody,
    }
}

recursa::ast_node! {
    /// `REVOKE ColId OPTION FOR roles FROM …` — gram.y `RevokeRoleStmt`'s
    /// second arm. It has no `ON target`, so the prefix reaches only the role
    /// body.
    #[derive(Debug)]
    pub struct RevokeRoleOptionForm {
        pub option_for: RevokeRoleOptionFor,
        /// gram.y `privilege_list`: the revoked roles, never `ALL`.
        pub privileges: PrivilegeList,
        pub body: RevokeRoleBody,
    }
}

recursa::ast_node! {
    /// `REVOKE privileges ON target FROM …` — the first arm of gram.y
    /// `RevokeStmt`.
    #[derive(Debug)]
    pub struct RevokePrivilegeForm {
        pub privileges: Privileges,
        pub body: RevokePrivilegeBody,
    }
}

recursa::ast_node! {
    /// `REVOKE privilege_list FROM roles …` — the first arm of gram.y
    /// `RevokeRoleStmt` (REL_17_11 gram.y 7935). The revoked roles are a
    /// `privilege_list`, so `REVOKE ALL FROM r` is a syntax error (issue
    /// #53).
    #[derive(Debug)]
    pub struct RevokeRoleForm {
        pub privileges: PrivilegeList,
        pub body: RevokeRoleBody,
    }
}

recursa::ast_node! {
    /// The three `REVOKE` forms. gram.y pairs each `OPTION FOR` prefix with
    /// one body: `GRANT OPTION FOR` belongs to `RevokeStmt`, which needs `ON
    /// target`, and `ColId OPTION FOR` belongs to `RevokeRoleStmt`, which has
    /// no `ON` (REL_17_11 gram.y `RevokeStmt` 7556, `RevokeRoleStmt` 7935).
    ///
    /// Variant ordering: the two prefixed forms first; `Privilege` and
    /// `Role` can begin with the same `ColId`, and they share a leading
    /// privilege list and part on the `ON` or `FROM` after it.
    #[derive(Debug)]
    pub enum RevokeForm {
        GrantOption(RevokeGrantOptionForm),
        RoleOption(RevokeRoleOptionForm),
        Privilege(RevokePrivilegeForm),
        Role(RevokeRoleForm),
    }
}

recursa::ast_node! {
    /// `REVOKE …` — Postgres' `RevokeStmt` and `RevokeRoleStmt` unified on the
    /// `REVOKE` keyword they share.
    #[derive(Debug)]
    #[prefix(REVOKE)]
    #[meta(description = "Remove access privileges.", docs = "sql-revoke")]
    pub struct RevokeStmt {
        pub form: RevokeForm,
    }
}

// -----------------------------------------------------------------------
// ALTER DEFAULT PRIVILEGES.
// -----------------------------------------------------------------------

recursa::ast_node! {
    /// `defacl_privilege_target` — the object-kind keyword inside ADP. Postgres
    /// only allows one of TABLES / SEQUENCES / FUNCTIONS / ROUTINES / SCHEMAS /
    /// TYPES, and from 18 LARGE OBJECTS. gram.y has no `PROCEDURES` arm
    /// (REL_17_11 gram.y 8075-8082; REL_14_24 gram.y `defacl_privilege_target`),
    /// so `PROCEDURES` has no variant (issue #58).
    #[derive(Debug)]
    #[meta(name = "Default Privileges Target")]
    pub enum DefAclTarget {
        #[token(TABLES)]
        Tables,
        #[token(SEQUENCES)]
        Sequences,
        #[token(FUNCTIONS)]
        Functions,
        #[token(ROUTINES)]
        Routines,
        #[token(SCHEMAS)]
        Schemas,
        #[token(TYPES)]
        Types,
        /// Added in 18: gram.y `defacl_privilege_target: LARGE_P OBJECTS_P`
        /// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18,
        /// item 8; REL_18_6 gram.y `defacl_privilege_target`).
        #[config(since = pg18)]
        #[token(LARGE OBJECTS)]
        LargeObjects,
    }
}

recursa::ast_node! {
    /// `GRANT privileges ON defacl_target TO grantees [WITH GRANT OPTION]` — the
    /// inner GRANT of ALTER DEFAULT PRIVILEGES.
    #[derive(Debug)]
    #[meta(name = "Default Privileges Grant")]
    pub struct DefAclGrant {
        #[prefix(GRANT)]
        pub privileges: Privileges,
        #[prefix(ON)]
        pub target: DefAclTarget,
        #[prefix(TO)]
        pub grantees: GranteeList,
        pub grant_option: Option<WithGrantOption>,
    }
}

recursa::ast_node! {
    /// `REVOKE [GRANT OPTION FOR] privileges ON defacl_target FROM grantees
    /// [CASCADE|RESTRICT]` — the inner REVOKE of ALTER DEFAULT PRIVILEGES. Note:
    /// no `GRANTED BY` in ADP's revoke per `gram.y`'s `DefACLAction`.
    #[derive(Debug)]
    #[prefix(REVOKE)]
    #[meta(name = "Default Privileges Revoke")]
    pub struct DefAclRevoke {
        pub grant_option_for: Option<RevokeGrantOptionFor>,
        pub privileges: Privileges,
        #[prefix(ON)]
        pub target: DefAclTarget,
        #[prefix(FROM)]
        pub grantees: GranteeList,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// The inner action of `ALTER DEFAULT PRIVILEGES`.
    #[derive(Debug)]
    #[meta(name = "Default Privileges Action")]
    pub enum DefAclAction {
        Grant(DefAclGrant),
        Revoke(DefAclRevoke),
    }
}

recursa::ast_node! {
    /// `FOR { ROLE | USER }` — Postgres' `FOR ROLE` and its `FOR USER` synonym.
    #[derive(Debug)]
    pub enum ForRoleOrUser {
        #[token(ROLE)]
        Role,
        #[token(USER)]
        User,
    }
}

recursa::ast_node! {
    /// `FOR { ROLE | USER } role [, …]` — restricts the default privileges to
    /// the listed role(s).
    #[derive(Debug)]
    #[meta(name = "Default Privileges For Role Option", docs = "sql-alterdefaultprivileges: target_role")]
    pub struct DefAclForRoleOption {
        #[prefix(FOR)]
        pub role_or_user: ForRoleOrUser,
        pub roles: RoleList,
    }
}

recursa::ast_node! {
    /// `IN SCHEMA name [, …]` — restricts the default privileges to listed
    /// schema(s).
    #[derive(Debug)]
    #[meta(name = "Default Privileges In Schema Option", docs = "sql-alterdefaultprivileges: schema_name")]
    pub struct DefAclInSchemaOption {
        #[prefix(IN SCHEMA)]
        pub names: crate::ast::shared::names::ColIdList,
    }
}

recursa::ast_node! {
    /// A single `DefACLOption` — either `FOR ROLE …` or `IN SCHEMA …`. The
    /// grammar allows them to repeat in arbitrary order, so an unordered list of
    /// these covers every legal form.
    #[derive(Debug)]
    #[meta(name = "Default Privileges Option")]
    pub enum DefAclOption {
        ForRole(DefAclForRoleOption),
        InSchema(DefAclInSchemaOption),
    }
}

recursa::ast_node! {
    /// `ALTER DEFAULT PRIVILEGES [DefACLOption …] (GRANT … | REVOKE …)`.
    #[derive(Debug)]
    #[prefix(ALTER DEFAULT PRIVILEGES)]
    #[meta(description = "Define the default access privileges of objects that are created later.", docs = "sql-alterdefaultprivileges")]
    pub struct AlterDefaultPrivilegesStmt {
        pub options: zero_or_many!(DefAclOption),
        pub action: DefAclAction,
    }
}
