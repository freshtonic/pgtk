/// CREATE TABLE statement AST.
use crate::ast::shared::expr::{CastType, Expr};
use crate::ast::shared::flags::DropBehavior;
use crate::ast::shared::names::QualifiedName;
use crate::tokens::literal;

// ---------------------------------------------------------------------------
// Additional imports for the ALTER/DROP types appended to this file as part
// of the DDL physical-extraction migration. Glob imports keep cross-batch
// type references resolvable regardless of migration order; a polish pass
// will tighten these once the migration completes.
use crate::ast::ddl::database::SetTablespaceClause;
use crate::ast::ddl::foreign::AlterGenericOptions;
use crate::ast::ddl::index::{AllInTablespaceBody, ResetReloptions, SetReloptions};
use crate::ast::ddl::materialized_view::ColumnCompressionTarget;
// Added in 15: research, PostgreSQL 15, "Changes to existing statements".
#[cfg(feature = "since-pg15")]
use crate::ast::ddl::materialized_view::SetAccessMethodClause;
use crate::ast::ddl::statistics::SetStatisticsValue;
use crate::ast::ddl::view::RenameColumnClause;
#[allow(unused_imports)]
use crate::ast::shared::expr::*;
#[allow(unused_imports)]
use crate::ast::shared::flags::*;
#[allow(unused_imports)]
use crate::ast::shared::names::*;
#[allow(unused_imports)]
use crate::ast::shared::numbers::*;
recursa::ast_node! {
    #[allow(unused_imports)]
    // ---------------------------------------------------------------------------
    /// `USING INDEX TABLESPACE name` — tablespace for the index backing a PRIMARY
    /// KEY or UNIQUE column constraint.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: USING INDEX TABLESPACE tablespace_name")]
    pub struct UsingIndexTablespace {
        #[prefix(USING INDEX TABLESPACE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// PRIMARY KEY column constraint — gram.y `ColConstraintElem: PRIMARY KEY
    /// opt_definition OptConsTableSpace`.
    #[derive(Debug)]
    #[prefix(PRIMARY KEY)]
    #[meta(docs = "sql-createtable: PRIMARY KEY")]
    pub struct PrimaryKeyConstraint {
        /// `WITH definition` — gram.y `opt_definition`: plain `ColLabel` names,
        /// so no `namespace.name` storage parameter (issue #50).
        pub with_storage: Option<crate::ast::ddl::publication::WithDefinition>,
        pub index_tablespace: Option<UsingIndexTablespace>,
    }
}

recursa::ast_node! {
    /// UNIQUE column constraint — gram.y `ColConstraintElem: UNIQUE
    /// opt_unique_null_treatment opt_definition OptConsTableSpace`.
    #[derive(Debug)]
    #[prefix(UNIQUE)]
    #[meta(docs = "sql-createtable: UNIQUE")]
    pub struct UniqueConstraint {
        /// Optional `NULLS [NOT] DISTINCT` qualifier. Added in 15: research, PostgreSQL 15, "Changes to existing statements"
        /// (REL_15_19 gram.y `opt_unique_null_treatment`).
        #[config(since = pg15)]
        pub nulls: Option<NullsDistinctQualifier>,
        /// `WITH definition` — gram.y `opt_definition`: plain `ColLabel` names,
        /// so no `namespace.name` storage parameter (issue #50).
        pub with_storage: Option<crate::ast::ddl::publication::WithDefinition>,
        pub index_tablespace: Option<UsingIndexTablespace>,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `opt_unique_null_treatment`).
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// `NULLS DISTINCT` or `NULLS NOT DISTINCT` for UNIQUE constraints.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: UNIQUE")]
    pub struct NullsDistinctQualifier {
        #[prefix(NULLS)]
        #[suffix(DISTINCT)]
        #[presence(NOT)]
        pub not: bool,
    }
}

recursa::ast_node! {
    /// Referential action for `ON DELETE` / `ON UPDATE`.
    ///
    /// Variant ordering: multi-word variants (`NO ACTION`, `SET NULL`, `SET DEFAULT`)
    /// come before single-word ones to satisfy longest-match.
    #[derive(Debug)]
    pub enum ReferentialAction {
        #[token(NO ACTION)]
        NoAction,
        SetNull(SetNullKw),
        SetDefault(SetDefaultKw),
        #[token(CASCADE)]
        Cascade,
        #[token(RESTRICT)]
        Restrict,
    }
}

// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
// (REL_15_19 gram.y `key_action`).
#[cfg(feature = "since-pg15")]
recursa::ast_node! {
    /// Parenthesized column list on `ON DELETE SET NULL` / `SET DEFAULT`.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct ReferentialActionColumnList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(crate::tokens::ColId),
    );
}

recursa::ast_node! {
    /// `SET NULL [(columns)]`. The column list is added in 15: research, PostgreSQL 15, "Changes to existing statements"
    /// (REL_15_19 gram.y `key_action: SET NULL_P opt_column_list`).
    #[derive(Debug)]
    #[config_attr(since = pg15, prefix(SET NULL))]
    #[config_attr(before = pg15, token(SET NULL))]
    #[meta(docs = "sql-createtable: SET NULL")]
    pub struct SetNullKw {
        #[config(since = pg15)]
        pub cols: Option<ReferentialActionColumnList>,
    }
}

recursa::ast_node! {
    /// `SET DEFAULT [(columns)]`. The column list is added in 15: research, PostgreSQL 15, "Changes to existing statements"
    /// (REL_15_19 gram.y `key_action: SET DEFAULT opt_column_list`).
    #[derive(Debug)]
    #[config_attr(since = pg15, prefix(SET DEFAULT))]
    #[config_attr(before = pg15, token(SET DEFAULT))]
    #[meta(docs = "sql-createtable: SET DEFAULT")]
    pub struct SetDefaultKw {
        #[config(since = pg15)]
        pub cols: Option<ReferentialActionColumnList>,
    }
}

recursa::ast_node! {
    /// `ON DELETE action`.
    #[derive(Debug)]
    pub struct OnDeleteAction {
        #[prefix(ON DELETE)]
        pub action: ReferentialAction,
    }
}

recursa::ast_node! {
    /// `ON UPDATE action`: gram.y `key_update`. Its action rejects a column
    /// list on `SET NULL` and `SET DEFAULT` (REL_17_11 gram.y 4432; REL_15_19
    /// gram.y 4264), so a column list is a refused variant. PostgreSQL 14 has
    /// no column list on any `key_action`.
    #[derive(Debug)]
    pub struct OnUpdateAction {
        #[prefix(ON UPDATE)]
        pub action: UpdateReferentialAction,
    }
}

recursa::ast_node! {
    /// gram.y `key_action` after `ON UPDATE`.
    #[derive(Debug)]
    #[config_attr(since = pg15, reject(
        variant(SetNullColumns),
        code = "0A000",
        message = "a column list with SET NULL is only supported for ON DELETE actions",
        cite = "REL_15_19 gram.y 4264; REL_17_11 gram.y 4429, key_update",
    ))]
    #[config_attr(since = pg15, reject(
        variant(SetDefaultColumns),
        code = "0A000",
        message = "a column list with SET DEFAULT is only supported for ON DELETE actions",
        cite = "REL_15_19 gram.y 4264; REL_17_11 gram.y 4429, key_update",
    ))]
    pub enum UpdateReferentialAction {
        #[token(NO ACTION)]
        NoAction,
        #[token(SET NULL)]
        SetNull,
        #[token(SET DEFAULT)]
        SetDefault,
        /// `SET NULL (columns)`, which the action of `key_update` refuses.
        #[cfg(feature = "since-pg15")]
        SetNullColumns(#[prefix(SET NULL)] ReferentialActionColumnList),
        /// `SET DEFAULT (columns)`, which the action of `key_update` refuses.
        #[cfg(feature = "since-pg15")]
        SetDefaultColumns(#[prefix(SET DEFAULT)] ReferentialActionColumnList),
        #[token(CASCADE)]
        Cascade,
        #[token(RESTRICT)]
        Restrict,
    }
}

recursa::ast_node! {
    /// Match type for a foreign key: `MATCH FULL | SIMPLE`. The action of
    /// gram.y `key_match: MATCH PARTIAL` always raises an error (REL_17_11
    /// gram.y 4340; REL_14_24 gram.y 3934), so `PARTIAL` has no variant.
    #[derive(Debug)]
    pub enum MatchKind {
        #[token(FULL)]
        Full,
        #[token(SIMPLE)]
        Simple,
    }
}

recursa::ast_node! {
    /// `MATCH FULL | MATCH SIMPLE`.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: REFERENCES reftable")]
    pub struct MatchClause {
        #[prefix(MATCH)]
        pub kind: MatchKind,
    }
}

recursa::ast_node! {
    /// gram.y `ConstraintAttr`: the deferrability entries of a column's
    /// constraint list (`ColConstraint: ConstraintAttr`).
    #[derive(Debug)]
    pub enum ColumnConstraintAttr {
        #[token(NOT DEFERRABLE)]
        NotDeferrable,
        #[token(DEFERRABLE)]
        Deferrable,
        #[token(INITIALLY DEFERRED)]
        InitiallyDeferred,
        #[token(INITIALLY IMMEDIATE)]
        InitiallyImmediate,
        /// Added in 18: gram.y `ConstraintAttr: ENFORCED | NOT ENFORCED`
        /// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18,
        /// item 4; REL_18_6 gram.y `ConstraintAttr`).
        #[config(since = pg18)]
        #[token(ENFORCED)]
        Enforced,
        /// Added in 18: see [`Self::Enforced`].
        #[config(since = pg18)]
        #[token(NOT ENFORCED)]
        NotEnforced,
    }
}

recursa::ast_node! {
    /// The `ConstraintAttributeSpec` entries that gram.y accepts on a
    /// `UNIQUE`, `PRIMARY KEY` or `EXCLUDE` table constraint. `processCASbits`
    /// gets `deferrable` and `initdeferred` pointers and nothing else, so
    /// `NOT VALID`, `NO INHERIT` and (from 18) `[NOT] ENFORCED` are
    /// raw-parser errors (REL_17_11 gram.y 4157, 4173, 4190, 4206, 4226;
    /// REL_18_6 gram.y 4244, 4260, 4278, 4294, 4314).
    ///
    /// `ConstraintAttributeSpec`'s action also rejects two conflicts among the
    /// deferrability entries themselves: `NOT DEFERRABLE` beside `INITIALLY
    /// DEFERRED`, and (the generic conflict) `NOT DEFERRABLE` beside
    /// `DEFERRABLE` or `INITIALLY IMMEDIATE` beside `INITIALLY DEFERRED`
    /// (REL_14_24 gram.y 5559/5566; REL_17_11 gram.y 6114/6121; REL_18_6
    /// gram.y 6229/6237).
    ///
    /// Variant ordering: multi-keyword forms first.
    #[derive(Debug)]
    #[reject(
        pair(NotDeferrable, InitiallyDeferred),
        code = "42601",
        message = "constraint declared INITIALLY DEFERRED must be DEFERRABLE",
        cite = "REL_14_24 gram.y 5559; REL_17_11 gram.y 6114; REL_18_6 gram.y 6229, ConstraintAttributeSpec",
    )]
    #[reject(
        pair(NotDeferrable, Deferrable),
        pair(InitiallyImmediate, InitiallyDeferred),
        code = "42601",
        message = "conflicting constraint properties",
        cite = "REL_14_24 gram.y 5566; REL_17_11 gram.y 6121; REL_18_6 gram.y 6237, ConstraintAttributeSpec",
    )]
    pub enum IndexConstraintAttr {
        #[token(NOT DEFERRABLE)]
        NotDeferrable,
        #[token(INITIALLY IMMEDIATE)]
        InitiallyImmediate,
        #[token(INITIALLY DEFERRED)]
        InitiallyDeferred,
        #[token(DEFERRABLE)]
        Deferrable,
    }
}

recursa::ast_node! {
    /// The `ConstraintAttributeSpec` entries that gram.y accepts on a
    /// table-level `CHECK`. `processCASbits` gets no `deferrable` and no
    /// `initdeferred` pointer, so `DEFERRABLE` and `INITIALLY DEFERRED` are
    /// raw-parser errors; `NOT VALID` and `NO INHERIT` are passed, and from 18
    /// `is_enforced` as well (REL_17_11 gram.y 4138-4140; REL_18_6 gram.y
    /// 4211-4213).
    ///
    /// No deferrability pair is possible without `Deferrable` or
    /// `InitiallyDeferred` variants, so from 18 the only conflict
    /// `ConstraintAttributeSpec`'s action can still find here is `ENFORCED`
    /// beside `NOT ENFORCED` (REL_18_6 gram.y 6237, ConstraintAttributeSpec).
    ///
    /// Variant ordering: multi-keyword forms first.
    #[derive(Debug)]
    #[config_attr(since = pg18, reject(
        pair(NotEnforced, Enforced),
        code = "42601",
        message = "conflicting constraint properties",
        cite = "REL_18_6 gram.y 6237, ConstraintAttributeSpec",
    ))]
    #[reject(
        variant(Deferrable),
        code = "0A000",
        message = "CHECK constraints cannot be marked DEFERRABLE",
        cite = "REL_14_24 gram.y 3794 and 17132; REL_17_11 gram.y 4138 and 19280, processCASbits",
    )]
    #[reject(
        variant(InitiallyDeferred),
        code = "0A000",
        message = "CHECK constraints cannot be marked DEFERRABLE",
        cite = "REL_14_24 gram.y 3794 and 17132; REL_17_11 gram.y 4138 and 19280, processCASbits",
    )]
    pub enum TableCheckAttr {
        /// Refused: see the declared rejections of this enum.
        #[token(DEFERRABLE)]
        Deferrable,
        /// Refused, as `DEFERRABLE`.
        #[token(INITIALLY DEFERRED)]
        InitiallyDeferred,
        #[token(NOT DEFERRABLE)]
        NotDeferrable,
        #[token(NOT VALID)]
        NotValid,
        #[token(NO INHERIT)]
        NoInherit,
        #[token(INITIALLY IMMEDIATE)]
        InitiallyImmediate,
        /// Added in 18: gram.y `ConstraintAttributeElem: NOT ENFORCED |
        /// ENFORCED`, which `ConstraintElem`'s CHECK arm passes an
        /// `is_enforced` pointer for (docs/research/postgres-14-19-sql-syntax-changes.md,
        /// PostgreSQL 18, item 4; REL_18_6 gram.y 4211-4213).
        #[config(since = pg18)]
        #[token(NOT ENFORCED)]
        NotEnforced,
        /// Added in 18: see [`Self::NotEnforced`].
        #[config(since = pg18)]
        #[token(ENFORCED)]
        Enforced,
    }
}

