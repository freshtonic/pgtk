//! ROLE DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::ddl::foreign::AlterGenericOptions;
use crate::ast::ddl::function::FuncArgType;
use crate::ast::ddl::table::CreateGenericOptions;
use crate::ast::shared::expr::Sconst;
use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// Optional `TEMP` or `TEMPORARY` modifier that can appear between `CREATE`
    /// and the object keyword for temporary objects (sequences, tables, views,
    /// etc.).
    ///
    /// Variant ordering: `Temporary` (longer) before `Temp` so the longer keyword
    /// wins longest-match disambiguation.
    #[derive(Debug)]
    pub enum TempModifier {
        #[token(TEMPORARY)]
        Temporary,
        #[token(TEMP)]
        Temp,
    }
}

recursa::ast_node! {
    /// A single `def_arg` value — Postgres' grammar:
    ///
    /// ```text
    /// def_arg: func_type
    ///        | reserved_keyword  (e.g. TRUE, FALSE, ANALYZE, ...)
    ///        | qual_all_Op
    ///        | NumericOnly
    ///        | Sconst
    ///        | NONE
    /// ```
    ///
    /// Variant ordering: the variants with a fixed keyword come first. `Numeric`
    /// comes before `QualOp` because they share `+` and `-` as a leading token:
    /// `Numeric` takes `+1` and `-2`, and `QualOp` a lone operator. `Type` is
    /// last. It takes each identifier and each type name.
    #[derive(Debug)]
    pub enum DefArg {
        #[token(DEFAULT)]
        Default,
        #[token(TRUE)]
        True,
        #[token(FALSE)]
        False,
        #[token(NONE)]
        None,
        #[token(ANY)]
        Any,
        /// Each other `reserved_keyword`, as in `sfunc = select`.
        Reserved(ReservedKeyword),
        String(Sconst),
        Numeric(NumericOnly),
        /// gram.y `qual_all_Op: all_Op`, as in `commutator = ===`.
        QualOp(crate::ast::shared::names::OperatorName),
        /// gram.y `qual_all_Op: OPERATOR '(' any_operator ')'`.
        DecoratedOp(DecoratedOperator),
        /// gram.y `func_type`. The support functions of the old `CREATE
        /// AGGREGATE` form are spelled this way too, `sfunc = f(int8, int4)`:
        /// to gram.y, `int8` is a column reference in the `expr_list` of the
        /// type modifiers.
        Type(FuncArgType),
    }
}