recursa::ast_node! {
    /// The `ConstraintAttributeSpec` entries that gram.y accepts on a
    /// `FOREIGN KEY` table constraint: the deferrability entries, `NOT VALID`,
    /// and from 18 `[NOT] ENFORCED`. `no_inherit` is the one pointer that
    /// `processCASbits` does not get (REL_17_11 gram.y 4245-4248; REL_18_6
    /// gram.y 4343-4346).
    ///
    /// `ConstraintAttributeSpec`'s action also rejects conflicts among the
    /// deferrability entries: `NOT DEFERRABLE` beside `INITIALLY DEFERRED`,
    /// and (the generic conflict) `NOT DEFERRABLE` beside `DEFERRABLE` or
    /// `INITIALLY IMMEDIATE` beside `INITIALLY DEFERRED` (REL_14_24 gram.y
    /// 5559/5566; REL_17_11 gram.y 6114/6121; REL_18_6 gram.y 6229/6237), and
    /// from 18 also `ENFORCED` beside `NOT ENFORCED` (REL_18_6 gram.y 6237,
    /// ConstraintAttributeSpec).
    ///
    /// Variant ordering: multi-keyword forms first.
    #[derive(Debug)]
    #[reject(
        pair(NotDeferrable, InitiallyDeferred),
        code = "42601",
        message = "constraint declared INITIALLY DEFERRED must be DEFERRABLE",
        cite = "REL_14_24 gram.y 5559; REL_17_11 gram.y 6114; REL_18_6 gram.y 6229, ConstraintAttributeSpec",
    )]
    #[reject(
        pair(NotDeferrable, Deferrable),
        pair(InitiallyImmediate, InitiallyDeferred),
        code = "42601",
        message = "conflicting constraint properties",
        cite = "REL_14_24 gram.y 5566; REL_17_11 gram.y 6121; REL_18_6 gram.y 6237, ConstraintAttributeSpec",
    )]
    #[config_attr(since = pg18, reject(
        pair(NotEnforced, Enforced),
        code = "42601",
        message = "conflicting constraint properties",
        cite = "REL_18_6 gram.y 6237, ConstraintAttributeSpec",
    ))]
    #[reject(
        variant(NoInherit),
        code = "0A000",
        message = "FOREIGN KEY constraints cannot be marked NO INHERIT",
        cite = "REL_14_24 gram.y 3893 and 17132; REL_17_11 gram.y 4245 and 19280, processCASbits",
    )]
    pub enum ForeignKeyConstraintAttr {
        /// Refused: see the declared rejections of this enum.
        #[token(NO INHERIT)]
        NoInherit,
        #[token(NOT DEFERRABLE)]
        NotDeferrable,
        #[token(NOT VALID)]
        NotValid,
        #[token(INITIALLY IMMEDIATE)]
        InitiallyImmediate,
        #[token(INITIALLY DEFERRED)]
        InitiallyDeferred,
        #[token(DEFERRABLE)]
        Deferrable,
        /// Added in 18: see [`TableCheckAttr::NotEnforced`].
        #[config(since = pg18)]
        #[token(NOT ENFORCED)]
        NotEnforced,
        /// Added in 18: see [`TableCheckAttr::NotEnforced`].
        #[config(since = pg18)]
        #[token(ENFORCED)]
        Enforced,
    }
}

recursa::ast_node! {
    /// The `ConstraintAttributeSpec` entries that gram.y accepts on
    /// `ALTER TABLE ... ALTER CONSTRAINT name`: the deferrability entries in
    /// every version, and from 18 also `NO INHERIT` and `[NOT] ENFORCED`. The
    /// 18 action rejects `NOT VALID` itself, before `processCASbits`
    /// (REL_17_11 gram.y 2652-2654; REL_18_6 gram.y 2671-2685).
    ///
    /// `ConstraintAttributeSpec`'s action also rejects conflicts among the
    /// deferrability entries: `NOT DEFERRABLE` beside `INITIALLY DEFERRED`,
    /// and (the generic conflict) `NOT DEFERRABLE` beside `DEFERRABLE` or
    /// `INITIALLY IMMEDIATE` beside `INITIALLY DEFERRED` (REL_14_24 gram.y
    /// 5559/5566; REL_17_11 gram.y 6114/6121; REL_18_6 gram.y 6229/6237), and
    /// from 18 also `ENFORCED` beside `NOT ENFORCED` (REL_18_6 gram.y 6237,
    /// ConstraintAttributeSpec).
    ///
    /// Variant ordering: multi-keyword forms first.
    #[derive(Debug)]
    #[reject(
        pair(NotDeferrable, InitiallyDeferred),
        code = "42601",
        message = "constraint declared INITIALLY DEFERRED must be DEFERRABLE",
        cite = "REL_14_24 gram.y 5559; REL_17_11 gram.y 6114; REL_18_6 gram.y 6229, ConstraintAttributeSpec",
    )]
    #[reject(
        pair(NotDeferrable, Deferrable),
        pair(InitiallyImmediate, InitiallyDeferred),
        code = "42601",
        message = "conflicting constraint properties",
        cite = "REL_14_24 gram.y 5566; REL_17_11 gram.y 6121; REL_18_6 gram.y 6237, ConstraintAttributeSpec",
    )]
    #[config_attr(since = pg18, reject(
        pair(NotEnforced, Enforced),
        code = "42601",
        message = "conflicting constraint properties",
        cite = "REL_18_6 gram.y 6237, ConstraintAttributeSpec",
    ))]
    #[config_attr(before = pg18, reject(
        variant(NotValid),
        code = "0A000",
        message = "FOREIGN KEY constraints cannot be marked NOT VALID",
        cite = "REL_14_24 gram.y 17178; REL_17_11 gram.y 19326, processCASbits",
    ))]
    #[config_attr(before = pg18, reject(
        variant(RefusedNoInherit),
        code = "0A000",
        message = "FOREIGN KEY constraints cannot be marked NO INHERIT",
        cite = "REL_14_24 gram.y 17191; REL_17_11 gram.y 19339, processCASbits",
    ))]
    #[config_attr(since = pg18, reject(
        variant(NotValid),
        code = "0A000",
        message = "constraints cannot be altered to be NOT VALID",
        cite = "REL_18_6 gram.y 2675, alter_table_cmd",
    ))]
    pub enum AlterConstraintAttr {
        /// `NOT VALID`, which the action of `alter_table_cmd` refuses.
        #[token(NOT VALID)]
        NotValid,
        /// `NO INHERIT` before 18, which `processCASbits` refuses.
        #[config(before = pg18)]
        #[token(NO INHERIT)]
        RefusedNoInherit,
        #[token(NOT DEFERRABLE)]
        NotDeferrable,
        #[token(INITIALLY IMMEDIATE)]
        InitiallyImmediate,
        #[token(INITIALLY DEFERRED)]
        InitiallyDeferred,
        #[token(DEFERRABLE)]
        Deferrable,
        /// Added in 18: `ALTER CONSTRAINT name NO INHERIT`
        /// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18,
        /// item 5; REL_18_6 gram.y `alter_table_cmd` 2682-2683).
        #[config(
            since = pg18,
            code = "0A000",
            message = "FOREIGN KEY constraints cannot be marked NO INHERIT",
            cite = "REL_14_24 gram.y 17191; REL_17_11 gram.y 19339, processCASbits"
        )]
        #[token(NO INHERIT)]
        NoInherit,
        /// Added in 18: see [`TableCheckAttr::NotEnforced`] and research item 5.
        #[config(since = pg18)]
        #[token(NOT ENFORCED)]
        NotEnforced,
        /// Added in 18: see [`Self::NotEnforced`].
        #[config(since = pg18)]
        #[token(ENFORCED)]
        Enforced,
    }
}

// Added in 18: a table-level `NOT NULL` constraint
// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18, item 6).
#[cfg(feature = "since-pg18")]
recursa::ast_node! {
    /// The `ConstraintAttributeSpec` entries that gram.y accepts on a
    /// table-level `NOT NULL`. `processCASbits` gets `not_valid` and
    /// `no_inherit` only, so the deferrable entries other than `NOT
    /// DEFERRABLE` and `INITIALLY IMMEDIATE`, and `[NOT] ENFORCED`, are
    /// raw-parser errors (REL_18_6 gram.y 4224-4226).
    ///
    /// Variant ordering: multi-keyword forms first.
    #[derive(Debug)]
    #[reject(
        variant(Deferrable),
        code = "0A000",
        message = "NOT NULL constraints cannot be marked DEFERRABLE",
        cite = "REL_18_6 gram.y 4224 and 19447, processCASbits",
    )]
    #[reject(
        variant(InitiallyDeferred),
        code = "0A000",
        message = "NOT NULL constraints cannot be marked DEFERRABLE",
        cite = "REL_18_6 gram.y 4224 and 19447, processCASbits",
    )]
    #[reject(
        variant(NotEnforced),
        code = "0A000",
        message = "NOT NULL constraints cannot be marked NOT ENFORCED",
        cite = "REL_18_6 gram.y 4224 and 19447, processCASbits",
    )]
    #[reject(
        variant(Enforced),
        code = "0A000",
        message = "NOT NULL constraints cannot be marked ENFORCED",
        cite = "REL_18_6 gram.y 4224 and 19447, processCASbits",
    )]
    pub enum TableNotNullAttr {
        /// Refused: see the declared rejections of this enum.
        #[token(DEFERRABLE)]
        Deferrable,
        /// Refused, as `DEFERRABLE`.
        #[token(INITIALLY DEFERRED)]
        InitiallyDeferred,
        /// Refused.
        #[token(NOT ENFORCED)]
        NotEnforced,
        /// Refused.
        #[token(ENFORCED)]
        Enforced,
        #[token(NOT DEFERRABLE)]
        NotDeferrable,
        #[token(NOT VALID)]
        NotValid,
        #[token(NO INHERIT)]
        NoInherit,
        #[token(INITIALLY IMMEDIATE)]
        InitiallyImmediate,
    }
}

recursa::ast_node! {
    /// gram.y `key_actions`: one `ON UPDATE` and one `ON DELETE` clause at
    /// most, in either order (REL_17_11 gram.y 4376-4425).
    ///
    /// Variant ordering: the two-clause forms first; each one starts with
    /// the one-clause form of the same first clause.
    #[derive(Debug)]
    pub enum KeyActions {
        UpdateDelete(KeyUpdateDelete),
        DeleteUpdate(KeyDeleteUpdate),
        Update(OnUpdateAction),
        Delete(OnDeleteAction),
    }
}

recursa::ast_node! {
    /// `key_update key_delete`.
    #[derive(Debug)]
    pub struct KeyUpdateDelete {
        pub update: OnUpdateAction,
        pub delete: OnDeleteAction,
    }
}

recursa::ast_node! {
    /// `key_delete key_update`.
    #[derive(Debug)]
    pub struct KeyDeleteUpdate {
        pub delete: OnDeleteAction,
        pub update: OnUpdateAction,
    }
}

recursa::ast_node! {
    /// Parenthesized referenced-column list on a `REFERENCES` clause.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct ReferencedColumnList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(crate::tokens::ColId),
    );
}

recursa::ast_node! {
    /// REFERENCES constraint:
    /// `REFERENCES table [(col, ...)] [MATCH ...] [ON DELETE|UPDATE ...]* [DEFERRABLE | NOT DEFERRABLE] [INITIALLY ...]`
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: REFERENCES reftable")]
    pub struct ReferencesConstraint {
        #[prefix(REFERENCES)]
        pub table: crate::ast::shared::names::QualifiedName,
        pub columns: Option<ReferencedColumnList>,
        pub match_clause: Option<MatchClause>,
        pub actions: Option<KeyActions>,
    }
}

recursa::ast_node! {
    /// `CHECK (expr) [NO INHERIT] [NOT VALID]`
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: CHECK")]
    pub struct CheckConstraint {
        #[prefix(CHECK LPAREN)]
        #[suffix(RPAREN)]
        pub expr: crate::ast::shared::expr::Expr,
        #[presence(NO INHERIT)]
        pub no_inherit: bool,
    }
}

recursa::ast_node! {
    /// Table-level `CHECK (expr)` — gram.y `ConstraintElem: CHECK '(' a_expr ')'
    /// ConstraintAttributeSpec`, where the spec also carries `NO INHERIT` and
    /// `NOT VALID`.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: CHECK")]
    pub struct TableCheck {
        #[prefix(CHECK LPAREN)]
        #[suffix(RPAREN)]
        pub expr: crate::ast::shared::expr::Expr,
        pub attrs: zero_or_many!(TableCheckAttr),
    }
}

recursa::ast_node! {
    /// `GENERATED {ALWAYS | BY DEFAULT} AS IDENTITY` modifier.
    ///
    /// Variant ordering: both start with a distinct keyword after `GENERATED`
    /// (`ALWAYS` vs `BY`), so order is cosmetic.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: GENERATED { ALWAYS | BY DEFAULT } AS IDENTITY")]
    pub enum GeneratedIdentityMode {
        #[token(ALWAYS)]
        Always,
        #[token(BY DEFAULT)]
        ByDefault,
    }
}

recursa::ast_node! {
    /// GENERATED {ALWAYS | BY DEFAULT} AS IDENTITY column constraint, with
    /// optional `(sequence_option ...)` parenthesized list (e.g. `START WITH 44`).
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: GENERATED { ALWAYS | BY DEFAULT } AS IDENTITY")]
    pub struct GeneratedIdentityConstraint {
        #[prefix(GENERATED)]
        pub mode: GeneratedIdentityMode,
        pub identity: AsIdentity,
        pub seq_options: Option<IdentitySeqOptionList>,
    }
}

recursa::ast_node! {
    /// Parenthesized sequence-option list on `GENERATED ... AS IDENTITY (...)`
    /// — PostgreSQL's `OptParenthesizedSeqOptList` (REL_17_11 gram.y 4883),
    /// which takes every `SeqOptElem`.
    ///
    /// `SeqOptList` is space-separated, so the parentheses have to surround the
    /// whole list; a field-level attachment would demand a fresh pair per option
    /// (`(START WITH 44) (INCREMENT BY 2)`).
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct IdentitySeqOptionList(
        #[deref] pub one_or_many!(crate::ast::ddl::sequence::SeqOption),
    );
}

recursa::ast_node! {
    /// Required `AS IDENTITY` marker after the generation mode.
    #[derive(Debug)]
    pub enum AsIdentity {
        #[token(AS IDENTITY)]
        Value,
    }
}

recursa::ast_node! {
    /// The option of `alter_identity_column_option: SET SeqOptElem`.
    ///
    /// gram.y takes every `SeqOptElem` there, but its action stops with
    /// "sequence option \"%s\" not supported here" (REL_17_11 gram.y 3083)
    /// for `AS`, `RESTART` and `OWNED BY`. That action is part of the raw
    /// parser, so this is `SeqOptElem` without those three. A bare
    /// `RESTART` is its own `alter_identity_column_option`.
    ///
    /// Variant ordering: longer multi-word forms first so longest-match-wins
    /// picks them.
    #[derive(Debug)]
    pub enum IdentitySeqOption {
        StartWith(SeqOptStartWith),
        IncrementBy(SeqOptIncrementBy),
        MinValue(SeqOptMinValue),
        #[token(NO MINVALUE)]
        NoMinValue,
        MaxValue(SeqOptMaxValue),
        #[token(NO MAXVALUE)]
        NoMaxValue,
        Cache(SeqOptCache),
        #[token(CYCLE)]
        Cycle,
        #[token(NO CYCLE)]
        NoCycle,
        SequenceName(crate::ast::ddl::sequence::SeqSequenceNameOption),
        /// Added in 15: REL_15_19 gram.y `SeqOptElem: ... | LOGGED` (4741).
        /// The research lists it under PostgreSQL 17, "Changes to existing
        /// statements" (commit f7567f9e53d, back-patched to 15 and 16).
        /// REL_14_24 gram.y `SeqOptElem` has no `LOGGED` or `UNLOGGED`.
        #[config(since = pg15)]
        #[token(LOGGED)]
        Logged,
        /// Added in 15: REL_15_19 gram.y `SeqOptElem: ... | UNLOGGED` (4781).
        /// Same commit and research entry as [`IdentitySeqOption::Logged`].
        /// `SET UNLOGGED` on a column is `SET SeqOptElem`, which is separate
        /// from the table-level `alter_table_cmd: SET UNLOGGED`.
        #[config(since = pg15)]
        #[token(UNLOGGED)]
        Unlogged,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: start")]
    pub struct SeqOptStartWith {
        #[prefix(START optional(WITH))]
        pub value: crate::ast::shared::numbers::NumericOnly,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: increment")]
    pub struct SeqOptIncrementBy {
        #[prefix(INCREMENT optional(BY))]
        pub value: crate::ast::shared::numbers::NumericOnly,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: minvalue")]
    pub struct SeqOptMinValue {
        #[prefix(MINVALUE)]
        pub value: crate::ast::shared::numbers::NumericOnly,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: maxvalue")]
    pub struct SeqOptMaxValue {
        #[prefix(MAXVALUE)]
        pub value: crate::ast::shared::numbers::NumericOnly,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: cache")]
    pub struct SeqOptCache {
        #[prefix(CACHE)]
        pub value: crate::ast::shared::numbers::NumericOnly,
    }
}

recursa::ast_node! {
    /// `GENERATED {ALWAYS | BY DEFAULT} AS IDENTITY [(seq options)]` or
    /// `GENERATED ALWAYS AS (expr) [STORED | VIRTUAL]` — gram.y
    /// `ColConstraintElem`'s two `GENERATED generated_when AS` forms.
    ///
    /// The expression form takes `ALWAYS` only: its action stops on any other
    /// `generated_when` ("for a generated column, GENERATED ALWAYS must be
    /// specified"), so `GENERATED BY DEFAULT AS (1) STORED` is a raw-parser
    /// error in every target version (REL_14_24 gram.y `ColConstraintElem`;
    /// b73d13c gram.y `ColConstraintElem`). `ALWAYS` is therefore a token of
    /// the rule, not a reduced `generated_when`: the parser shifts `GENERATED
    /// ALWAYS AS` and parts at `IDENTITY` or `(`.
    ///
    /// Variant ordering: `BY` and `ALWAYS` part the two after `GENERATED`.
    // A large variant: boxing it would change the AST of a published crate.
    #[allow(clippy::large_enum_variant)]
    #[derive(Debug)]
    #[reject(
        variant(ByDefaultExpr),
        code = "42601",
        message = "for a generated column, GENERATED ALWAYS must be specified",
        cite = "REL_14_24 gram.y 3680; REL_17_11 gram.y 3992, ColConstraintElem",
    )]
    pub enum GeneratedConstraint {
        Always(GeneratedAlwaysConstraint),
        ByDefault(GeneratedByDefaultConstraint),
        /// `GENERATED BY DEFAULT AS (expr) ...`, which the action refuses.
        ByDefaultExpr(GeneratedByDefaultExprConstraint),
    }
}

recursa::ast_node! {
    /// `GENERATED BY DEFAULT AS (expr) [STORED | VIRTUAL]`. PostgreSQL refuses
    /// it, so no parsed statement has it.
    #[derive(Debug)]
    #[prefix(GENERATED BY DEFAULT AS)]
    pub struct GeneratedByDefaultExprConstraint {
        pub body: GeneratedExprBody,
    }
}

recursa::ast_node! {
    /// The expression forms of [`GeneratedBody`].
    #[derive(Debug)]
    pub enum GeneratedExprBody {
        Stored(GeneratedStoredTail),
        /// Added in 18: see [`GeneratedBody`].
        #[config(since = pg18)]
        Virtual(GeneratedVirtualTail),
    }
}

recursa::ast_node! {
    /// `GENERATED ALWAYS AS {IDENTITY [(seq options)] | (expr) [STORED |
    /// VIRTUAL]}`.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: GENERATED ALWAYS AS")]
    pub struct GeneratedAlwaysConstraint {
        #[prefix(GENERATED ALWAYS AS)]
        pub body: GeneratedBody,
    }
}

recursa::ast_node! {
    /// `GENERATED BY DEFAULT AS IDENTITY [(seq options)]`. gram.y takes the
    /// expression form only with `ALWAYS`.
    #[derive(Debug)]
    #[prefix(GENERATED BY DEFAULT AS)]
    #[meta(docs = "sql-createtable: GENERATED { ALWAYS | BY DEFAULT } AS IDENTITY")]
    pub struct GeneratedByDefaultConstraint {
        pub identity: GeneratedIdentityTail,
    }
}

recursa::ast_node! {
    /// What follows `GENERATED ALWAYS AS`.
    ///
    /// Variant ordering: `IDENTITY` or `(` decides; `Stored` (which ends in
    /// `STORED`) before `Virtual`, whose keyword is optional.
    #[derive(Debug)]
    #[allow(
        clippy::large_enum_variant,
        reason = "keep the public parser AST variants inline and source-compatible"
    )]
    pub enum GeneratedBody {
        Identity(GeneratedIdentityTail),
        Stored(GeneratedStoredTail),
        /// Added in 18: `(expr) [VIRTUAL]`, gram.y `opt_virtual_or_stored`
        /// with `VIRTUAL` or empty (docs/research/postgres-14-19-sql-syntax-changes.md,
        /// PostgreSQL 18, item 1; REL_18_6 gram.y `ColConstraintElem`).
        #[config(since = pg18)]
        Virtual(GeneratedVirtualTail),
    }
}

// Added in 18: see `GeneratedBody::Virtual`.
#[cfg(feature = "since-pg18")]
recursa::ast_node! {
    /// `(expr) [VIRTUAL]` — a virtual generated column. From 18 a
    /// generated column without `STORED` is virtual, so the keyword is
    /// optional.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: GENERATED ALWAYS AS")]
    pub struct GeneratedVirtualTail {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub expr: crate::ast::shared::expr::Expr,
        /// Whether the source spells `VIRTUAL`.
        #[presence(VIRTUAL)]
        pub virtual_keyword: bool,
    }
}

recursa::ast_node! {
    /// `IDENTITY [(seq options)]`.
    #[derive(Debug)]
    #[prefix(IDENTITY)]
    #[meta(docs = "sql-createtable: GENERATED { ALWAYS | BY DEFAULT } AS IDENTITY")]
    pub struct GeneratedIdentityTail {
        pub seq_options: Option<IdentitySeqOptionList>,
    }
}

recursa::ast_node! {
    /// `(expr) STORED`.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: GENERATED ALWAYS AS")]
    pub struct GeneratedStoredTail {
        #[prefix(LPAREN)]
        #[suffix(RPAREN STORED)]
        pub expr: crate::ast::shared::expr::Expr,
    }
}

recursa::ast_node! {
    /// gram.y `column_compression: COMPRESSION ColId | COMPRESSION DEFAULT`,
    /// the `COMPRESSION` slot of `columnDef`. The grammar takes any `ColId`,
    /// and parse analysis rejects an unknown method (principle 9).
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: COMPRESSION compression_method")]
    pub struct CompressionConstraint {
        #[prefix(COMPRESSION)]
        pub method: ColumnCompressionTarget,
    }
}

recursa::ast_node! {
    /// DEFAULT expr column constraint.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: DEFAULT default_expr")]
    pub struct DefaultConstraint {
        /// gram.y `ColConstraintElem: DEFAULT b_expr`: the restricted
        /// expression, which has no `AND`, `OR`, `LIKE`, `BETWEEN`, `IN` or
        /// `IS NULL` extender, so `DEFAULT 1 NOT NULL` ends the default at
        /// `NOT`.
        #[prefix(DEFAULT)]
        pub expr: crate::ast::shared::expr::BExpr,
    }
}

recursa::ast_node! {
    /// gram.y `ColConstraintElem`: a column constraint that a
    /// `CONSTRAINT name` can name.
    ///
    /// Variant ordering for longest-match-wins:
    /// - Generated (`GENERATED`) first (unique keyword)
    /// - PrimaryKey (`PRIMARY KEY`) before others (unique keyword)
    /// - NotNullNoInherit (4 tokens) before NotNull
    /// - References, Unique, Default, Check all start with distinct keywords
    #[derive(Debug)]
    pub enum ColConstraintElem {
        Generated(GeneratedConstraint),
        PrimaryKey(PrimaryKeyConstraint),
        /// Added in 18: gram.y `ColConstraintElem: NOT NULL_P opt_no_inherit`
        /// with `NO INHERIT` (docs/research/postgres-14-19-sql-syntax-changes.md,
        /// PostgreSQL 18, item 7; REL_18_6 gram.y `ColConstraintElem`).
        #[config(since = pg18)]
        #[token(NOT NULL NO INHERIT)]
        NotNullNoInherit,
        #[token(NOT NULL)]
        NotNull,
        #[token(NULL)]
        /// Bare `NULL` — redundant (columns are nullable by default) but
        /// syntactically accepted.
        Null,
        Unique(UniqueConstraint),
        References(ReferencesConstraint),
        Default(DefaultConstraint),
        Check(CheckConstraint),
    }
}

// Added in 16: research, PostgreSQL 16, "Changes to existing statements"
// (REL_16_15 gram.y `column_storage`: `STORAGE ColId | STORAGE DEFAULT`). In
// 15, only `ALTER ... SET STORAGE ColId` takes a storage mode.
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// Column STORAGE mode — gram.y `column_storage: STORAGE ColId | STORAGE
    /// DEFAULT`. The grammar takes any `ColId`, and only `ALTER TABLE`'s parse
    /// analysis (`tablecmds.c`) rejects a word other than `plain`, `external`,
    /// `extended` or `main`, so the admission set is `ColId`, not that word
    /// list (principle 9).
    ///
    /// Variant ordering: `Default` first, although `DEFAULT` is a reserved
    /// keyword that `ColId` never admits.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: STORAGE")]
    pub enum ColumnStorageMode {
        /// Added in 16: the shape that the widening of `ALTER TABLE ... SET
        /// STORAGE` adds. Before 16 the argument is a `ColId`, which never
        /// admits the reserved word `DEFAULT` (REL_15_19 gram.y
        /// `alter_table_cmd: ... SET STORAGE ColId`; REL_16_15 2472,
        /// commit b9424d014).
        #[config(since = pg16)]
        #[token(DEFAULT)]
        Default,
        Name(crate::tokens::ColId),
    }
}

// Added in 16: research, PostgreSQL 16, "Changes to existing statements"
// (REL_16_15 gram.y `columnDef ... opt_column_storage`, commit 784cedda0).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// gram.y `column_storage`: the `STORAGE mode` slot of `columnDef`.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: STORAGE")]
    pub struct StorageConstraint {
        #[prefix(STORAGE)]
        pub mode: ColumnStorageMode,
    }
}

recursa::ast_node! {
    /// Optional `CONSTRAINT name` prefix of a table-level constraint.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: CONSTRAINT constraint_name")]
    pub struct ConstraintNamePrefix {
        #[prefix(CONSTRAINT)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// gram.y `ColConstraint: CONSTRAINT name ColConstraintElem`. A name goes
    /// only before a `ColConstraintElem`: `CONSTRAINT c DEFERRABLE` and
    /// `CONSTRAINT c COLLATE "C"` are syntax errors (REL_17_11 gram.y 3859).
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: CONSTRAINT constraint_name")]
    pub struct NamedColConstraint {
        #[prefix(CONSTRAINT)]
        pub name: crate::tokens::ColId,
        pub elem: ColConstraintElem,
    }
}

recursa::ast_node! {
    /// gram.y `ColConstraint` other than its `COLLATE any_name` arm, which
    /// [`ColQualList`] holds in a slot of its own.
    ///
    /// `ConstraintAttr` (`[NOT] DEFERRABLE`, `INITIALLY …`, and from 18
    /// `[NOT] ENFORCED`) is an entry of its own, not a tail of the constraint
    /// before it, so `UNIQUE NOT DEFERRABLE NOT NULL` needs no two-token
    /// decision after `UNIQUE`.
    ///
    /// Variant ordering: `Elem` and `Attr` share the `NOT` keyword and part
    /// at the token after it (`NULL` against `DEFERRABLE` or `ENFORCED`).
    #[derive(Debug)]
    #[allow(clippy::large_enum_variant)]
    pub enum ColConstraint {
        Named(NamedColConstraint),
        Elem(ColConstraintElem),
        Attr(ColumnConstraintAttr),
    }
}

impl<'input> ColConstraint<'input> {
    /// The `ColConstraintElem` of this entry, named or not.
    pub fn elem(&self) -> Option<&ColConstraintElem<'input>> {
        match self {
            ColConstraint::Named(named) => Some(&named.elem),
            ColConstraint::Elem(elem) => Some(elem),
            ColConstraint::Attr(_) => None,
        }
    }
}

recursa::ast_node! {
    /// The `COLLATE any_name` entry of a [`ColQualList`] and the entries
    /// after it.
    #[derive(Debug)]
    pub struct ColQualCollate {
        pub collate: CollateClause,
        pub after: zero_or_many!(ColConstraint),
    }
}

recursa::ast_node! {
    /// gram.y `ColQualList: ColQualList ColConstraint | /*EMPTY*/` (REL_17_11
    /// gram.y 3854-3884), the qualifiers of a column or a domain. `COLLATE
    /// any_name` is an entry of the list and can come anywhere in it, but
    /// `SplitColQualList`, which every action that takes the list calls,
    /// rejects a second one: `42601` "multiple COLLATE clauses not allowed"
    /// (REL_14_24 gram.y 17114; REL_17_11 gram.y 19262; REL_18_6 gram.y 19429,
    /// `SplitColQualList`). So the list is the entries before the one
    /// `COLLATE`, then the `COLLATE` and the entries after it.
    #[derive(Debug)]
    pub struct ColQualList {
        pub before: zero_or_many!(ColConstraint),
        pub collate: Option<ColQualCollate>,
    }
}

impl<'input> ColQualList<'input> {
    /// Every `ColConstraint` entry in source order, without the `COLLATE`.
    pub fn constraints(&self) -> impl Iterator<Item = &ColConstraint<'input>> {
        self.before
            .iter()
            .chain(self.collate.iter().flat_map(|collate| collate.after.iter()))
    }
}