recursa::ast_node! {
    /// gram.y `reserved_keyword`, less the words that [`DefArg`] names itself:
    /// `ANY`, `DEFAULT`, `FALSE` and `TRUE`.
    #[derive(Debug, PartialEq, Eq)]
    pub enum ReservedKeyword {
        #[token(ALL)]
        All,
        #[token(ANALYSE)]
        Analyse,
        #[token(ANALYZE)]
        Analyze,
        #[token(AND)]
        And,
        #[token(ARRAY)]
        Array,
        #[token(AS)]
        As,
        #[token(ASC)]
        Asc,
        #[token(ASYMMETRIC)]
        Asymmetric,
        #[token(BOTH)]
        Both,
        #[token(CASE)]
        Case,
        #[token(CAST)]
        Cast,
        #[token(CHECK)]
        Check,
        #[token(COLLATE)]
        Collate,
        #[token(COLUMN)]
        Column,
        #[token(CONSTRAINT)]
        Constraint,
        #[token(CREATE)]
        Create,
        #[token(CURRENT_CATALOG)]
        CurrentCatalog,
        #[token(CURRENT_DATE)]
        CurrentDate,
        #[token(CURRENT_ROLE)]
        CurrentRole,
        #[token(CURRENT_TIME)]
        CurrentTime,
        #[token(CURRENT_TIMESTAMP)]
        CurrentTimestamp,
        #[token(CURRENT_USER)]
        CurrentUser,
        #[token(DEFERRABLE)]
        Deferrable,
        #[token(DESC)]
        Desc,
        #[token(DISTINCT)]
        Distinct,
        #[token(DO)]
        Do,
        #[token(ELSE)]
        Else,
        #[token(END)]
        End,
        #[token(EXCEPT)]
        Except,
        #[token(FETCH)]
        Fetch,
        #[token(FOR)]
        For,
        #[token(FOREIGN)]
        Foreign,
        #[token(FROM)]
        From,
        #[token(GRANT)]
        Grant,
        #[token(GROUP)]
        Group,
        #[token(HAVING)]
        Having,
        #[token(IN)]
        In,
        #[token(INITIALLY)]
        Initially,
        #[token(INTERSECT)]
        Intersect,
        #[token(INTO)]
        Into,
        #[token(LATERAL)]
        Lateral,
        #[token(LEADING)]
        Leading,
        #[token(LIMIT)]
        Limit,
        #[token(LOCALTIME)]
        Localtime,
        #[token(LOCALTIMESTAMP)]
        Localtimestamp,
        #[token(NOT)]
        Not,
        #[token(NULL)]
        Null,
        #[token(OFFSET)]
        Offset,
        #[token(ON)]
        On,
        #[token(ONLY)]
        Only,
        #[token(OR)]
        Or,
        #[token(ORDER)]
        Order,
        #[token(PLACING)]
        Placing,
        #[token(PRIMARY)]
        Primary,
        #[token(REFERENCES)]
        References,
        #[token(RETURNING)]
        Returning,
        #[token(SELECT)]
        Select,
        #[token(SESSION_USER)]
        SessionUser,
        #[token(SOME)]
        Some,
        #[token(SYMMETRIC)]
        Symmetric,
        // Added in 16: REL_16_15 kwlist.h. REL_15_19 has no such keyword.
        #[config(since = pg16)]
        #[token(SYSTEM_USER)]
        SystemUser,
        #[token(TABLE)]
        Table,
        #[token(THEN)]
        Then,
        #[token(TO)]
        To,
        #[token(TRAILING)]
        Trailing,
        #[token(UNION)]
        Union,
        #[token(UNIQUE)]
        Unique,
        #[token(USER)]
        User,
        #[token(USING)]
        Using,
        #[token(VARIADIC)]
        Variadic,
        #[token(WHEN)]
        When,
        #[token(WHERE)]
        Where,
        #[token(WINDOW)]
        Window,
        #[token(WITH)]
        With,
    }
}

recursa::ast_node! {
    /// `value` separator on `def_elem` — Postgres uses `'='`.
    ///
    /// One-variant enum so the AST has a typed node where the literal sits.
    #[derive(Debug)]
    pub struct DefElemValue {
        #[prefix(EQ)]
        pub arg: DefArg,
    }
}

recursa::ast_node! {
    /// One entry in a `def_list` — `name [= value]`.
    ///
    /// The name is `AliasName` so any keyword or identifier is accepted (Postgres
    /// `ColLabel` permits every keyword class). The value is optional: some
    /// CREATE TYPE base-type forms use bare names like `passedbyvalue`.
    #[derive(Debug)]
    pub struct DefElem {
        pub name: literal::AliasName,
        pub value: Option<DefElemValue>,
    }
}

recursa::ast_node! {
    /// A parenthesised `def_list`: `(name [= value], ...)`.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct DefList {
        #[sep(COMMA)]
        pub items: one_or_many!(DefElem),
    }
}

recursa::ast_node! {
    /// Password value in `PASSWORD { sconst | NULL }` — Postgres'
    /// `AlterOptRoleElem` PASSWORD branch.
    #[derive(Debug)]
    pub enum PasswordValue {
        #[token(NULL)]
        Null,
        /// An `Sconst`: plain, `E'…'` or `U&'…'`.
        String(Sconst),
    }
}