recursa::ast_node! {
    /// `COLLATE any_name`: gram.y `opt_collate_clause`, and the
    /// `ColConstraint: COLLATE any_name` entry of a column's qualifier list.
    #[derive(Debug)]
    #[meta(docs = "sql-syntax-collate-exprs")]
    pub struct CollateClause {
        /// gram.y `opt_collate_clause: COLLATE any_name`.
        #[prefix(COLLATE)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// One entry in a column-level `OPTIONS (name 'value', ...)` clause —
    /// Postgres' `generic_option_elem` (`generic_option_name generic_option_arg`).
    ///
    /// The name is a `ColLabel` (any identifier-or-keyword), and the argument is
    /// a single-quoted string constant (`Sconst`).
    #[derive(Debug)]
    pub struct GenericOption {
        pub name: literal::AliasName,
        pub value: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// Postgres' `create_generic_options`: `OPTIONS (generic_option_list)`.
    /// Used by CREATE FOREIGN DATA WRAPPER, CREATE SERVER, CREATE FOREIGN TABLE,
    /// CREATE USER MAPPING, IMPORT FOREIGN SCHEMA, and column-level options on
    /// foreign-table columns.
    #[derive(Debug)]
    #[prefix(OPTIONS LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-createforeigntable: OPTIONS")]
    pub struct CreateGenericOptions {
        #[sep(COMMA)]
        pub list: one_or_many!(GenericOption),
    }
}

recursa::ast_node! {
    /// gram.y `columnDef: ColId Typename opt_column_storage
    /// opt_column_compression create_generic_options ColQualList` (REL_17_11
    /// gram.y 3770). The slots have a fixed order: `STORAGE`, then
    /// `COMPRESSION`, then `OPTIONS (...)`, and all three come before every
    /// `ColQualList` entry, `COLLATE` included.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: column_name; sql-createtable: data_type")]
    pub struct ColumnDef {
        pub name: crate::tokens::ColId,
        pub type_name: crate::ast::shared::expr::CastType,
        /// Added in 16: research, PostgreSQL 16, "Changes to existing
        /// statements" (REL_15_19 gram.y 3667 `columnDef` has no
        /// `opt_column_storage`; REL_16_15 gram.y 3707, commit 784cedda0).
        #[config(since = pg16)]
        pub storage: Option<StorageConstraint>,
        pub compression: Option<CompressionConstraint>,
        pub column_options: Option<CreateGenericOptions>,
        pub quals: ColQualList,
    }
}

impl<'input> ColumnDef<'input> {
    /// Returns true if any of this column's constraints is a PRIMARY KEY.
    pub fn primary_key(&self) -> bool {
        self.quals
            .constraints()
            .any(|c| matches!(c.elem(), Some(ColConstraintElem::PrimaryKey(_))))
    }
}

// --- Table-level constraints ---

recursa::ast_node! {
    /// `USING INDEX name` — gram.y `ExistingIndex`. The named index must
    /// already exist on the table; used by `PRIMARY KEY USING INDEX name` and
    /// `UNIQUE USING INDEX name` table constraint forms.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: ADD table_constraint_using_index")]
    pub struct ExistingIndex {
        #[prefix(USING INDEX)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// Body of a table-level `PRIMARY KEY` / `UNIQUE` constraint — either the
    /// `(cols) [INCLUDE (…)]` column-list form or the `USING INDEX name`
    /// existing-index form (gram.y `ConstraintElem` `PRIMARY KEY (cols) …`
    /// vs `PRIMARY KEY ExistingIndex …`, and the analogous `UNIQUE` pair).
    ///
    /// Variant ordering: `UsingIndex` first because its first token (`USING`)
    /// is disjoint from `(`; declaration order is then for clarity.
    #[derive(Debug)]
    pub enum IndexedConstraintBody {
        /// `USING INDEX name` — bind constraint to an existing index.
        UsingIndex(ExistingIndex),
        /// `(cols) [INCLUDE (…)]` — declare the constraint on columns.
        Columns(IndexedConstraintColumns),
    }
}

recursa::ast_node! {
    /// Parenthesized column list in a PRIMARY KEY or UNIQUE constraint.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct IndexedConstraintColumnList(
        /// gram.y `columnList`, which is not empty in each target version
        /// (REL_14_24 gram.y 3800 and 3831, REL_17_11 4144 and 4178, REL_18_6
        /// 4230 and 4265; issue #56).
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(crate::tokens::ColId),
        /// Added in 18: gram.y `opt_without_overlaps` after the last key
        /// column, a temporal key (docs/research/postgres-14-19-sql-syntax-changes.md,
        /// PostgreSQL 18, item 2; REL_18_6 gram.y `ConstraintElem`).
        #[config(since = pg18)]
        #[presence(WITHOUT OVERLAPS)]
        pub bool,
    );
}

recursa::ast_node! {
    /// `(cols) [INCLUDE (…)] [WITH (...)] [USING INDEX TABLESPACE name]` — the
    /// column-list branch of a PK/UNIQUE constraint body. Per gram.y
    /// `ConstraintElem`'s `UNIQUE … '(' columnList ')' opt_c_include
    /// opt_definition OptConsTableSpace ConstraintAttributeSpec` rule.
    #[derive(Debug)]
    pub struct IndexedConstraintColumns {
        pub columns: IndexedConstraintColumnList,
        pub include: Option<IncludeColumns>,
        /// `WITH definition` — gram.y's `opt_definition`: plain `ColLabel`
        /// names, so no `namespace.name` storage parameter (issue #50).
        pub with_storage: Option<crate::ast::ddl::publication::WithDefinition>,
        /// `USING INDEX TABLESPACE name` — gram.y's `OptConsTableSpace`.
        pub index_tablespace: Option<UsingIndexTablespace>,
    }
}

recursa::ast_node! {
    /// `PRIMARY KEY {(cols) [INCLUDE (…)] | USING INDEX name}` — table-level
    /// constraint. Per gram.y `ConstraintElem`:
    /// `PRIMARY KEY '(' columnList ')' opt_c_include … ConstraintAttributeSpec`
    /// or `PRIMARY KEY ExistingIndex ConstraintAttributeSpec`.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: PRIMARY KEY")]
    pub struct TablePrimaryKey {
        #[prefix(PRIMARY KEY)]
        pub body: IndexedConstraintBody,
        /// gram.y `ConstraintAttributeSpec`.
        pub attrs: zero_or_many!(IndexConstraintAttr),
    }
}

recursa::ast_node! {
    /// `INCLUDE (col, ...)` covering-index clause used on PRIMARY KEY / UNIQUE
    /// table constraints and on CREATE INDEX.
    #[derive(Debug)]
    #[prefix(INCLUDE LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-createindex: INCLUDE")]
    pub struct IncludeColumns {
        #[sep(COMMA)]
        pub columns: one_or_many!(crate::tokens::ColId),
    }
}

recursa::ast_node! {
    /// `UNIQUE {(cols) [INCLUDE (…)] | USING INDEX name}` — table-level
    /// constraint. Per gram.y `ConstraintElem`:
    /// `UNIQUE … '(' columnList ')' opt_c_include … ConstraintAttributeSpec`
    /// or `UNIQUE ExistingIndex ConstraintAttributeSpec`. The `USING INDEX`
    /// branch has no `NULLS [NOT] DISTINCT` qualifier (REL_17_11 gram.y
    /// 4144 and 4162; issue #57).
    #[derive(Debug)]
    #[prefix(UNIQUE)]
    #[meta(docs = "sql-createtable: UNIQUE")]
    pub struct TableUnique {
        pub body: TableUniqueBody,
        /// gram.y `ConstraintAttributeSpec`.
        pub attrs: zero_or_many!(IndexConstraintAttr),
    }
}

recursa::ast_node! {
    /// The body of a table-level `UNIQUE` constraint.
    ///
    /// Variant ordering: `UsingIndex` starts with `USING`; `Columns` with
    /// `NULLS` or `(`.
    #[derive(Debug)]
    pub enum TableUniqueBody {
        /// `USING INDEX name` — bind constraint to an existing index.
        UsingIndex(ExistingIndex),
        /// `[NULLS [NOT] DISTINCT] (cols) [INCLUDE (…)]`.
        Columns(TableUniqueColumns),
    }
}

recursa::ast_node! {
    /// `[NULLS [NOT] DISTINCT] (cols) ...` of a table-level `UNIQUE`.
    #[derive(Debug)]
    pub struct TableUniqueColumns {
        /// `NULLS [NOT] DISTINCT` qualifier. Added in 15: research,
        /// PostgreSQL 15, "Changes to existing statements" (REL_15_19 gram.y
        /// `opt_unique_null_treatment`).
        #[config(since = pg15)]
        pub nulls: Option<NullsDistinctQualifier>,
        pub columns: IndexedConstraintColumns,
    }
}

recursa::ast_node! {
    /// Parenthesized local-column list in a table-level foreign-key constraint.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct ForeignKeyColumnList(
        /// gram.y `columnList`, which is not empty in each target version
        /// (REL_14_24 gram.y 3881, REL_17_11 4231, REL_18_6 4319; issue #56).
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(crate::tokens::ColId),
        /// Added in 18: gram.y `optionalPeriodName`, the `PERIOD` column of a
        /// temporal foreign key (docs/research/postgres-14-19-sql-syntax-changes.md,
        /// PostgreSQL 18, item 3; REL_18_6 gram.y `ConstraintElem`).
        #[config(since = pg18)]
        pub Option<PeriodColumn>,
    );
}

// Added in 18: gram.y `optionalPeriodName: ',' PERIOD columnElem`
// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18, item 3).
#[cfg(feature = "since-pg18")]
recursa::ast_node! {
    /// `, PERIOD column` — the last column of a temporal foreign key, on the
    /// referencing and on the referenced side.
    #[derive(Debug)]
    pub struct PeriodColumn {
        #[prefix(COMMA PERIOD)]
        pub column: crate::tokens::ColId,
    }
}

// Added in 18: gram.y `opt_column_and_period_list`
// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18, item 3).
#[cfg(feature = "since-pg18")]
recursa::ast_node! {
    /// gram.y `opt_column_and_period_list: '(' columnList optionalPeriodName
    /// ')'`: the referenced columns of a table-level foreign key. Only the
    /// table-level form takes `PERIOD`; a column-level `REFERENCES` keeps
    /// [`ReferencedColumnList`] (`opt_column_list`).
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[meta(since = "pg14")]
    pub struct ForeignKeyReferencedColumnList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(crate::tokens::ColId),
        /// Added in 18: gram.y `optionalPeriodName`, the `PERIOD` column of the
        /// referenced side (docs/research/postgres-14-19-sql-syntax-changes.md,
        /// PostgreSQL 18, item 3; REL_18_6 gram.y
        /// `opt_column_and_period_list`). The list itself is a widening of
        /// `opt_column_list`, so only this element records.
        #[config(since = pg18)]
        pub Option<PeriodColumn>,
    );
}

// Added in 18: the referenced side of a table-level foreign key, which differs
// from a column-level `REFERENCES` in its column list
// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18, item 3).
#[cfg(feature = "since-pg18")]
recursa::ast_node! {
    /// `REFERENCES table [(col, ... [, PERIOD col])] [MATCH ...] [ON ...]` —
    /// gram.y `ConstraintElem`'s `REFERENCES qualified_name
    /// opt_column_and_period_list key_match key_actions`. The fields have the
    /// names of [`ReferencesConstraint`].
    #[derive(Debug)]
    #[meta(since = "pg14", docs = "sql-createtable: REFERENCES reftable")]
    pub struct ForeignKeyReferences {
        #[prefix(REFERENCES)]
        pub table: crate::ast::shared::names::QualifiedName,
        pub columns: Option<ForeignKeyReferencedColumnList>,
        pub match_clause: Option<MatchClause>,
        pub actions: Option<KeyActions>,
    }
}

recursa::ast_node! {
    /// `FOREIGN KEY (col, ...) REFERENCES table [(col, ...)] [MATCH ...] [ON ...] [DEFERRABLE ...] [INITIALLY ...]`
    #[derive(Debug)]
    #[prefix(FOREIGN KEY)]
    #[meta(docs = "sql-createtable: FOREIGN KEY")]
    pub struct TableForeignKey {
        pub columns: ForeignKeyColumnList,
        // A widening, not an addition (ADR 0010, `docs/minimum-version.md`):
        // the newer type accepts everything the older one does, so both arms
        // only remove and neither records. The gate for what 18 adds belongs
        // to those shapes.
        #[cfg(not(feature = "since-pg18"))]
        pub references: ReferencesConstraint,
        /// From 18 the referenced column list can end with `PERIOD col`,
        /// which a column-level `REFERENCES` cannot (REL_18_6 gram.y
        /// `opt_column_and_period_list`).
        #[cfg(feature = "since-pg18")]
        pub references: ForeignKeyReferences,
        /// gram.y `ConstraintAttributeSpec` after `key_actions`.
        pub attrs: zero_or_many!(ForeignKeyConstraintAttr),
    }
}

recursa::ast_node! {
    /// One entry in an EXCLUDE constraint's exclusion list: `index_elem WITH any_operator`.
    ///
    /// Postgres' `ExclusionConstraintElem`. The operator may also appear wrapped
    /// in `OPERATOR(...)` for the benefit of `ruleutils.c`; we accept both forms
    /// via [`ExclusionOperator`].
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: EXCLUDE")]
    pub struct ExclusionConstraintElem {
        pub elem: crate::ast::ddl::index::IndexElem,
        /// gram.y writes a plain `WITH` here, so PostgreSQL rejects an operator
        /// qualified by a schema named `time` or `ordinality`; pgtk-sql accepts
        /// it, as it did before the marker.
        pub with: crate::ast::shared::flags::AnyWith,
        pub op: ExclusionOperator,
    }
}

recursa::ast_node! {
    /// The operator slot of an exclusion constraint element.
    ///
    /// Two forms per `gram.y::ExclusionConstraintElem`:
    /// - `any_operator`                — bare operator name.
    /// - `OPERATOR ( any_operator )`   — same operator decorated with `OPERATOR(...)`.
    ///
    /// Variant ordering: `Decorated` starts with the `OPERATOR` keyword; `Plain`
    /// starts with an operator-name token. Their first sets are disjoint.
    #[derive(Debug)]
    pub enum ExclusionOperator {
        Decorated(ExclusionOperatorDecorated),
        Plain(crate::ast::shared::names::QualifiedOperatorName),
    }
}

recursa::ast_node! {
    /// `OPERATOR ( any_operator )` decorated form of an exclusion operator.
    #[derive(Debug)]
    pub struct ExclusionOperatorDecorated {
        #[prefix(OPERATOR LPAREN)]
        #[suffix(RPAREN)]
        pub name: crate::ast::shared::names::QualifiedOperatorName,
    }
}

recursa::ast_node! {
    /// `WHERE (predicate)` clause on an EXCLUDE constraint — Postgres'
    /// `OptWhereClause` in `gram.y`. The parens are mandatory (unlike the regular
    /// `WHERE expr` form used by SELECT).
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: EXCLUDE")]
    pub struct ExclusionWhereClause {
        #[prefix(WHERE LPAREN)]
        #[suffix(RPAREN)]
        pub expr: crate::ast::shared::expr::Expr,
    }
}

recursa::ast_node! {
    /// Parenthesized, non-empty list of exclusion-constraint elements.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct ExclusionConstraintList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(ExclusionConstraintElem),
    );
}

recursa::ast_node! {
    /// `EXCLUDE [USING method] (index_elem WITH op [, ...]) [INCLUDE (...)]
    ///         [WITH (storage_params)] [USING INDEX TABLESPACE name] [WHERE (expr)]
    ///         [DEFERRABLE/INITIALLY ...]` table-level constraint.
    ///
    /// Per `gram.y::ConstraintElem`:
    /// ```text
    /// EXCLUDE access_method_clause '(' ExclusionConstraintList ')'
    ///     opt_c_include opt_definition OptConsTableSpace OptWhereClause
    ///     ConstraintAttributeSpec
    /// ```
    #[derive(Debug)]
    #[prefix(EXCLUDE)]
    #[meta(docs = "sql-createtable: EXCLUDE")]
    pub struct TableExclude {
        /// `access_method_clause` — `USING method` is optional (defaults to gist).
        pub using: Option<crate::ast::ddl::index::UsingMethod>,
        pub exclusions: ExclusionConstraintList,
        /// `INCLUDE (col, ...)` covering-index clause.
        pub include: Option<IncludeColumns>,
        /// `WITH definition` (`opt_definition`): plain `ColLabel` names, so no
        /// `namespace.name` storage parameter (issue #50).
        pub with_storage: Option<crate::ast::ddl::publication::WithDefinition>,
        /// `USING INDEX TABLESPACE name` (`OptConsTableSpace`).
        pub index_tablespace: Option<UsingIndexTablespace>,
        /// `WHERE (expr)` partial-constraint predicate (parens mandatory).
        pub where_clause: Option<ExclusionWhereClause>,
        /// gram.y `ConstraintAttributeSpec`.
        pub attrs: zero_or_many!(IndexConstraintAttr),
    }
}

recursa::ast_node! {
    /// A table-level constraint kind.
    ///
    /// Variant ordering: `PRIMARY KEY` (PRIMARY), `FOREIGN KEY` (FOREIGN),
    /// `UNIQUE`, `CHECK`, `EXCLUDE` — all start with distinct unique keywords
    /// so order is not strictly required for disambiguation.
    #[derive(Debug)]
    pub enum TableConstraintKind {
        PrimaryKey(TablePrimaryKey),
        ForeignKey(TableForeignKey),
        Unique(TableUnique),
        Check(TableCheck),
        Exclude(TableExclude),
        /// Added in 18: gram.y `ConstraintElem: NOT NULL_P ColId
        /// ConstraintAttributeSpec` (docs/research/postgres-14-19-sql-syntax-changes.md,
        /// PostgreSQL 18, item 6; REL_18_6 gram.y `ConstraintElem`).
        #[config(since = pg18)]
        NotNull(TableNotNull),
    }
}

// Added in 18: a table-level `NOT NULL` constraint
// (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18, item 6).
#[cfg(feature = "since-pg18")]
recursa::ast_node! {
    /// `NOT NULL column [NO INHERIT] [NOT VALID]` — a table-level not-null
    /// constraint, which can have a name.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: NOT NULL")]
    pub struct TableNotNull {
        #[prefix(NOT NULL)]
        pub column: crate::tokens::ColId,
        /// gram.y `ConstraintAttributeSpec`.
        pub attrs: zero_or_many!(TableNotNullAttr),
    }
}

recursa::ast_node! {
    /// A table-level constraint with optional `CONSTRAINT name` prefix.
    #[derive(Debug)]
    pub struct TableConstraint {
        pub name: Option<ConstraintNamePrefix>,
        pub kind: TableConstraintKind,
    }
}

recursa::ast_node! {
    /// A single `INCLUDING` / `EXCLUDING` option on a `LIKE` source table clause.
    #[derive(Debug)]
    pub enum LikeOptionKind {
        #[token(ALL)]
        All,
        #[token(DEFAULTS)]
        Defaults,
        #[token(CONSTRAINTS)]
        Constraints,
        #[token(INDEXES)]
        Indexes,
        #[token(STORAGE)]
        Storage,
        #[token(COMMENTS)]
        Comments,
        #[token(STATISTICS)]
        Statistics,
        #[token(GENERATED)]
        Generated,
        #[token(IDENTITY)]
        Identity,
        #[token(COMPRESSION)]
        Compression,
    }
}

recursa::ast_node! {
    /// `INCLUDING what`.
    #[derive(Debug)]
    pub struct IncludingOption {
        #[prefix(INCLUDING)]
        pub what: LikeOptionKind,
    }
}

recursa::ast_node! {
    /// `EXCLUDING what`.
    #[derive(Debug)]
    pub struct ExcludingOption {
        #[prefix(EXCLUDING)]
        pub what: LikeOptionKind,
    }
}

recursa::ast_node! {
    /// One option on a `LIKE table` clause.
    #[derive(Debug)]
    pub enum LikeOption {
        Including(IncludingOption),
        Excluding(ExcludingOption),
    }
}

recursa::ast_node! {
    /// `LIKE source_table [INCLUDING/EXCLUDING option ...]` clause in a column
    /// list body. Copies column definitions (and optionally other properties)
    /// from an existing table.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: LIKE source_table")]
    pub struct LikeClause {
        #[prefix(LIKE)]
        pub source: crate::ast::shared::names::QualifiedName,
        pub options: zero_or_many!(LikeOption),
    }
}

recursa::ast_node! {
    /// One item in a CREATE TABLE column list: a `LIKE table` clause, a
    /// table-level constraint, or a column definition.
    ///
    /// Variant ordering: the `Like` variant starts with the `LIKE` keyword and
    /// must come first (its leading token is otherwise an infix operator in
    /// expressions, so it can't collide with `Column` which starts with an
    /// ident). `Constraint` must come before `Column` because its leading
    /// tokens (`CONSTRAINT`, `PRIMARY`, `UNIQUE`, `FOREIGN`, `CHECK`) are
    /// keywords, while a `Column` starts with an identifier.
    #[derive(Debug)]
    #[allow(
        clippy::large_enum_variant,
        reason = "keep the public parser AST variants inline and source-compatible"
    )]
    pub enum ColumnOrConstraint {
        Like(LikeClause),
        Constraint(TableConstraint),
        Column(ColumnDef),
    }
}

recursa::ast_node! {
    /// INHERITS clause: `INHERITS (parent, ...)`
    #[derive(Debug)]
    #[prefix(INHERITS LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-createtable: INHERITS")]
    pub struct InheritsClause {
        /// gram.y `OptInherit: INHERITS '(' qualified_name_list ')'`.
        #[sep(COMMA)]
        pub parents: one_or_many!(crate::ast::shared::names::QualifiedName),
    }
}

recursa::ast_node! {
    /// `TABLESPACE name` clause on CREATE TABLE / CREATE INDEX, placing the
    /// relation into a non-default tablespace.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: TABLESPACE tablespace_name")]
    pub struct TablespaceClause {
        #[prefix(TABLESPACE)]
        pub name: crate::tokens::ColId,
    }
}

/// Legacy OIDS choice exposed by [`ColumnsBody::with_oids`]. gram.y
/// `OptWith` has only `WITHOUT OIDS` (REL_14_24 gram.y 4068-4072), so `WITH
/// OIDS` is a syntax error (issue #57).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WithOidsClause {
    WithoutOids,
}

recursa::ast_node! {
    /// Parenthesized storage parameters following `WITH` on CREATE TABLE.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-createtable: WITH ( storage_parameter")]
    pub struct ColumnsStorageParams(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(crate::ast::ddl::index::StorageParam),
    );
}

recursa::ast_node! {
    /// gram.y `OptWith: WITH reloptions | WITHOUT OIDS`, on CREATE TABLE.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: WITH ( storage_parameter")]
    pub enum ColumnsWithClause {
        With(#[prefix(WITH)] ColumnsStorageParams),
        #[token(WITHOUT OIDS)]
        WithoutOids,
    }
}

recursa::ast_node! {
    /// `USING access_method` clause on CREATE TABLE, selecting a non-default
    /// table access method (e.g. `heap`, `heap2`).
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: USING method")]
    pub struct UsingAccessMethodClause {
        #[prefix(USING)]
        pub method: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// Column-based table body: `(cols_and_constraints) [INHERITS (...)] [PARTITION BY ...]`
    #[derive(Debug)]
    pub struct ColumnsBody {
        pub columns: TableElementList,
        pub inherits: Option<InheritsClause>,
        pub partition_by: Option<PartitionByClause>,
        pub using: Option<UsingAccessMethodClause>,
        pub with: Option<ColumnsWithClause>,
        pub on_commit: Option<OnCommitClause>,
        pub tablespace: Option<TablespaceClause>,
    }
}

impl<'input> ColumnsBody<'input> {
    /// Legacy OIDS clause, when present.
    pub fn with_oids(&self) -> Option<WithOidsClause> {
        match self.with.as_ref() {
            Some(ColumnsWithClause::WithoutOids) => Some(WithOidsClause::WithoutOids),
            Some(ColumnsWithClause::With(_)) | None => None,
        }
    }

    /// Storage parameters from `WITH (...)`, when present.
    pub fn with_storage(&self) -> Option<&[crate::ast::ddl::index::StorageParam<'input>]> {
        match self.with.as_ref() {
            Some(ColumnsWithClause::With(params)) => Some(params.0.as_slice()),
            Some(ColumnsWithClause::WithoutOids) | None => None,
        }
    }
}

recursa::ast_node! {
    /// Parenthesized list of zero or more table elements.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct TableElementList(
        #[sep(COMMA)]
        #[deref]
        pub zero_or_many!(ColumnOrConstraint),
    );
}

recursa::ast_node! {
    /// `ON COMMIT { PRESERVE ROWS | DELETE ROWS | DROP }` for temp tables.
    ///
    /// Variant ordering: distinct first tokens (`PRESERVE` / `DELETE` / `DROP`),
    /// so order is for clarity.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: ON COMMIT")]
    pub struct OnCommitClause {
        #[prefix(ON COMMIT)]
        pub action: OnCommitAction,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: PRESERVE ROWS; sql-createtable: DELETE ROWS; sql-createtable: DROP")]
    pub enum OnCommitAction {
        #[token(PRESERVE ROWS)]
        PreserveRows,
        #[token(DELETE ROWS)]
        DeleteRows,
        #[token(DROP)]
        Drop,
    }
}

recursa::ast_node! {
    /// One entry inside a `PARTITION OF parent (...)` column-option list.
    ///
    /// Unlike a full column definition, a partition column option omits the
    /// column type — the type is inherited from the parent table. It is just
    /// `name [WITH OPTIONS] [COLLATE "..."] [constraints...]`, or alternatively
    /// a full table-level constraint (e.g. `CONSTRAINT c CHECK (...)`).
    ///
    /// Variant ordering: `Constraint` (leading `CONSTRAINT` / `CHECK` /
    /// `PRIMARY` / `UNIQUE` / `FOREIGN` keywords) comes before `Column` (a
    /// bare identifier), so keyword-leading forms win.
    #[derive(Debug)]
    #[allow(clippy::large_enum_variant)]
    pub enum PartitionColumnOption {
        Constraint(TableConstraint),
        Column(PartitionColumnOptionDef),
    }
}

recursa::ast_node! {
    /// gram.y `columnOptions: ColId ColQualList | ColId WITH OPTIONS
    /// ColQualList` (REL_17_11 gram.y 3794): the qualifiers of a column of a
    /// typed table or a partition. `COLLATE` is a `ColQualList` entry, so it
    /// can come after a constraint.
    #[derive(Debug)]
    pub struct PartitionColumnOptionDef {
        pub name: crate::tokens::ColId,
        #[presence(WITH OPTIONS)]
        pub with_options: bool,
        pub quals: ColQualList,
    }
}

recursa::ast_node! {
    /// Optional parenthesized column-option list on typed and partition tables.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct PartitionColumnOptionList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(PartitionColumnOption),
    );
}

recursa::ast_node! {
    /// Partition-of table body: `PARTITION OF parent [(col_options, ...)] FOR VALUES IN (...) [PARTITION BY ...]`
    ///
    /// The optional `(col_options, ...)` list is a per-partition override of
    /// column constraints (e.g. `b NOT NULL`, `b DEFAULT 1`, `CONSTRAINT c CHECK
    /// (...)`), reusing the same `ColumnOrConstraint` grammar as a columns-based
    /// table body.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: PARTITION OF parent_table")]
    pub struct PartitionOfBody {
        #[prefix(PARTITION OF)]
        pub parent: crate::ast::shared::names::QualifiedName,
        pub column_options: Option<PartitionColumnOptionList>,
        /// gram.y `PartitionBoundSpec`: `FOR VALUES ...` or `DEFAULT`, one of
        /// them and only one (REL_17_11 gram.y 3103-3190; issue #57).
        pub bound: PartitionBoundSpec,
        pub partition_by: Option<PartitionByClause>,
        pub using: Option<UsingAccessMethodClause>,
        pub with: Option<ColumnsWithClause>,
        pub on_commit: Option<OnCommitClause>,
        pub tablespace: Option<TablespaceClause>,
    }
}

recursa::ast_node! {
    /// `OF type_name [(column_options)]` — typed-table body.
    ///
    /// Creates a table whose columns are derived from a composite type.
    /// Optional column options override constraints/defaults from the type.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: OF type_name")]
    pub struct OfTypeBody {
        #[prefix(OF)]
        pub type_name: crate::ast::shared::names::AnyName,
        pub column_options: Option<PartitionColumnOptionList>,
        pub partition_by: Option<PartitionByClause>,
        pub using: Option<UsingAccessMethodClause>,
        pub with: Option<ColumnsWithClause>,
        pub on_commit: Option<OnCommitClause>,
        pub tablespace: Option<TablespaceClause>,
    }
}

recursa::ast_node! {
    /// The source of a CTAS body after `AS` — a query, or a prepared statement
    /// invoked with `EXECUTE name [(args)]`.
    ///
    /// gram.y routes the second spelling through its own production
    /// (`ExecuteStmt: CREATE OptTemp TABLE create_as_target AS EXECUTE name
    /// execute_param_clause opt_with_data`), but on the surface it is a plain
    /// alternative in the same position, sharing the `WITH [NO] DATA` tail. The
    /// argument list is the same `execute_param_clause` as the standalone
    /// `EXECUTE` statement, so [`ExecuteStmt`] is reused whole.
    ///
    /// Variant ordering: `Execute` begins with the `EXECUTE` keyword while
    /// `Query` begins with `SELECT` / `TABLE` / `VALUES` / `WITH` / `(`, so the
    /// first-token sets are disjoint and order is for clarity.
    ///
    /// [`ExecuteStmt`]: crate::ast::tcl::prepared::ExecuteStmt
    #[derive(Debug)]
    #[meta(docs = "sql-createtableas: query")]
    pub enum CtasSource {
        Execute(boxed!(crate::ast::tcl::prepared::ExecuteStmt)),
        Query(boxed!(crate::ast::dml::values::Subquery)),
    }
}

recursa::ast_node! {
    /// gram.y `create_as_target AS { SelectStmt | EXECUTE name ... }
    /// opt_with_data`, after the table name: `[(col, ...)] [USING am]
    /// [WITH (...) | WITHOUT OIDS] [ON COMMIT ...] [TABLESPACE name] AS
    /// source [WITH [NO] DATA]` (REL_17_11 gram.y 4723-4737).
    #[derive(Debug)]
    #[meta(docs = "sql-createtableas")]
    pub struct AsQueryBody {
        /// gram.y `opt_column_list`.
        pub columns: Option<CtasColumnList>,
        pub using: Option<UsingAccessMethodClause>,
        pub with: Option<ColumnsWithClause>,
        pub on_commit: Option<OnCommitClause>,
        pub tablespace: Option<TablespaceClause>,
        #[prefix(AS)]
        pub source: CtasSource,
        pub with_data: Option<WithDataClause>,
    }
}

recursa::ast_node! {
    /// `WITH DATA` or `WITH NO DATA` modifier on a CTAS query.
    ///
    /// Variant ordering: `NoData` (`WITH NO DATA`, longer) before `Data`.
    #[derive(Debug)]
    #[meta(docs = "sql-createtableas: WITH [ NO ] DATA")]
    pub enum WithDataClause {
        #[token(WITH NO DATA)]
        NoData,
        #[token(WITH DATA)]
        Data,
    }
}

recursa::ast_node! {
    /// Required, non-empty CTAS output-column list.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-createtableas: column_name")]
    pub struct CtasColumnList {
        #[sep(COMMA)]
        pub columns: one_or_many!(crate::tokens::ColId),
    }
}

recursa::ast_node! {
    /// The body of a CREATE TABLE statement after `CREATE [TEMP] TABLE name`:
    /// gram.y `CreateStmt` and `CreateAsStmt`.
    ///
    /// Variant ordering: `PartitionOf` (`PARTITION`) and `OfType` (`OF`)
    /// start with keywords. `AsQuery` and `Columns` can both start with `(`:
    /// a column list of names is `AsQuery`, and a list of column definitions
    /// is `Columns`, decided by the token after the first name.
    #[derive(Debug)]
    pub enum CreateTableBody {
        AsQuery(AsQueryBody),
        PartitionOf(PartitionOfBody),
        /// `OF type_name [(column_options)] ...` — typed table.
        OfType(OfTypeBody),
        Columns(ColumnsBody),
    }
}

recursa::ast_node! {
    /// The body of gram.y `CreateStmt`: every form of [`CreateTableBody`]
    /// but `AS`. A CREATE SCHEMA element takes only this form (gram.y
    /// `schema_stmt: CreateStmt | ...`, REL_17_11 gram.y 1598; issue #57).
    #[derive(Debug)]
    pub enum CreatePlainTableBody {
        PartitionOf(PartitionOfBody),
        OfType(OfTypeBody),
        Columns(ColumnsBody),
    }
}

recursa::ast_node! {
    /// ```sql
    /// CREATE [TEMP | UNLOGGED] TABLE [IF NOT EXISTS] name body
    /// ```
    ///
    /// gram.y `OptTemp` holds one persistence keyword: `TEMP` and `UNLOGGED`
    /// together are a syntax error (REL_17_11 gram.y 3705-3725; issue #57).
    #[derive(Debug)]
    #[prefix(CREATE)]
    #[meta(description = "Define a new table.", docs = "sql-createtable; sql-createtableas")]
    pub struct CreateTableStmt {
        pub persistence: Option<crate::ast::ddl::sequence::CreatePersistence>,
        pub table: TableKeyword,
        #[presence(IF NOT EXISTS)]
        pub if_not_exists: bool,
        pub name: crate::ast::shared::names::QualifiedName,
        #[pretty(break_before = space)]
        pub body: CreateTableBody,
    }
}

recursa::ast_node! {
    /// The `TABLE` keyword after the optional persistence keyword. It is a
    /// field of its own, so it stays when the persistence is absent, and the
    /// `IF NOT EXISTS` presence after it stays inline in the rule (as
    /// [`SequenceKeyword`](crate::ast::ddl::sequence::SequenceKeyword)).
    #[derive(Debug)]
    pub enum TableKeyword {
        #[token(TABLE)]
        Table,
    }
}

recursa::ast_node! {
    /// gram.y `CreateAsStmt`, the only CREATE TABLE form that EXPLAIN takes
    /// (`ExplainableStmt: ... | CreateAsStmt`, REL_17_11 gram.y 11979-11990;
    /// issue #58).
    #[derive(Debug)]
    #[prefix(CREATE)]
    #[meta(docs = "sql-createtableas")]
    pub struct CreateTableAsStmt {
        pub persistence: Option<crate::ast::ddl::sequence::CreatePersistence>,
        pub table: TableKeyword,
        #[presence(IF NOT EXISTS)]
        pub if_not_exists: bool,
        pub name: crate::ast::shared::names::QualifiedName,
        pub body: AsQueryBody,
    }
}

recursa::ast_node! {
    /// gram.y `CreateStmt`, the CREATE TABLE form that a CREATE SCHEMA
    /// element takes (issue #57).
    #[derive(Debug)]
    #[prefix(CREATE)]
    #[meta(docs = "sql-createtable")]
    pub struct CreatePlainTableStmt {
        pub persistence: Option<crate::ast::ddl::sequence::CreatePersistence>,
        pub table: TableKeyword,
        #[presence(IF NOT EXISTS)]
        pub if_not_exists: bool,
        pub name: crate::ast::shared::names::QualifiedName,
        pub body: CreatePlainTableBody,
    }
}

impl<'input> CreateTableStmt<'input> {
    /// Returns all items (columns + table-level constraints) of a
    /// columns-based CREATE TABLE.
    pub fn items(&self) -> Option<&[ColumnOrConstraint<'input>]> {
        match &self.body {
            CreateTableBody::Columns(b) => Some(b.columns.0.as_slice()),
            CreateTableBody::PartitionOf(_)
            | CreateTableBody::AsQuery(_)
            | CreateTableBody::OfType(_) => None,
        }
    }

    /// Returns only the column definitions (excluding table constraints).
    pub fn column_defs(&self) -> Option<Vec<&ColumnDef<'input>>> {
        self.items().map(|s| {
            s.iter()
                .filter_map(|item| match item {
                    ColumnOrConstraint::Column(c) => Some(c),
                    ColumnOrConstraint::Constraint(_) | ColumnOrConstraint::Like(_) => None,
                })
                .collect()
        })
    }
}