recursa::ast_node! {
    /// `[ENCRYPTED | UNENCRYPTED] PASSWORD value` — the PASSWORD branches of
    /// Postgres' `AlterOptRoleElem` (REL_17_11 gram.y 1209-1230):
    ///
    /// ```text
    /// PASSWORD Sconst | PASSWORD NULL_P
    /// | ENCRYPTED PASSWORD Sconst | UNENCRYPTED PASSWORD Sconst
    /// ```
    ///
    /// Only the plain form takes `NULL`, so `ENCRYPTED PASSWORD NULL` is a
    /// syntax error (issue #53). `ENCRYPTED` is a backward-compat noise word
    /// (passwords are always encrypted today). The action of the
    /// `UNENCRYPTED PASSWORD` form always raises an error (REL_17_11 gram.y
    /// 1231; REL_14_24 gram.y 1108), so the form has no variant (issue #55).
    ///
    /// Variant ordering: the two forms part on their first keyword.
    #[derive(Debug)]
    #[meta(docs = "sql-createrole: [ ENCRYPTED ] PASSWORD 'password'")]
    pub enum PasswordOption {
        /// `PASSWORD { Sconst | NULL }`.
        Plain(#[prefix(PASSWORD)] PasswordValue),
        /// `ENCRYPTED PASSWORD Sconst`.
        Encrypted(#[prefix(ENCRYPTED PASSWORD)] Sconst),
    }
}

recursa::ast_node! {
    /// `CONNECTION LIMIT signed_iconst` — role-attribute connection limit.
    #[derive(Debug)]
    #[meta(docs = "sql-createrole: CONNECTION LIMIT connlimit")]
    pub struct ConnectionLimitOption {
        #[prefix(CONNECTION LIMIT)]
        pub value: SignedIconst,
    }
}

recursa::ast_node! {
    /// `VALID UNTIL sconst` — role-attribute expiry.
    #[derive(Debug)]
    #[meta(docs = "sql-createrole: VALID UNTIL 'timestamp'")]
    pub struct ValidUntilOption {
        #[prefix(VALID UNTIL)]
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// `IN { ROLE | GROUP } role_list` — role membership target list.
    ///
    /// Variant ordering: keyword kind discriminates first; both are single-token.
    #[derive(Debug)]
    pub enum InRoleOrGroup {
        #[token(ROLE)]
        Role,
        #[token(GROUP)]
        Group,
    }
}

recursa::ast_node! {
    /// `IN { ROLE | GROUP } role [, ...]` — Postgres' `CreateOptRoleElem`
    /// `IN_P ROLE`/`IN_P GROUP_P` branch.
    #[derive(Debug)]
    #[meta(docs = "sql-createrole: IN ROLE role_name")]
    pub struct InRoleOption {
        #[prefix(IN)]
        pub kind: InRoleOrGroup,
        pub roles: RoleList,
    }
}

recursa::ast_node! {
    /// `SYSID iconst` — legacy noise option preserved for backward compat.
    #[derive(Debug)]
    #[meta(name = "System Identifier Option", docs = "sql-createrole: SYSID uid")]
    pub struct SysIdOption {
        #[prefix(SYSID)]
        pub value: literal::IntegerLit,
    }
}

recursa::ast_node! {
    /// `ADMIN role_list` — `CreateOptRoleElem` ADMIN branch (creates role with
    /// admin members).
    #[derive(Debug)]
    #[meta(docs = "sql-createrole: ADMIN role_name")]
    pub struct AdminOption {
        #[prefix(ADMIN)]
        pub roles: RoleList,
    }
}

recursa::ast_node! {
    /// `ROLE role_list` — `CreateOptRoleElem` ROLE branch (creates role with
    /// child members).
    #[derive(Debug)]
    #[meta(docs = "sql-createrole: ROLE role_name")]
    pub struct RoleMembersOption {
        #[prefix(ROLE)]
        pub roles: RoleList,
    }
}

recursa::ast_node! {
    /// `USER role_list` — legacy `CREATE GROUP name [WITH] USER u1, u2`
    /// (supported but undocumented for ALTER GROUP); also matches
    /// `AlterOptRoleElem`'s undocumented `USER role_list` branch.
    #[derive(Debug)]
    pub struct UserMembersOption {
        #[prefix(USER)]
        pub roles: RoleList,
    }
}

recursa::ast_node! {
    /// A single CREATE ROLE / CREATE USER / CREATE GROUP option — Postgres'
    /// `CreateOptRoleElem`. Options are unordered and repeatable.
    ///
    /// Variant ordering: multi-keyword forms (`IN ROLE`, `CONNECTION LIMIT`,
    /// `VALID UNTIL`, `ENCRYPTED PASSWORD`) before any
    /// single-keyword form they share a first-token with, so longest-match-wins
    /// disambiguates. `ROLE role_list` and `IN ROLE …` both start with `ROLE`/
    /// `IN` so the longer `IN ROLE` form wins on its leading `IN`.
    #[derive(Debug)]
    pub enum CreateRoleOption {
        // Multi-keyword forms first.
        InRole(InRoleOption),
        ConnectionLimit(ConnectionLimitOption),
        ValidUntil(ValidUntilOption),
        Password(PasswordOption),
        SysId(SysIdOption),
        Admin(AdminOption),
        Role(RoleMembersOption),
        User(UserMembersOption),
        // Single-keyword forms — soft keywords for the role-attribute names.
        #[token(SUPERUSER)]
        Superuser,
        #[token(NOSUPERUSER)]
        NoSuperuser,
        #[token(CREATEDB)]
        CreateDb,
        #[token(NOCREATEDB)]
        NoCreateDb,
        #[token(CREATEROLE)]
        CreateRole,
        #[token(NOCREATEROLE)]
        NoCreateRole,
        #[token(INHERIT)]
        Inherit,
        #[token(NOINHERIT)]
        NoInherit,
        #[token(LOGIN)]
        Login,
        #[token(NOLOGIN)]
        NoLogin,
        #[token(REPLICATION)]
        Replication,
        #[token(NOREPLICATION)]
        NoReplication,
        #[token(BYPASSRLS)]
        BypassRls,
        #[token(NOBYPASSRLS)]
        NoBypassRls,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(
        description = "Define a new database role. CREATE GROUP is an older form of CREATE ROLE.",
    )]
    #[meta(docs = "sql-creategroup")]
    pub struct CreateGroupStmt {
        #[prefix(CREATE GROUP)]
        pub name: RoleId,
        /// gram.y `CREATE GROUP RoleId opt_with OptRoleList`: one
        /// optional `WITH` before the whole list, so `WITH LOGIN WITH
        /// SUPERUSER` is a syntax error (issue #24).
        #[presence(WITH)]
        pub with: bool,
        pub options: zero_or_many!(CreateRoleOption),
    }
}

recursa::ast_node! {
    /// `DROP GROUP [IF EXISTS] role [, ...]` — no `CASCADE`/`RESTRICT`.
    #[derive(Debug)]
    #[prefix(DROP GROUP)]
    #[meta(description = "Remove a database role. DROP GROUP is an older form of DROP ROLE.", docs = "sql-dropgroup")]
    pub struct DropGroupStmt {
        pub if_exists: Option<IfExists>,
        pub roles: RoleList,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(description = "Define a new database role.", docs = "sql-createrole")]
    pub struct CreateRoleStmt {
        #[prefix(CREATE ROLE)]
        pub name: RoleId,
        /// gram.y `CREATE ROLE RoleId opt_with OptRoleList`: one
        /// optional `WITH` before the whole list, so `WITH LOGIN WITH
        /// SUPERUSER` is a syntax error (issue #24).
        #[presence(WITH)]
        pub with: bool,
        pub options: zero_or_many!(CreateRoleOption),
    }
}

recursa::ast_node! {
    /// `DROP ROLE [IF EXISTS] role [, ...]` — no `CASCADE`/`RESTRICT`.
    #[derive(Debug)]
    #[prefix(DROP ROLE)]
    #[meta(description = "Remove a database role.", docs = "sql-droprole")]
    pub struct DropRoleStmt {
        pub if_exists: Option<IfExists>,
        pub roles: RoleList,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(description = "Define a new database role that can log in.", docs = "sql-createuser")]
    pub struct CreateUserStmt {
        #[prefix(CREATE USER)]
        pub name: RoleId,
        /// gram.y `CREATE USER RoleId opt_with OptRoleList`: one
        /// optional `WITH` before the whole list, so `WITH LOGIN WITH
        /// SUPERUSER` is a syntax error (issue #24).
        #[presence(WITH)]
        pub with: bool,
        pub options: zero_or_many!(CreateRoleOption),
    }
}

recursa::ast_node! {
    /// `DROP USER [IF EXISTS] role [, ...]` — no `CASCADE`/`RESTRICT`.
    #[derive(Debug)]
    #[prefix(DROP USER)]
    #[meta(description = "Remove a database role.", docs = "sql-dropuser")]
    pub struct DropUserStmt {
        pub if_exists: Option<IfExists>,
        pub roles: RoleList,
    }
}

recursa::ast_node! {
    /// A single option in an `AlterOptRoleList` — Postgres' `AlterOptRoleElem`.
    ///
    /// This is a strict subset of [`CreateRoleOption`] / `CreateOptRoleElem`:
    /// the create-only options (`SYSID iconst`, `ADMIN role_list`, `ROLE
    /// role_list`, `IN ROLE role_list`, `IN GROUP role_list`) are excluded by
    /// gram.y. `USER role_list` is allowed (officially undocumented; supported
    /// "for use by ALTER GROUP", per the gram.y comment).
    ///
    /// Variant ordering: multi-keyword forms (`CONNECTION LIMIT`, `VALID
    /// UNTIL`, `[ENCRYPTED] PASSWORD`) before any single-keyword
    /// form they share a first-token with — though here they have disjoint
    /// first tokens, order is for clarity. The bare attribute keywords
    /// (`SUPERUSER` etc.) are all distinct soft keywords.
    #[derive(Debug)]
    pub enum AlterRoleOption {
        // Multi-keyword forms first.
        ConnectionLimit(ConnectionLimitOption),
        ValidUntil(ValidUntilOption),
        Password(PasswordOption),
        User(UserMembersOption),
        // Single-keyword forms — soft keywords for the role-attribute names.
        #[token(SUPERUSER)]
        Superuser,
        #[token(NOSUPERUSER)]
        NoSuperuser,
        #[token(CREATEDB)]
        CreateDb,
        #[token(NOCREATEDB)]
        NoCreateDb,
        #[token(CREATEROLE)]
        CreateRole,
        #[token(NOCREATEROLE)]
        NoCreateRole,
        #[token(INHERIT)]
        Inherit,
        #[token(NOINHERIT)]
        NoInherit,
        #[token(LOGIN)]
        Login,
        #[token(NOLOGIN)]
        NoLogin,
        #[token(REPLICATION)]
        Replication,
        #[token(NOREPLICATION)]
        NoReplication,
        #[token(BYPASSRLS)]
        BypassRls,
        #[token(NOBYPASSRLS)]
        NoBypassRls,
    }
}

recursa::ast_node! {
    /// `ALL [IN DATABASE name] SetResetClause` — gram.y `AlterRoleSetStmt:
    /// ALTER ROLE ALL opt_in_database SetResetClause` (REL_17_11 gram.y 1386).
    /// `ALL` takes only a SET or a RESET (issue #53).
    #[derive(Debug)]
    pub struct AlterRoleAll {
        #[prefix(ALL)]
        pub set_reset: AlterRoleSetReset,
    }
}

recursa::ast_node! {
    /// `IN DATABASE name` — Postgres' `opt_in_database` clause on
    /// `AlterRoleSetStmt`. Scopes a SET/RESET to a particular database.
    #[derive(Debug)]
    #[meta(docs = "sql-alterrole: database_name")]
    pub struct InDatabaseClause {
        #[prefix(IN DATABASE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `SET set_rest | VariableResetStmt` — Postgres' `SetResetClause`.
    ///
    /// The `SET` half is the whole of `set_rest`, so every special form of a
    /// top-level unscoped `SET` is legal here: `ALTER ROLE r SET TIME ZONE
    /// 'UTC'` and `ALTER DATABASE d SET TRANSACTION ISOLATION LEVEL
    /// SERIALIZABLE` are accepted. `LOCAL` and `SESSION` are not, because
    /// `SetResetClause` names the literal `SET` itself.
    ///
    /// Reuses [`crate::ast::session::set_reset::SetUnscoped`] (`SET set_rest`)
    /// and [`crate::ast::session::set_reset::ResetStmt`]
    /// (`VariableResetStmt`); both start with their own keyword, so the two
    /// variants are keyword-disjoint.
    #[derive(Debug)]
    pub enum SetResetClause {
        Set(crate::ast::session::set_reset::SetUnscoped),
        Reset(crate::ast::session::set_reset::ResetStmt),
    }
}

recursa::ast_node! {
    /// `[IN DATABASE name] SetResetClause` — the body of `AlterRoleSetStmt`.
    #[derive(Debug)]
    pub struct AlterRoleSetReset {
        pub in_database: Option<InDatabaseClause>,
        pub clause: SetResetClause,
    }
}

recursa::ast_node! {
    /// `WITH AlterOptRoleList` — Postgres' `opt_with AlterOptRoleList` form
    /// when the explicit `WITH` keyword is present. The option list itself
    /// may be empty (gram.y's `AlterOptRoleList` is right-recursive with an
    /// `/* EMPTY */` base case).
    #[derive(Debug)]
    #[prefix(WITH)]
    pub struct AlterRoleWithOptions {
        pub options: zero_or_many!(AlterRoleOption),
    }
}

recursa::ast_node! {
    /// One non-empty `AlterOptRoleList` (no leading `WITH`) — at least one
    /// option. The empty list is an absent [`AlterRoleSpecAction::action`].
    #[derive(Debug)]
    pub struct AlterRoleOptionsOnly {
        pub options: one_or_many!(AlterRoleOption),
    }
}

recursa::ast_node! {
    /// One action on `ALTER ROLE role_spec`/`ALTER USER role_spec` — covers
    /// Postgres' `AlterRoleStmt` (`[WITH] AlterOptRoleList`) and
    /// `AlterRoleSetStmt` (`[IN DATABASE name] SetResetClause`). The `RENAME
    /// TO` branch of `RenameStmt` names a `RoleId`, so it is
    /// [`AlterRoleRename`].
    ///
    /// Variant ordering: keyword-distinct branches first (`SetReset` on
    /// `IN`/`SET`/`RESET`, `With` on `WITH`). The
    /// catch-all `Options` is last; its peek is the union of all
    /// [`AlterRoleOption`] first tokens (the soft attribute keywords and
    /// `PASSWORD`/`CONNECTION`/`VALID`/`ENCRYPTED`/`USER`),
    /// none of which collide with `IN`/`SET`/`RESET`/`WITH`.
    #[derive(Debug)]
    pub enum AlterRoleAction {
        SetReset(AlterRoleSetReset),
        With(AlterRoleWithOptions),
        Options(AlterRoleOptionsOnly),
    }
}

recursa::ast_node! {
    /// `ALTER GROUP role_spec { ADD | DROP } USER role_list` — Postgres'
    /// `AlterGroupStmt` add/drop form.
    ///
    /// Variant ordering: `ADD` and `DROP` are keyword-disjoint.
    #[derive(Debug)]
    pub enum AddDrop {
        #[token(ADD)]
        Add,
        #[token(DROP)]
        Drop,
    }
}

recursa::ast_node! {
    /// `{ ADD | DROP } USER role_list` — body of Postgres' `AlterGroupStmt`.
    #[derive(Debug)]
    pub struct AlterGroupUsers {
        pub add_drop: AddDrop,
        #[prefix(USER)]
        pub roles: RoleList,
    }
}

recursa::ast_node! {
    /// `RoleId RENAME TO RoleId` — the `RenameStmt` branches `ALTER ROLE
    /// RoleId RENAME TO RoleId`, `ALTER USER RoleId RENAME TO RoleId` and
    /// `ALTER GROUP_P RoleId RENAME TO RoleId` (REL_17_11 gram.y 9761, 9771
    /// and 9358). Both names are `RoleId`, so `ALTER ROLE CURRENT_ROLE RENAME
    /// TO r` is rejected (issue #53).
    #[derive(Debug)]
    pub struct AlterRoleRename {
        pub name: RoleId,
        #[prefix(RENAME TO)]
        pub new_name: RoleId,
    }
}

recursa::ast_node! {
    /// `role_spec { ADD | DROP } USER role_list` — gram.y `AlterGroupStmt`.
    #[derive(Debug)]
    pub struct AlterGroupMembers {
        pub name: RoleSpec,
        pub users: AlterGroupUsers,
    }
}

recursa::ast_node! {
    /// The body of `ALTER GROUP` — Postgres' `AlterGroupStmt` (`role_spec
    /// add_drop USER role_list`) and the `RENAME TO` branch of `RenameStmt`.
    ///
    /// Variant ordering: both start with a role word and part on the
    /// `RENAME`, `ADD` or `DROP` after it.
    #[derive(Debug)]
    pub enum AlterGroupBody {
        Rename(AlterRoleRename),
        Members(AlterGroupMembers),
    }
}

recursa::ast_node! {
    /// `ALTER GROUP …` — Postgres' `AlterGroupStmt` (`add_drop USER
    /// role_list`) plus the `RENAME TO` branch from `RenameStmt`.
    #[derive(Debug)]
    #[meta(description = "Change the name or the members of a role.", docs = "sql-altergroup")]
    pub struct AlterGroupStmt {
        #[prefix(ALTER GROUP)]
        pub body: AlterGroupBody,
    }
}

recursa::ast_node! {
    /// `role_spec action` — `ALTER ROLE` or `ALTER USER` with a role and an
    /// option list or a SET or RESET.
    #[derive(Debug)]
    pub struct AlterRoleSpecAction {
        pub role: RoleSpec,
        /// Absent in `ALTER ROLE r`: gram.y `AlterRoleStmt: ALTER ROLE RoleSpec
        /// opt_with AlterOptRoleList`, where both can be empty.
        pub action: Option<AlterRoleAction>,
    }
}

recursa::ast_node! {
    /// The body of `ALTER ROLE` and `ALTER USER`: gram.y `AlterRoleStmt`,
    /// `AlterRoleSetStmt` and the `RENAME TO` branch of `RenameStmt`.
    ///
    /// Variant ordering: `All` leads with its keyword. `Rename` and `Role`
    /// start with a role word and part on the `RENAME` after it.
    #[derive(Debug)]
    pub enum AlterRoleBody {
        All(AlterRoleAll),
        Rename(AlterRoleRename),
        Role(AlterRoleSpecAction),
    }
}

recursa::ast_node! {
    /// `ALTER ROLE …` — Postgres' `AlterRoleStmt`, `AlterRoleSetStmt`, and
    /// the `RENAME TO` branch from `RenameStmt`.
    #[derive(Debug)]
    #[meta(description = "Change a database role.", docs = "sql-alterrole")]
    pub struct AlterRoleStmt {
        #[prefix(ALTER ROLE)]
        pub body: AlterRoleBody,
    }
}

recursa::ast_node! {
    /// Postgres' `auth_ident` — the authorization identifier on
    /// `CREATE/ALTER/DROP USER MAPPING FOR ...`.
    ///
    /// gram.y: `auth_ident: RoleSpec | USER` — either a role spec (plain
    /// identifier; the reserved-word pseudo-roles `current_user`,
    /// `current_role`, `session_user`, `public` are not modelled as keywords
    /// in pgtk-sql's lexer and thus arrive here as plain `Ident`s) or the
    /// literal `USER` keyword meaning the current user.
    ///
    /// Variant ordering: `User` is the `USER` hard keyword, `Role` is a
    /// plain `Ident` — keyword-disjoint, so order is for clarity.
    #[derive(Debug)]
    #[meta(docs = "sql-createusermapping: user_name")]
    pub enum UserMappingFor {
        #[token(USER)]
        User,
        Role(RoleSpec),
    }
}

recursa::ast_node! {
    /// `CREATE USER MAPPING [IF NOT EXISTS] FOR auth_ident SERVER name
    /// [OPTIONS (...)]` — Postgres' `CreateUserMappingStmt`.
    #[derive(Debug)]
    #[prefix(CREATE USER MAPPING)]
    #[meta(description = "Define a new mapping of a user to a foreign server.", docs = "sql-createusermapping")]
    pub struct CreateUserMappingStmt {
        pub if_not_exists: Option<IfNotExists>,
        #[prefix(FOR)]
        pub auth_ident: UserMappingFor,
        #[prefix(SERVER)]
        pub server_name: crate::tokens::ColId,
        pub options: Option<CreateGenericOptions>,
    }
}

recursa::ast_node! {
    /// `ALTER USER MAPPING FOR auth_ident SERVER name OPTIONS (...)` —
    /// Postgres' `AlterUserMappingStmt`. The `OPTIONS` clause is mandatory
    /// in gram.y.
    #[derive(Debug)]
    #[meta(description = "Change the definition of a user mapping.", docs = "sql-alterusermapping")]
    pub struct AlterUserMappingStmt {
        #[prefix(ALTER USER MAPPING FOR)]
        pub auth_ident: UserMappingFor,
        #[prefix(SERVER)]
        pub server_name: crate::tokens::ColId,
        pub options: AlterGenericOptions,
    }
}

recursa::ast_node! {
    /// `DROP USER MAPPING [IF EXISTS] FOR auth_ident SERVER name` —
    /// Postgres' `DropUserMappingStmt`. No CASCADE/RESTRICT (gram.y
    /// comment: "XXX you'd think this should have a CASCADE/RESTRICT
    /// option, even if it's only pro forma; but the SQL standard doesn't
    /// show one.").
    #[derive(Debug)]
    #[prefix(DROP USER MAPPING)]
    #[meta(description = "Remove a user mapping for a foreign server.", docs = "sql-dropusermapping")]
    pub struct DropUserMappingStmt {
        pub if_exists: Option<IfExists>,
        #[prefix(FOR)]
        pub auth_ident: UserMappingFor,
        #[prefix(SERVER)]
        pub server_name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `ALTER USER …` — Postgres' `AlterRoleStmt`
    /// / `AlterRoleSetStmt` (USER alias for ROLE) plus the `RENAME TO`
    /// branch from `RenameStmt`.
    ///
    /// The `ALTER USER MAPPING ...` form lives in its own top-level
    /// [`AlterUserMappingStmt`] / `Statement::AlterUserMapping`; the
    /// `Statement` enum dispatches on the three-keyword `ALTER USER
    /// MAPPING` lead before the bare `ALTER USER` variant.
    #[derive(Debug)]
    #[meta(description = "Change a database role.", docs = "sql-alteruser")]
    pub struct AlterUserStmt {
        #[prefix(ALTER USER)]
        pub body: AlterRoleBody,
    }
}