// -----------------------------------------------------------------------
// Partition table support — folded in from the former `ast/partition.rs`.
//
// `CREATE TABLE ... PARTITION BY LIST (col)`
// `CREATE TABLE ... PARTITION OF parent FOR VALUES IN (val, ...)`
// -----------------------------------------------------------------------

recursa::ast_node! {
    /// One partition key item: `{ column_name | ( expr ) } [COLLATE collation] [opclass_name]`.
    ///
    /// The `opclass` operator class name is a trailing identifier (e.g.
    /// `point_ops`, `int4_ops`) that binds the column/expression to a specific
    /// operator class for the partition strategy.
    #[derive(Debug)]
    pub struct PartitionKeyItem {
        pub target: crate::ast::ddl::index::IndexTarget,
        /// gram.y `part_elem: ... opt_collate opt_qualified_name`: both are
        /// `any_name`.
        #[prefix(COLLATE)]
        pub collate: Option<crate::ast::shared::names::AnyName>,
        pub opclass: Option<crate::ast::shared::names::AnyName>,
    }
}

recursa::ast_node! {
    /// PARTITION BY LIST (col) clause: gram.y `PartitionSpec: PARTITION BY
    /// ColId '(' part_params ')'`.
    ///
    /// From 16 the action reads the strategy with `parsePartitionStrategy`,
    /// which compares the name with `list`, `range` and `hash` and ignores
    /// case (`pg_strcasecmp`). It rejects each other name (REL_16_15 gram.y
    /// 18756; REL_17_11 gram.y 19361; issue #55). Before 16 the raw parser
    /// keeps the name as it is (REL_15_19 gram.y `PartitionSpec`).
    // Added in 16: commit 5fca91025e0 moved `parsePartitionStrategy` into
    // gram.y (REL_16_15 gram.y 4384).
    #[config_attr(since = pg16, classify(strategy, fold = crate::ident::fold_name_caseless))]
    #[config_attr(
        since = pg16,
        reject(
            not_in(strategy, "list", "range", "hash"),
            code = "22023",
            message = "unrecognized partitioning strategy",
            cite = "REL_16_15 gram.y 18756; REL_17_11 gram.y 19361, parsePartitionStrategy",
        )
    )]
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: PARTITION BY")]
    pub struct PartitionByClause {
        #[prefix(PARTITION BY)]
        pub strategy: crate::tokens::ColId,
        /// Partition key items — may be plain column names or expressions like
        /// `((a+b)/2)`, optionally followed by a trailing opclass name.
        pub columns: PartitionKeyList,
    }
}

recursa::ast_node! {
    /// Parenthesized, comma-separated partition key list (`part_params`).
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct PartitionKeyList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(PartitionKeyItem),
    );
}

recursa::ast_node! {
    /// FOR VALUES IN (val, ...) clause — legacy name kept for backward compat
    /// with partition.rs own tests; the general form lives in `ForValuesClause`.
    #[derive(Debug)]
    #[prefix(FOR VALUES IN LPAREN)]
    #[suffix(RPAREN)]
    pub struct ForValuesInClause {
        #[sep(COMMA)]
        pub values: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// `FROM (...) TO (...)` range partition spec.
    #[derive(Debug)]
    #[meta(docs = "ddl-partitioning-overview-range")]
    pub struct FromToSpec {
        #[prefix(FROM)]
        pub from_values: PartitionValues,
        #[prefix(TO)]
        pub to_values: PartitionValues,
    }
}

recursa::ast_node! {
    /// Parenthesized value list in a partition bound.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct PartitionValues(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(Expr),
    );
}

recursa::ast_node! {
    /// `IN (val, ...)` list partition spec.
    #[derive(Debug)]
    #[prefix(IN LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "ddl-partitioning-overview-list")]
    pub struct InListSpec {
        #[sep(COMMA)]
        pub values: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// `MODULUS n`: one gram.y `hash_partbound_elem: NonReservedWord Iconst`
    /// (REL_17_11 gram.y 3196-3201). The value is an `Iconst` (issue #57).
    #[derive(Debug)]
    pub struct ModulusEntry {
        #[prefix(MODULUS)]
        pub value: literal::IntegerLit,
    }
}

recursa::ast_node! {
    /// `REMAINDER n`: one gram.y `hash_partbound_elem`.
    #[derive(Debug)]
    pub struct RemainderEntry {
        #[prefix(REMAINDER)]
        pub value: literal::IntegerLit,
    }
}

recursa::ast_node! {
    /// `WITH (MODULUS n, REMAINDER m)` hash partition spec.
    ///
    /// The action of gram.y `PartitionBoundSpec` rejects a list that has no
    /// `modulus` or no `remainder`, or one of them twice, and every other
    /// name (REL_17_11 gram.y 3103-3150; REL_14_24 gram.y `PartitionBoundSpec`).
    /// So the list is the two entries, in either order (issue #55).
    ///
    /// Variant ordering: the first entry decides.
    #[derive(Debug)]
    #[meta(docs = "ddl-partitioning-overview-hash")]
    pub enum WithModulusSpec {
        ModulusFirst(HashBoundModulusFirst),
        RemainderFirst(HashBoundRemainderFirst),
    }
}

recursa::ast_node! {
    /// `WITH (MODULUS n, REMAINDER m)`.
    #[derive(Debug)]
    #[prefix(WITH LPAREN)]
    #[suffix(RPAREN)]
    pub struct HashBoundModulusFirst {
        pub modulus: ModulusEntry,
        #[prefix(COMMA)]
        pub remainder: RemainderEntry,
    }
}

recursa::ast_node! {
    /// `WITH (REMAINDER m, MODULUS n)`.
    #[derive(Debug)]
    #[prefix(WITH LPAREN)]
    #[suffix(RPAREN)]
    pub struct HashBoundRemainderFirst {
        pub remainder: RemainderEntry,
        #[prefix(COMMA)]
        pub modulus: ModulusEntry,
    }
}

recursa::ast_node! {
    /// Body after `FOR VALUES` in a PARTITION OF clause. Variant ordering:
    /// `From` starts with `FROM`, `In` starts with `IN`, `With` starts with `WITH` —
    /// all distinct keywords, so peek disambiguation is trivial.
    #[derive(Debug)]
    pub enum ForValuesSpec {
        From(FromToSpec),
        In(InListSpec),
        With(WithModulusSpec),
    }
}

recursa::ast_node! {
    /// Full `FOR VALUES ...` clause in a `PARTITION OF ...` body.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: PARTITION OF parent_table")]
    pub struct ForValuesClause {
        #[prefix(FOR VALUES)]
        pub spec: ForValuesSpec,
    }
}

recursa::ast_node! {
    /// Column definition in partition table: `name type`.
    #[derive(Debug)]
    pub struct PartitionColumnDef {
        pub name: crate::tokens::ColId,
        pub type_name: CastType,
    }
}

recursa::ast_node! {
    /// Parenthesized column-definition list of a standalone partitioned table.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct PartitionColumnDefList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(PartitionColumnDef),
    );
}

recursa::ast_node! {
    /// CREATE TABLE with PARTITION BY: `CREATE TABLE name (cols) PARTITION BY strategy (cols)`.
    #[derive(Debug)]
    pub struct CreatePartitionedTableStmt {
        #[prefix(CREATE TABLE)]
        pub name: crate::tokens::ColId,
        pub columns: PartitionColumnDefList,
        pub partition_by: PartitionByClause,
    }
}

recursa::ast_node! {
    /// CREATE TABLE ... PARTITION OF parent FOR VALUES IN (...) [PARTITION BY ...].
    #[derive(Debug)]
    pub struct CreatePartitionOfStmt {
        #[prefix(CREATE TABLE)]
        pub name: crate::tokens::ColId,
        #[prefix(PARTITION OF)]
        pub parent: crate::tokens::ColId,
        pub for_values: ForValuesInClause,
        pub partition_by: Option<PartitionByClause>,
    }
}

// -----------------------------------------------------------------------
// DROP TABLE — folded in from the former `ast/drop_table.rs`.
// -----------------------------------------------------------------------

recursa::ast_node! {
    /// ```sql
    /// DROP TABLE [IF EXISTS] name [, name ...] [CASCADE | RESTRICT]
    /// ```
    #[derive(Debug)]
    #[prefix(DROP TABLE)]
    #[meta(description = "Remove a table.", docs = "sql-droptable")]
    pub struct DropTableStmt {
        #[presence(IF EXISTS)]
        pub if_exists: bool,
        #[sep(COMMA)]
        /// gram.y `any_name_list`: one or more names.
        pub names: one_or_many!(crate::ast::shared::names::AnyName),
        pub behavior: Option<DropBehavior>,
    }
}

// =========================================================================
// ALTER/DROP TABLE — appended from simple_stmts.rs during physical extraction.
// =========================================================================

recursa::ast_node! {
    /// `ALTER TABLE ...` — Postgres' `AlterTableStmt` (table object kind), plus
    /// the table-shaped branches of `RenameStmt` and `AlterObjectSchemaStmt`.
    ///
    /// pgtk-sql keeps one LR production family for `ALTER TABLE`, so this one struct
    /// covers every shape that begins with those two keywords:
    ///
    /// - `ALTER TABLE [IF EXISTS] [ONLY] name [*] alter_table_cmds`
    /// - `ALTER TABLE [IF EXISTS] [ONLY] name [*] partition_cmd`
    /// - `ALTER TABLE [IF EXISTS] name RENAME TO new`
    /// - `ALTER TABLE [IF EXISTS] [ONLY] name [*] RENAME [COLUMN] old TO new`
    /// - `ALTER TABLE [IF EXISTS] [ONLY] name [*] RENAME CONSTRAINT old TO new`
    /// - `ALTER TABLE [IF EXISTS] name SET SCHEMA new`
    /// - `ALTER TABLE ALL IN TABLESPACE name [OWNED BY roles] SET TABLESPACE new
    ///    [NOWAIT]`
    ///
    /// The two top-level shapes — the bulk `ALL IN TABLESPACE …` form and the
    /// per-relation form — are split into an enum body.
    #[derive(Debug)]
    #[meta(description = "Change the definition of a table.", docs = "sql-altertable")]
    pub struct AlterTableStmt {
        #[prefix(ALTER TABLE)]
        pub body: AlterTableBody,
    }
}

recursa::ast_node! {
    /// Body of `ALTER TABLE ...` — either the bulk-relocate `ALL IN TABLESPACE`
    /// form or a per-relation form.
    ///
    /// Variant ordering: `All` (starts with `ALL`) before `Single` (starts with
    /// `IF` / `ONLY` / `qualified_name`, never `ALL`).
    #[derive(Debug)]
    pub enum AlterTableBody {
        All(AllInTablespaceBody),
        Single(AlterTableSingle),
    }
}

recursa::ast_node! {
    /// Per-relation `ALTER TABLE` body: `[IF EXISTS] [ONLY] name [*] action`.
    ///
    /// The relation reference is Postgres' `relation_expr`: a `qualified_name`
    /// optionally prefixed by `ONLY` and/or suffixed by `*`. The `ONLY (name)`
    /// parenthesised form is not exercised by any corpus statement, so it is
    /// not modelled.
    #[derive(Debug)]
    pub struct AlterTableSingle {
        pub if_exists: Option<IfExists>,
        pub relation: crate::ast::shared::names::RelationExpr,
        pub action: AlterTableSingleAction,
    }
}

recursa::ast_node! {
    /// One action on a per-relation `ALTER TABLE` body — covers Postgres'
    /// `alter_table_cmds`, `partition_cmd`, `RenameStmt` (table/column/constraint
    /// rename), and `AlterObjectSchemaStmt` (SET SCHEMA) for tables.
    ///
    /// Variant ordering:
    /// - `RenameConstraint` (`RENAME CONSTRAINT …`) before `RenameColumn`
    ///   (`RENAME [COLUMN] …`) before `Rename` (`RENAME TO …`) — all start with
    ///   `RENAME`; `Rename` succeeds only when the second token is `TO`,
    ///   `RenameColumn` only when the second is `COLUMN` or an ident, and
    ///   `RenameConstraint` only when the second is `CONSTRAINT`.
    /// - `SetSchema` (`SET SCHEMA name`) before `Cmds` — both can begin with
    ///   `SET`, but `SET SCHEMA` is not in `alter_table_cmd` so the parser must
    ///   try it first.
    /// - `Partition` (`ATTACH PARTITION` / `DETACH PARTITION`) before `Cmds` —
    ///   `alter_table_cmd` does not begin with `ATTACH`/`DETACH`, but listing
    ///   the partition cmd first is clearer.
    /// - `Cmds` last — the catch-all for the comma-separated `alter_table_cmds`.
    #[derive(Debug)]
    pub enum AlterTableSingleAction {
        RenameConstraint(AlterTableRenameConstraint),
        RenameColumn(RenameColumnClause),
        Rename(RenameTo),
        SetSchema(SetSchemaClause),
        Partition(PartitionCmd),
        Cmds(AlterTableCmds),
    }
}

recursa::ast_node! {
    /// `RENAME CONSTRAINT old TO new` — Postgres' `RenameStmt` branch for table
    /// constraints.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: RENAME")]
    pub struct AlterTableRenameConstraint {
        #[prefix(RENAME CONSTRAINT)]
        pub old_name: crate::tokens::ColId,
        #[prefix(TO)]
        pub new_name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// Comma-separated `alter_table_cmds` on ALTER TABLE.
    #[derive(Debug)]
    pub struct AlterTableCmds {
        #[sep(COMMA)]
        pub cmds: one_or_many!(AlterTableCmd),
    }
}

recursa::ast_node! {
    /// Postgres' `partition_cmd`: a single `ATTACH PARTITION` or `DETACH
    /// PARTITION` action on a partitioned table.
    ///
    /// Variant ordering: `Attach` (ATTACH) and `Detach` (DETACH) have disjoint
    /// first tokens, so order is for clarity.
    #[derive(Debug)]
    pub enum PartitionCmd {
        Attach(AttachPartitionCmd),
        Detach(DetachPartitionCmd),
    }
}

recursa::ast_node! {
    /// `ATTACH PARTITION qualified_name partition_bound_spec` — adds an existing
    /// table as a partition of the target partitioned table.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: ATTACH PARTITION partition_name")]
    pub struct AttachPartitionCmd {
        #[prefix(ATTACH PARTITION)]
        pub name: QualifiedName,
        pub bound: PartitionBoundSpec,
    }
}

recursa::ast_node! {
    /// `DETACH PARTITION qualified_name [CONCURRENTLY | FINALIZE]` — removes a
    /// partition from its parent.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DETACH PARTITION partition_name")]
    pub struct DetachPartitionCmd {
        #[prefix(DETACH PARTITION)]
        pub name: QualifiedName,
        pub mode: Option<DetachPartitionMode>,
    }
}

recursa::ast_node! {
    /// Trailing mode keyword on `DETACH PARTITION`: `CONCURRENTLY` (the default
    /// nonblocking detach) or `FINALIZE` (completes a previously-CONCURRENTLY
    /// detached partition).
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DETACH PARTITION partition_name")]
    pub enum DetachPartitionMode {
        #[token(CONCURRENTLY)]
        Concurrently,
        #[token(FINALIZE)]
        Finalize,
    }
}

recursa::ast_node! {
    /// Postgres' `PartitionBoundSpec` — the partition bound used by `ATTACH
    /// PARTITION`. One of:
    ///
    /// - `DEFAULT` (the catch-all partition)
    /// - `FOR VALUES IN (val, ...)` (list)
    /// - `FOR VALUES FROM (...) TO (...)` (range)
    /// - `FOR VALUES WITH (MODULUS n, REMAINDER m)` (hash)
    ///
    /// Variant ordering: `Default` (one keyword, distinct first token) before
    /// `ForValues` (begins with `FOR`).
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: PARTITION OF parent_table")]
    pub enum PartitionBoundSpec {
        #[token(DEFAULT)]
        Default,
        ForValues(crate::ast::ddl::table::ForValuesClause),
    }
}

recursa::ast_node! {
    /// A single `alter_table_cmd` — one comma-separated entry in `alter_table_cmds`.
    ///
    /// Variant ordering:
    /// - `ADD …` family: longer-prefix variants first. `AddColumnIfNotExists`
    ///   (4 keywords `ADD COLUMN IF NOT EXISTS`) before `AddIfNotExists`
    ///   (`ADD IF NOT EXISTS`) before `AddColumn` (`ADD COLUMN`) before
    ///   `AddConstraint` (`ADD …` table-constraint) before `AddColumnBare`
    ///   (`ADD coldef`).
    /// - `ALTER …` family: `AlterColumnCmd` (matches `ALTER [COLUMN] colname …`).
    /// - `ALTER CONSTRAINT name …` is a separate top-level variant, listed
    ///   before `AlterColumnCmd` so the `CONSTRAINT` keyword wins.
    /// - `DROP …` family: `DropConstraintIfExists` (5 tokens), `DropConstraint`,
    ///   `DropColumnIfExists` (with optional COLUMN), `DropColumn`.
    /// - `ENABLE`/`DISABLE`: multi-token `ENABLE REPLICA TRIGGER` / `ENABLE
    ///   ALWAYS TRIGGER` before `ENABLE TRIGGER`; same for RULE; `ENABLE ROW
    ///   LEVEL SECURITY` and `DISABLE ROW LEVEL SECURITY`.
    /// - `SET WITHOUT CLUSTER` / `SET WITHOUT OIDS` / `SET LOGGED` /
    ///   `SET UNLOGGED` / `SET ACCESS METHOD` / `SET TABLESPACE` /
    ///   `SET (reloptions)` — all start with `SET` but each disambiguates on
    ///   the second token.
    /// - `RESET (reloptions)` — disjoint from `SET …`.
    /// - `CLUSTER ON name`, `INHERIT name`, `NO INHERIT name`, `OF type_name`,
    ///   `NOT OF`, `OWNER TO role`, `REPLICA IDENTITY …`, `FORCE ROW LEVEL
    ///   SECURITY`, `NO FORCE ROW LEVEL SECURITY`, `VALIDATE CONSTRAINT name`
    ///   — each commits on a unique leading keyword (with `NO …` and `NOT …` carefully
    ///   placed against single-keyword variants).
    /// - `GenericOptions` (FOREIGN-TABLE OPTIONS clause) last — `OPTIONS` is a
    ///   unique leading keyword.
    #[derive(Debug)]
    #[allow(
        clippy::large_enum_variant,
        reason = "keep the public parser AST variants inline and source-compatible"
    )]
    pub enum AlterTableCmd {
        // ADD ... — longer prefixes first.
        AddColumnIfNotExists(AddColumnIfNotExistsCmd),
        AddIfNotExists(AddIfNotExistsCmd),
        AddColumn(AddColumnCmd),
        AddConstraint(AddTableConstraintCmd),
        AddColumnBare(AddColumnBareCmd),
        // ALTER CONSTRAINT ...
        AlterConstraint(AlterConstraintCmd),
        /// Added in 18: gram.y `alter_table_cmd: ALTER CONSTRAINT name
        /// INHERIT` (docs/research/postgres-14-19-sql-syntax-changes.md,
        /// PostgreSQL 18, item 5; REL_18_6 gram.y `alter_table_cmd`).
        #[config(since = pg18)]
        AlterConstraintInherit(AlterConstraintInheritCmd),
        // ALTER [COLUMN] colname ...
        AlterColumn(AlterColumnCmd),
        // DROP ... — longer prefixes first.
        DropConstraintIfExists(DropConstraintIfExistsCmd),
        DropConstraint(DropConstraintCmd),
        DropColumnIfExists(DropColumnIfExistsCmd),
        DropColumn(DropColumnCmd),
        // ENABLE / DISABLE variants — longer prefixes first.
        EnableReplicaTrigger(EnableReplicaTriggerCmd),
        EnableAlwaysTrigger(EnableAlwaysTriggerCmd),
        EnableReplicaRule(EnableReplicaRuleCmd),
        EnableAlwaysRule(EnableAlwaysRuleCmd),
        EnableTrigger(EnableTriggerCmd),
        EnableRule(EnableRuleCmd),
        EnableRowSecurity(EnableRowSecurityCmd),
        DisableTrigger(DisableTriggerCmd),
        DisableRule(DisableRuleCmd),
        DisableRowSecurity(DisableRowSecurityCmd),
        // FORCE / NO FORCE ROW LEVEL SECURITY — NO FORCE listed first.
        NoForceRowSecurity(NoForceRowSecurityCmd),
        ForceRowSecurity(ForceRowSecurityCmd),
        // CLUSTER ON / SET WITHOUT CLUSTER.
        ClusterOn(ClusterOnCmd),
        // SET ... variants — longest prefixes first.
        SetWithoutCluster(SetWithoutClusterCmd),
        SetWithoutOids(SetWithoutOidsCmd),
        SetLogged(SetLoggedCmd),
        SetUnlogged(SetUnloggedCmd),
        /// Added in 15: research, PostgreSQL 15, "Changes to existing statements"
        /// (REL_15_19 gram.y `alter_table_cmd: SET ACCESS METHOD name`).
        #[config(since = pg15)]
        SetAccessMethod(SetAccessMethodClause),
        SetTablespace(SetTablespaceClause),
        SetReloptions(SetReloptions),
        ResetReloptions(ResetReloptions),
        // REPLICA IDENTITY ...
        ReplicaIdentity(ReplicaIdentityCmd),
        // INHERIT / NO INHERIT — NO INHERIT listed first.
        NoInherit(NoInheritCmd),
        Inherit(InheritCmd),
        // OF / NOT OF.
        NotOf(NotOfCmd),
        Of(OfCmd),
        // OWNER TO role.
        Owner(OwnerTo),
        // VALIDATE CONSTRAINT name.
        ValidateConstraint(ValidateConstraintCmd),
        // OPTIONS (...)  — foreign-table alter_generic_options. Listed last so
        // every keyword-led variant above wins first.
        GenericOptions(AlterGenericOptions),
    }
}

recursa::ast_node! {
    /// `ADD COLUMN IF NOT EXISTS columnDef`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: ADD [ COLUMN ]")]
    pub struct AddColumnIfNotExistsCmd {
        #[prefix(ADD COLUMN)]
        pub if_not_exists: IfNotExists,
        pub column_def: crate::ast::ddl::table::ColumnDef,
    }
}

recursa::ast_node! {
    /// `ADD IF NOT EXISTS columnDef`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: ADD [ COLUMN ]")]
    pub struct AddIfNotExistsCmd {
        #[prefix(ADD)]
        pub if_not_exists: IfNotExists,
        pub column_def: crate::ast::ddl::table::ColumnDef,
    }
}

recursa::ast_node! {
    /// `ADD COLUMN columnDef`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: ADD [ COLUMN ]")]
    pub struct AddColumnCmd {
        #[prefix(ADD COLUMN)]
        pub column_def: crate::ast::ddl::table::ColumnDef,
    }
}

recursa::ast_node! {
    /// `ADD TableConstraint [NOT VALID]` — table-level constraint with optional
    /// `NOT VALID` marker (Postgres routes this through `ConstraintAttributeSpec`
    /// on the constraint).
    ///
    /// The `NOT VALID` modifier is part of the constraint's attribute list in
    /// gram.y; pgtk-sql models it as a trailing `Option` on this `AlterTableCmd`
    /// variant for symmetry with the corpus' usage (it only ever sits at the end).
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: ADD table_constraint")]
    pub struct AddTableConstraintCmd {
        /// gram.y `ADD_P TableConstraint`: `NOT VALID` is an entry of the
        /// constraint's own `ConstraintAttributeSpec`, not a suffix of the
        /// command.
        #[prefix(ADD)]
        pub constraint: crate::ast::ddl::table::TableConstraint,
    }
}

recursa::ast_node! {
    /// `ADD columnDef` (no `COLUMN` keyword, no `IF NOT EXISTS`).
    ///
    /// Listed last in the ADD family because every column definition begins with
    /// a bareword (the column name), which would otherwise greedily swallow
    /// `COLUMN`, `IF`, `CONSTRAINT`, etc.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: ADD [ COLUMN ]")]
    pub struct AddColumnBareCmd {
        #[prefix(ADD)]
        pub column_def: crate::ast::ddl::table::ColumnDef,
    }
}

recursa::ast_node! {
    /// `ALTER CONSTRAINT name [DEFERRABLE | NOT DEFERRABLE] [INITIALLY {DEFERRED
    /// | IMMEDIATE}]` — Postgres' `AT_AlterConstraint` action.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: ALTER CONSTRAINT")]
    pub struct AlterConstraintCmd {
        #[prefix(ALTER CONSTRAINT)]
        pub name: crate::tokens::ColId,
        /// gram.y `ConstraintAttributeSpec`.
        pub attrs: zero_or_many!(AlterConstraintAttr),
    }
}

// Added in 18: see `AlterTableCmd::AlterConstraintInherit`.
#[cfg(feature = "since-pg18")]
recursa::ast_node! {
    /// `ALTER CONSTRAINT name INHERIT` — makes a not-null constraint
    /// inheritable again.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: ALTER CONSTRAINT ... INHERIT")]
    pub struct AlterConstraintInheritCmd {
        #[prefix(ALTER CONSTRAINT)]
        #[suffix(INHERIT)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `ALTER [COLUMN] colname …` — the big `ALTER COLUMN` cmd. A column
    /// number in place of the name takes only `SET STATISTICS` (gram.y
    /// `alter_table_cmd: ALTER opt_column Iconst SET STATISTICS
    /// set_statistics_value`, REL_17_11 gram.y 2481).
    #[derive(Debug)]
    pub struct AlterColumnCmd {
        #[prefix(ALTER optional(COLUMN))]
        pub target: AlterColumnTarget,
    }
}

recursa::ast_node! {
    /// The column of an [`AlterColumnCmd`], with its action.
    #[derive(Debug)]
    pub enum AlterColumnTarget {
        Number(crate::ast::ddl::index::AlterColumnNumberStatistics),
        Name(AlterColumnName),
    }
}

recursa::ast_node! {
    /// `colname action`.
    #[derive(Debug)]
    pub struct AlterColumnName {
        pub name: crate::tokens::ColId,
        pub action: AlterColumnAction,
    }
}

recursa::ast_node! {
    /// One action on `ALTER [COLUMN] colname …` — the full per-column command
    /// space.
    ///
    /// Variant ordering: longer/more-specific prefixes first.
    /// - `SET …` family: `SET EXPRESSION AS (expr)` (3 keywords before `(`),
    ///   `SET DATA TYPE Typename …` (SET DATA TYPE), `SET STATISTICS value`,
    ///   `SET COMPRESSION`, `SET STORAGE`, `SET DEFAULT expr` (followed by an
    ///   expression), `SET NOT NULL`, `SET (reloptions)`. Each disambiguates on
    ///   the second token after `SET`.
    /// - `DROP …` family: `DROP EXPRESSION [IF EXISTS]`, `DROP IDENTITY [IF
    ///   EXISTS]`, `DROP NOT NULL`, `DROP DEFAULT`. Each disambiguates on the
    ///   second token after `DROP`.
    /// - `ADD GENERATED … AS IDENTITY [(opts)]` — `ADD` is unique.
    /// - `RESET (reloptions)` — `RESET` is unique.
    /// - `TYPE Typename [COLLATE …] [USING expr]` — bare `TYPE` form (the
    ///   `SET DATA` is optional in gram.y).
    /// - `IdentityOpts` — `alter_identity_column_option_list` (one or more of
    ///   `SET GENERATED {ALWAYS|BY DEFAULT}` / `SET seq_option` /
    ///   `RESTART [WITH n]`). Chained via the no-separator `Seq1` shape; covers
    ///   both the single-element form (e.g. `SET GENERATED ALWAYS` alone) and
    ///   the multi-element form (`SET GENERATED BY DEFAULT SET INCREMENT BY 2
    ///   RESTART`). Listed last in the SET/RESTART family so the longer-prefix
    ///   SET variants commit first; the bare `RESTART` keyword is unique and
    ///   only matched here.
    /// - `GenericOptions` (`OPTIONS (...)`) — foreign-table column options.
    #[derive(Debug)]
    pub enum AlterColumnAction {
        // SET ... — longest prefixes first.
        // Added in 17: see `AlterColSetExpression`.
        #[config(since = pg17)]
        SetExpressionAs(AlterColSetExpression),
        SetDataType(AlterColSetDataType),
        SetStatistics(AlterColSetStatistics),
        SetCompression(AlterColSetCompression),
        SetStorage(AlterColSetStorage),
        SetNotNull(AlterColSetNotNull),
        SetDefault(AlterColSetDefault),
        SetReloptions(SetReloptions),
        // DROP ... — longest prefixes first.
        DropExpression(AlterColDropExpression),
        DropIdentity(AlterColDropIdentity),
        DropNotNull(AlterColDropNotNull),
        DropDefault(AlterColDropDefault),
        // ADD GENERATED ... AS IDENTITY [(opts)]
        AddIdentity(AlterColAddIdentity),
        // RESET (reloptions)
        ResetReloptions(ResetReloptions),
        // TYPE Typename [COLLATE …] [USING expr] — without leading SET DATA.
        Type(AlterColTypeBare),
        // alter_identity_column_option_list — chained SET GENERATED / SET
        // seq_option / RESTART [WITH n] items (single- or multi-element).
        IdentityOpts(AlterIdentityOpts),
        // FOREIGN-TABLE column OPTIONS (...).
        GenericOptions(AlterGenericOptions),
    }
}

recursa::ast_node! {
    /// One element of `alter_identity_column_option_list` (gram.y):
    /// `SET GENERATED {ALWAYS|BY DEFAULT}` | `SET seq_option` | `RESTART [WITH n]`.
    ///
    /// Variant ordering: `SetGenerated` (`SET GENERATED …`) before
    /// `SetSeqOption` (`SET …seq_option`) so the more specific `SET GENERATED`
    /// 2-token peek commits first; both share the leading `SET`. `Restart`
    /// has a disjoint leading `RESTART` token.
    #[derive(Debug)]
    pub enum AlterIdentityOption {
        SetGenerated(AlterColSetGenerated),
        SetSeqOption(AlterColSetSeqOption),
        Restart(AlterColRestart),
    }
}

recursa::ast_node! {
    /// `alter_identity_column_option_list` — one or more
    /// [`AlterIdentityOption`] items in sequence, no separator.
    #[derive(Debug)]
    pub struct AlterIdentityOpts {
        pub items: one_or_many!(AlterIdentityOption),
    }
}

// Added in 17: research, PostgreSQL 17, "Changes to existing statements"
// (REL_17_11 gram.y 2441).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `SET EXPRESSION AS (expr)` — adjust a generated column's expression.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET EXPRESSION AS")]
    pub struct AlterColSetExpression {
        #[prefix(SET EXPRESSION AS LPAREN)]
        #[suffix(RPAREN)]
        pub expr: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `[SET DATA] TYPE Typename [COLLATE name] [USING expr]` — change a column's
    /// type. The `SET DATA` is mandatory in this variant (the leading-`SET` form);
    /// the bare `TYPE …` form is `AlterColTypeBare`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET DATA TYPE")]
    pub struct AlterColSetDataType {
        #[prefix(SET DATA TYPE)]
        pub type_name: CastType,
        pub collate: Option<crate::ast::ddl::table::CollateClause>,
        pub using: Option<AlterColUsing>,
    }
}

recursa::ast_node! {
    /// `SET STATISTICS { SignedIconst | DEFAULT }` — adjust per-column statistics
    /// target.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET STATISTICS")]
    pub struct AlterColSetStatistics {
        #[prefix(SET STATISTICS)]
        pub value: SetStatisticsValue,
    }
}

recursa::ast_node! {
    /// `SET COMPRESSION { name | DEFAULT }` — change a column's compression
    /// method.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET COMPRESSION compression_method")]
    pub struct AlterColSetCompression {
        #[prefix(SET COMPRESSION)]
        pub target: ColumnCompressionTarget,
    }
}

recursa::ast_node! {
    /// `SET DEFAULT expr` — set a column's default expression.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET/DROP DEFAULT")]
    pub struct AlterColSetDefault {
        #[prefix(SET DEFAULT)]
        pub expr: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `DROP DEFAULT` — drop a column's default expression.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET/DROP DEFAULT")]
    pub enum AlterColDropDefault {
        #[token(DROP DEFAULT)]
        Value,
    }
}

recursa::ast_node! {
    /// `USING expr` clause on `ALTER COLUMN … TYPE …`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET DATA TYPE")]
    pub struct AlterColUsing {
        #[prefix(USING)]
        pub expr: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `TYPE Typename [COLLATE name] [USING expr]` — change a column's type
    /// without the leading `SET DATA`. Postgres accepts both spellings.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET DATA TYPE")]
    pub struct AlterColTypeBare {
        #[prefix(TYPE)]
        pub type_name: CastType,
        pub collate: Option<crate::ast::ddl::table::CollateClause>,
        pub using: Option<AlterColUsing>,
    }
}

recursa::ast_node! {
    /// `SET GENERATED { ALWAYS | BY DEFAULT }` — change the identity column
    /// generation mode.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET GENERATED")]
    pub struct AlterColSetGenerated {
        #[prefix(SET GENERATED)]
        pub mode: crate::ast::ddl::table::GeneratedIdentityMode,
    }
}

recursa::ast_node! {
    /// `SET STORAGE { PLAIN | EXTERNAL | EXTENDED | MAIN | DEFAULT }` — adjust a
    /// column's TOAST storage strategy.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET STORAGE")]
    pub struct AlterColSetStorage {
        // 16 accepts `DEFAULT` (`column_storage`): research, PostgreSQL 16,
        // "Changes to existing statements" (commit b9424d014). REL_15_19 gram.y
        // has `ALTER opt_column ColId SET STORAGE ColId`.
        // A widening, not an addition (ADR 0010, `docs/minimum-version.md`):
        // the newer type accepts everything the older one does, so both arms
        // only remove and neither records. The gate for what 16 adds belongs
        // to those shapes.
        #[cfg(feature = "since-pg16")]
        #[prefix(SET STORAGE)]
        pub mode: crate::ast::ddl::table::ColumnStorageMode,
        #[cfg(not(feature = "since-pg16"))]
        #[prefix(SET STORAGE)]
        pub mode: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `SET NOT NULL` — add a NOT NULL marker on the column.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET/DROP NOT NULL")]
    pub enum AlterColSetNotNull {
        #[token(SET NOT NULL)]
        Value,
    }
}

recursa::ast_node! {
    /// One `SET SeqOptElem` action on an identity column. The option is
    /// [`IdentitySeqOption`], which leaves out the three options that gram.y
    /// rejects here.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET sequence_option")]
    pub struct AlterColSetSeqOption {
        #[prefix(SET)]
        pub option: crate::ast::ddl::table::IdentitySeqOption,
    }
}

recursa::ast_node! {
    /// `DROP EXPRESSION [IF EXISTS]` — remove a generated column's expression,
    /// turning it into a regular column.
    #[derive(Debug)]
    #[prefix(DROP EXPRESSION)]
    #[meta(docs = "sql-altertable: DROP EXPRESSION")]
    pub struct AlterColDropExpression {
        pub if_exists: Option<IfExists>,
    }
}

recursa::ast_node! {
    /// `DROP IDENTITY [IF EXISTS]` — remove an identity-column property.
    #[derive(Debug)]
    #[prefix(DROP IDENTITY)]
    #[meta(docs = "sql-altertable: DROP IDENTITY")]
    pub struct AlterColDropIdentity {
        pub if_exists: Option<IfExists>,
    }
}

recursa::ast_node! {
    /// `DROP NOT NULL` — remove a NOT NULL marker.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET/DROP NOT NULL")]
    pub enum AlterColDropNotNull {
        #[token(DROP NOT NULL)]
        Value,
    }
}

recursa::ast_node! {
    /// `ADD GENERATED { ALWAYS | BY DEFAULT } AS IDENTITY [(seq_options)]` —
    /// add an identity property to an existing column.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: ADD GENERATED")]
    pub struct AlterColAddIdentity {
        #[prefix(ADD)]
        pub identity: crate::ast::ddl::table::GeneratedIdentityConstraint,
    }
}

recursa::ast_node! {
    /// `RESTART [WITH NumericOnly]` — restart an identity column's sequence.
    #[derive(Debug)]
    #[prefix(RESTART)]
    #[meta(docs = "sql-altertable: RESTART")]
    pub struct AlterColRestart {
        pub value: Option<RestartWith>,
    }
}

recursa::ast_node! {
    /// `[WITH] NumericOnly` — the value portion of `RESTART`.
    #[derive(Debug)]
    #[meta(docs = "sql-altersequence: restart")]
    pub struct RestartWith {
        #[prefix(optional(WITH))]
        pub value: NumericOnly,
    }
}

recursa::ast_node! {
    /// `DROP CONSTRAINT IF EXISTS name [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DROP CONSTRAINT")]
    pub struct DropConstraintIfExistsCmd {
        #[prefix(DROP CONSTRAINT)]
        pub if_exists: IfExists,
        pub name: crate::tokens::ColId,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `DROP CONSTRAINT name [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DROP CONSTRAINT")]
    pub struct DropConstraintCmd {
        #[prefix(DROP CONSTRAINT)]
        pub name: crate::tokens::ColId,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `DROP [COLUMN] IF EXISTS colname [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DROP [ COLUMN ]")]
    pub struct DropColumnIfExistsCmd {
        #[prefix(DROP optional(COLUMN))]
        pub if_exists: IfExists,
        pub name: crate::tokens::ColId,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `DROP [COLUMN] colname [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DROP [ COLUMN ]")]
    pub struct DropColumnCmd {
        #[prefix(DROP optional(COLUMN))]
        pub name: crate::tokens::ColId,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `ENABLE TRIGGER { name | ALL | USER }`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DISABLE/ENABLE [ REPLICA | ALWAYS ] TRIGGER")]
    pub struct EnableTriggerCmd {
        #[prefix(ENABLE TRIGGER)]
        pub target: TriggerOrRuleTarget,
    }
}

recursa::ast_node! {
    /// `ENABLE ALWAYS TRIGGER name`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DISABLE/ENABLE [ REPLICA | ALWAYS ] TRIGGER")]
    pub struct EnableAlwaysTriggerCmd {
        #[prefix(ENABLE ALWAYS TRIGGER)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `ENABLE REPLICA TRIGGER name`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DISABLE/ENABLE [ REPLICA | ALWAYS ] TRIGGER")]
    pub struct EnableReplicaTriggerCmd {
        #[prefix(ENABLE REPLICA TRIGGER)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `DISABLE TRIGGER { name | ALL | USER }`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DISABLE/ENABLE [ REPLICA | ALWAYS ] TRIGGER")]
    pub struct DisableTriggerCmd {
        #[prefix(DISABLE TRIGGER)]
        pub target: TriggerOrRuleTarget,
    }
}

recursa::ast_node! {
    /// `ENABLE RULE name`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DISABLE/ENABLE [ REPLICA | ALWAYS ] RULE")]
    pub struct EnableRuleCmd {
        #[prefix(ENABLE RULE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `ENABLE ALWAYS RULE name`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DISABLE/ENABLE [ REPLICA | ALWAYS ] RULE")]
    pub struct EnableAlwaysRuleCmd {
        #[prefix(ENABLE ALWAYS RULE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `ENABLE REPLICA RULE name`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DISABLE/ENABLE [ REPLICA | ALWAYS ] RULE")]
    pub struct EnableReplicaRuleCmd {
        #[prefix(ENABLE REPLICA RULE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `DISABLE RULE name`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DISABLE/ENABLE [ REPLICA | ALWAYS ] RULE")]
    pub struct DisableRuleCmd {
        #[prefix(DISABLE RULE)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// Trigger-action target on `ENABLE TRIGGER` / `DISABLE TRIGGER`:
    /// `ALL` (every trigger), `USER` (every non-internal trigger), or a named
    /// trigger.
    ///
    /// Variant ordering: keyword variants (`All` / `User`) before `Name` (ident),
    /// since `ALL` and `USER` are hard keywords that won't lex as `Ident`.
    #[derive(Debug)]
    pub enum TriggerOrRuleTarget {
        #[token(ALL)]
        All,
        #[token(USER)]
        User,
        Name(crate::tokens::ColId),
    }
}

recursa::ast_node! {
    /// `ENABLE ROW LEVEL SECURITY`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DISABLE/ENABLE ROW LEVEL SECURITY")]
    pub enum EnableRowSecurityCmd {
        #[token(ENABLE ROW LEVEL SECURITY)]
        Value,
    }
}

recursa::ast_node! {
    /// `DISABLE ROW LEVEL SECURITY`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: DISABLE/ENABLE ROW LEVEL SECURITY")]
    pub enum DisableRowSecurityCmd {
        #[token(DISABLE ROW LEVEL SECURITY)]
        Value,
    }
}

recursa::ast_node! {
    /// `FORCE ROW LEVEL SECURITY`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: NO FORCE/FORCE ROW LEVEL SECURITY")]
    pub enum ForceRowSecurityCmd {
        #[token(FORCE ROW LEVEL SECURITY)]
        Value,
    }
}

recursa::ast_node! {
    /// `NO FORCE ROW LEVEL SECURITY`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: NO FORCE/FORCE ROW LEVEL SECURITY")]
    pub enum NoForceRowSecurityCmd {
        #[token(NO FORCE ROW LEVEL SECURITY)]
        Value,
    }
}

recursa::ast_node! {
    /// `CLUSTER ON indexname`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: CLUSTER ON")]
    pub struct ClusterOnCmd {
        #[prefix(CLUSTER ON)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `SET WITHOUT CLUSTER`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET WITHOUT CLUSTER")]
    pub enum SetWithoutClusterCmd {
        #[token(SET WITHOUT CLUSTER)]
        Value,
    }
}

recursa::ast_node! {
    /// `SET WITHOUT OIDS`.
    #[derive(Debug)]
    #[meta(name = "Set Without OIDs Command", docs = "sql-altertable: SET WITHOUT OIDS")]
    pub enum SetWithoutOidsCmd {
        #[token(SET WITHOUT OIDS)]
        Value,
    }
}

recursa::ast_node! {
    /// `SET LOGGED`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET { LOGGED | UNLOGGED }")]
    pub enum SetLoggedCmd {
        #[token(SET LOGGED)]
        Value,
    }
}

recursa::ast_node! {
    /// `SET UNLOGGED`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: SET { LOGGED | UNLOGGED }")]
    pub enum SetUnloggedCmd {
        #[token(SET UNLOGGED)]
        Value,
    }
}

recursa::ast_node! {
    /// `REPLICA IDENTITY { DEFAULT | NOTHING | FULL | USING INDEX name }`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: REPLICA IDENTITY")]
    pub struct ReplicaIdentityCmd {
        #[prefix(REPLICA IDENTITY)]
        pub kind: ReplicaIdentityKind,
    }
}

recursa::ast_node! {
    /// One of `DEFAULT`, `NOTHING`, `FULL`, or `USING INDEX name`.
    ///
    /// Variant ordering: keyword-only variants (single tokens, disjoint) first;
    /// `UsingIndex` (`USING INDEX`) last — it has a unique `USING` prefix.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: REPLICA IDENTITY")]
    pub enum ReplicaIdentityKind {
        #[token(DEFAULT)]
        Default,
        #[token(NOTHING)]
        Nothing,
        #[token(FULL)]
        Full,
        UsingIndex(ReplicaIdentityUsingIndex),
    }
}

recursa::ast_node! {
    /// `USING INDEX name` — the index-backed REPLICA IDENTITY.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: USING INDEX index_name")]
    pub struct ReplicaIdentityUsingIndex {
        #[prefix(USING INDEX)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `INHERIT parent`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: INHERIT parent_table")]
    pub struct InheritCmd {
        #[prefix(INHERIT)]
        pub parent: QualifiedName,
    }
}

recursa::ast_node! {
    /// `NO INHERIT parent`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: NO INHERIT parent_table")]
    pub struct NoInheritCmd {
        #[prefix(NO INHERIT)]
        pub parent: QualifiedName,
    }
}

recursa::ast_node! {
    /// `OF type_name`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: OF type_name")]
    pub struct OfCmd {
        #[prefix(OF)]
        pub type_name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// `NOT OF` — drop the typed-table relationship.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: NOT OF")]
    pub enum NotOfCmd {
        #[token(NOT OF)]
        Value,
    }
}

recursa::ast_node! {
    /// `VALIDATE CONSTRAINT name`.
    #[derive(Debug)]
    #[meta(docs = "sql-altertable: VALIDATE CONSTRAINT")]
    pub struct ValidateConstraintCmd {
        #[prefix(VALIDATE CONSTRAINT)]
        pub name: crate::tokens::ColId,
    }
}
