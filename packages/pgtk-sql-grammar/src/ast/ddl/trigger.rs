//! TRIGGER DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// `BEFORE | AFTER | INSTEAD OF` — Postgres' `TriggerActionTime`.
    ///
    /// Variant ordering: multi-word `InsteadOf` first so the longer match wins
    /// when `INSTEAD` is followed by `OF`.
    #[derive(Debug)]
    #[meta(docs = "sql-createtrigger: BEFORE")]
    pub enum TriggerActionTime {
        #[token(INSTEAD OF)]
        InsteadOf,
        #[token(BEFORE)]
        Before,
        #[token(AFTER)]
        After,
    }
}

recursa::ast_node! {
    /// `UPDATE OF col[, col …]` — column list following an UPDATE trigger event.
    #[derive(Debug)]
    #[prefix(OF)]
    pub struct TriggerUpdateOfColumns {
        #[sep(COMMA)]
        pub columns: one_or_many!(crate::tokens::ColId),
    }
}

recursa::ast_node! {
    /// `UPDATE [OF cols]` — UPDATE trigger event with optional column list.
    #[derive(Debug)]
    #[prefix(UPDATE)]
    #[meta(docs = "sql-createtrigger: event")]
    pub struct TriggerUpdateEvent {
        pub of: Option<TriggerUpdateOfColumns>,
    }
}

recursa::ast_node! {
    /// One trigger event — Postgres' `TriggerOneEvent`:
    /// `INSERT | DELETE | UPDATE [OF cols] | TRUNCATE`.
    ///
    /// The action of gram.y `TriggerEvents` rejects a list that has one event
    /// two times (`events1 & events2`), with or without a column list on
    /// `UPDATE` (REL_17_11 gram.y 5972; REL_14_24 gram.y 5418). The error is
    /// at the event that repeats.
    #[derive(Debug)]
    #[reject(
        once(Insert),
        code = "42601",
        message = "duplicate trigger events specified",
        cite = "REL_17_11 gram.y 5972, TriggerEvents",
    )]
    #[reject(
        once(Delete),
        code = "42601",
        message = "duplicate trigger events specified",
        cite = "REL_17_11 gram.y 5972, TriggerEvents",
    )]
    #[reject(
        once(Update),
        code = "42601",
        message = "duplicate trigger events specified",
        cite = "REL_17_11 gram.y 5972, TriggerEvents",
    )]
    #[reject(
        once(Truncate),
        code = "42601",
        message = "duplicate trigger events specified",
        cite = "REL_17_11 gram.y 5972, TriggerEvents",
    )]
    #[meta(docs = "sql-createtrigger: event")]
    pub enum TriggerOneEvent {
        #[token(INSERT)]
        Insert,
        #[token(DELETE)]
        Delete,
        Update(TriggerUpdateEvent),
        #[token(TRUNCATE)]
        Truncate,
    }
}

recursa::ast_node! {
    /// One or more trigger events separated by `OR`.
    ///
    /// The wrapper owns the separator policy for the list as a whole. Keeping the
    /// repeated field directly on each statement can make generated formatting
    /// concatenate a unit event and its following separator (for example,
    /// `INSERTOR`).
    #[derive(Debug)]
    #[meta(docs = "sql-createtrigger: event")]
    pub struct TriggerEventList {
        #[sep(OR)]
        pub events: one_or_many!(TriggerOneEvent),
    }
}

recursa::ast_node! {
    /// `ROW | STATEMENT` — granularity selector after `FOR [EACH]`.
    #[derive(Debug)]
    pub enum TriggerForType {
        #[token(ROW)]
        Row,
        #[token(STATEMENT)]
        Statement,
    }
}

recursa::ast_node! {
    /// `FOR [EACH] {ROW | STATEMENT}` — Postgres' `TriggerForSpec`. When omitted
    /// PG defaults to `STATEMENT`, but we preserve absence in the AST so the
    /// formatter round-trips source verbatim.
    #[derive(Debug)]
    #[meta(docs = "sql-createtrigger: FOR EACH ROW")]
    pub struct TriggerForSpec {
        #[prefix(FOR optional(EACH))]
        pub kind: TriggerForType,
    }
}

recursa::ast_node! {
    /// `WHEN (expr)` — Postgres' `TriggerWhen` clause.
    #[derive(Debug)]
    #[meta(docs = "sql-createtrigger: condition")]
    pub struct TriggerWhenClause {
        #[prefix(WHEN LPAREN)]
        #[suffix(RPAREN)]
        pub expr: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `NEW | OLD` — Postgres' `TransitionOldOrNew`.
    #[derive(Debug)]
    pub enum TransitionOldOrNew {
        #[token(OLD)]
        Old,
        #[token(NEW)]
        New,
    }
}

recursa::ast_node! {
    /// `ROW | TABLE` — Postgres' `TransitionRowOrTable`. ROW is permitted by
    /// gram.y though semantically only TABLE makes sense for transition tables.
    #[derive(Debug)]
    pub enum TransitionRowOrTable {
        #[token(TABLE)]
        Table,
        #[token(ROW)]
        Row,
    }
}

recursa::ast_node! {
    /// A single `REFERENCING` transition: `{OLD|NEW} {TABLE|ROW} [AS] name`.
    #[derive(Debug)]
    #[meta(docs = "sql-createtrigger: OLD TABLE; sql-createtrigger: transition_relation_name")]
    pub struct TriggerTransition {
        pub old_or_new: TransitionOldOrNew,
        pub row_or_table: TransitionRowOrTable,
        #[prefix(optional(AS))]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `REFERENCING transition+` — one or more transition-table clauses.
    #[derive(Debug)]
    #[prefix(REFERENCING)]
    #[meta(docs = "sql-createtrigger: REFERENCING")]
    pub struct TriggerReferencing {
        pub transitions: one_or_many!(TriggerTransition),
    }
}

recursa::ast_node! {
    /// `FUNCTION | PROCEDURE` — Postgres' `FUNCTION_or_PROCEDURE`.
    #[derive(Debug)]
    pub enum FunctionOrProcedure {
        #[token(FUNCTION)]
        Function,
        #[token(PROCEDURE)]
        Procedure,
    }
}

recursa::ast_node! {
    /// A single trigger function argument — Postgres' `TriggerFuncArg`:
    /// integer, numeric, string, or ColLabel (identifier-or-keyword) literal.
    ///
    /// Variant ordering: numeric forms before integer (NumericLit longest-match
    /// wins on `.` / `e`); literal `StringLit` before identifier `AliasName`.
    #[derive(Debug)]
    pub enum TriggerFuncArg {
        Numeric(literal::NumericLit),
        Integer(literal::IntegerLit),
        String(crate::ast::shared::expr::Sconst),
        Ident(literal::AliasName),
    }
}

recursa::ast_node! {
    /// `(arg, …)` argument list passed to the trigger's EXECUTE FUNCTION/PROCEDURE.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[meta(name = "Trigger Execute Arguments")]
    pub struct TriggerExecArgs {
        pub args: Option<TriggerFuncArgList>,
    }
}

recursa::ast_node! {
    /// The arguments of a [`TriggerExecArgs`]. gram.y `TriggerFuncArgs` is a
    /// list that can start empty, so `(, 1)` is a list of one.
    #[derive(Debug)]
    #[meta(docs = "sql-createtrigger: arguments")]
    pub struct TriggerFuncArgList {
        #[presence(COMMA)]
        pub leading_comma: bool,
        #[sep(COMMA)]
        pub items: one_or_many!(TriggerFuncArg),
    }
}

impl<'input> TriggerExecArgs<'input> {
    /// The arguments.
    pub fn items(&self) -> &[TriggerFuncArg<'input>] {
        self.args.as_ref().map_or(&[], |list| &list.items)
    }
}

recursa::ast_node! {
    /// `EXECUTE {FUNCTION | PROCEDURE} func_name(args)` — Postgres' trigger
    /// action clause.
    #[derive(Debug)]
    #[meta(docs = "sql-createtrigger: function_name")]
    pub struct TriggerExecuteClause {
        #[prefix(EXECUTE)]
        pub kind: FunctionOrProcedure,
        /// gram.y `func_name`.
        pub func_name: crate::ast::shared::expr::FuncCallName,
        pub args: TriggerExecArgs,
    }
}

recursa::ast_node! {
    /// `CREATE [OR REPLACE] TRIGGER name {BEFORE|AFTER|INSTEAD OF} events ON
    /// qualified_name [REFERENCING …] [FOR [EACH] {ROW|STATEMENT}] [WHEN (expr)]
    /// EXECUTE {FUNCTION|PROCEDURE} func_name(args)` — Postgres' `CreateTrigStmt`
    /// (non-constraint form).
    #[derive(Debug)]
    #[meta(description = "Define a new trigger.", docs = "sql-createtrigger")]
    pub struct CreateTriggerStmt {
        #[prefix(CREATE)]
        #[suffix(TRIGGER)]
        #[presence(OR REPLACE)]
        pub or_replace: bool,
        pub name: crate::tokens::ColId,
        pub timing: TriggerActionTime,
        pub events: TriggerEventList,
        #[prefix(ON)]
        pub table: QualifiedName,
        pub referencing: Option<TriggerReferencing>,
        pub for_spec: Option<TriggerForSpec>,
        pub when_clause: Option<TriggerWhenClause>,
        pub execute_clause: TriggerExecuteClause,
    }
}

recursa::ast_node! {
    /// `[NO] DEPENDS ON EXTENSION name` — Postgres' `AlterObjectDependsStmt`
    /// action shared by ALTER TRIGGER / ALTER MATERIALIZED VIEW / ALTER INDEX
    /// (and several others). The optional `NO` toggles whether the extension
    /// dependency is added (`DEPENDS ...`) or removed (`NO DEPENDS ...`).
    #[derive(Debug)]
    #[meta(docs = "sql-alterfunction: DEPENDS ON EXTENSION extension_name")]
    pub struct DependsOnExtension {
        #[suffix(DEPENDS ON EXTENSION)]
        #[presence(NO)]
        pub no: bool,
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// One action on `ALTER TRIGGER name ON qualified_name action` — Postgres'
    /// `RenameStmt` and `AlterObjectDependsStmt` branches for triggers.
    ///
    /// Variant ordering: variants begin with distinct leading keywords
    /// (`RENAME` / `NO` / `DEPENDS`), so order is for clarity only.
    #[derive(Debug)]
    pub enum AlterTriggerAction {
        Rename(RenameTo),
        Depends(DependsOnExtension),
    }
}

recursa::ast_node! {
    /// `ALTER TRIGGER name ON qualified_name { RENAME TO new |
    /// [NO] DEPENDS ON EXTENSION name }` — Postgres' `RenameStmt` and
    /// `AlterObjectDependsStmt` branches for triggers. There is no OWNER /
    /// SET SCHEMA / ENABLE branch on triggers in gram.y.
    #[derive(Debug)]
    #[meta(description = "Change the definition of a trigger.", docs = "sql-altertrigger")]
    pub struct AlterTriggerStmt {
        #[prefix(ALTER TRIGGER)]
        pub name: crate::tokens::ColId,
        #[prefix(ON)]
        pub table: QualifiedName,
        pub action: AlterTriggerAction,
    }
}

recursa::ast_node! {
    /// `FROM qualified_name` — Postgres' `OptConstrFromTable` (the referenced
    /// table on a constraint trigger).
    #[derive(Debug)]
    #[meta(docs = "sql-createtrigger: referenced_table_name")]
    pub struct ConstrFromTable {
        #[prefix(FROM)]
        pub table: QualifiedName,
    }
}

recursa::ast_node! {
    /// One attribute of a CONSTRAINT TRIGGER: the part of gram.y
    /// `ConstraintAttributeSpec` that the raw parser accepts in the
    /// constraint arm of `CreateTrigStmt`.
    ///
    /// The grammar parses the full `ConstraintAttributeElem` list here, and
    /// the actions reject the other attributes. Each one is a refused variant,
    /// so that the error is PostgreSQL's. `processCASbits` gets no `not_valid` and no `no_inherit` pointer,
    /// so it rejects `NOT VALID` and `NO INHERIT` in every version (REL_17_11
    /// gram.y 5947-5949 and 19318-19342; REL_18_6 gram.y 6062-6064 and
    /// 19487-19511). In 18 it also gets no `is_enforced` pointer, so it
    /// rejects `ENFORCED` and `NOT ENFORCED` (REL_18_6 gram.y 19513-19546). In
    /// 19 the action rejects `NOT VALID`, `NO INHERIT` and `NOT ENFORCED`
    /// itself, and passes a dummy `is_enforced`, so `ENFORCED` is accepted
    /// (b73d13c gram.y 6128-6145 and 6164-6166).
    ///
    /// `ConstraintAttributeSpec`'s action also rejects conflicts among the
    /// deferrability entries: `NOT DEFERRABLE` beside `INITIALLY DEFERRED`,
    /// and (the generic conflict) `NOT DEFERRABLE` beside `DEFERRABLE` or
    /// `INITIALLY IMMEDIATE` beside `INITIALLY DEFERRED` (REL_14_24 gram.y
    /// 5559/5566; REL_17_11 gram.y 6114/6121; REL_18_6 gram.y 6229/6237). The
    /// `ENFORCED` conflict does not apply: from 19 only `ENFORCED` reaches
    /// this list.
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
    #[config_attr(before = pg19, reject(
        variant(NotValid),
        code = "0A000",
        message = "TRIGGER constraints cannot be marked NOT VALID",
        cite = "REL_14_24 gram.y 5393 and 17132; REL_17_11 gram.y 5947 and 19280, processCASbits",
    ))]
    #[config_attr(since = pg19, reject(
        variant(NotValid),
        code = "0A000",
        message = "constraint triggers cannot be marked NOT VALID",
        cite = "REL_19_0 gram.y 6128, CreateTrigStmt",
    ))]
    #[config_attr(before = pg19, reject(
        variant(NoInherit),
        code = "0A000",
        message = "TRIGGER constraints cannot be marked NO INHERIT",
        cite = "REL_14_24 gram.y 5393 and 17132; REL_17_11 gram.y 5947 and 19280, processCASbits",
    ))]
    #[config_attr(since = pg19, reject(
        variant(NoInherit),
        code = "0A000",
        message = "constraint triggers cannot be marked NO INHERIT",
        cite = "REL_19_0 gram.y 6128, CreateTrigStmt",
    ))]
    #[config_attr(since = pg18, before = pg19, reject(
        variant(NotEnforced),
        code = "0A000",
        message = "TRIGGER constraints cannot be marked NOT ENFORCED",
        cite = "REL_18_6 gram.y 6062 and 19447, processCASbits",
    ))]
    #[config_attr(since = pg18, before = pg19, reject(
        variant(RefusedEnforced),
        code = "0A000",
        message = "TRIGGER constraints cannot be marked ENFORCED",
        cite = "REL_18_6 gram.y 6062 and 19447, processCASbits",
    ))]
    #[config_attr(since = pg19, reject(
        variant(NotEnforced),
        code = "0A000",
        message = "constraint triggers cannot be marked NOT ENFORCED",
        cite = "REL_19_0 gram.y 6140, CreateTrigStmt",
    ))]
    pub enum ConstraintTriggerAttr {
        /// Refused: see the declared rejections of this enum.
        #[token(NOT VALID)]
        NotValid,
        /// Refused, as `NOT VALID`.
        #[token(NO INHERIT)]
        NoInherit,
        /// Refused. The word is a keyword only from 18.
        #[cfg(feature = "since-pg18")]
        #[token(NOT ENFORCED)]
        NotEnforced,
        /// `ENFORCED` in 18, which `processCASbits` refuses.
        #[config(since = pg18, before = pg19)]
        #[token(ENFORCED)]
        RefusedEnforced,
        #[token(NOT DEFERRABLE)]
        NotDeferrable,
        #[token(INITIALLY IMMEDIATE)]
        InitiallyImmediate,
        #[token(INITIALLY DEFERRED)]
        InitiallyDeferred,
        #[token(DEFERRABLE)]
        Deferrable,
        /// Added in 19: `CREATE CONSTRAINT TRIGGER ... ENFORCED` is accepted
        /// and has no effect (docs/research/postgres-14-19-sql-syntax-changes.md,
        /// PostgreSQL 19, "Changes to existing statements"; commit
        /// 87251e11496; b73d13c gram.y 6126 and 6164-6166).
        #[config(since = pg19)]
        #[token(ENFORCED)]
        Enforced,
    }
}

recursa::ast_node! {
    /// `CREATE CONSTRAINT TRIGGER name AFTER events ON table
    /// [FROM ref_table] ConstraintAttributeSpec FOR EACH ROW [WHEN (expr)]
    /// EXECUTE {FUNCTION|PROCEDURE} func_name(args)` — Postgres'
    /// `CreateTrigStmt` (constraint form).
    ///
    /// The rule reads `CREATE opt_or_replace CONSTRAINT TRIGGER`, but its
    /// action stops on `OR REPLACE` ("CREATE OR REPLACE CONSTRAINT TRIGGER is
    /// not supported"), so the raw parser rejects the form in every target
    /// version (REL_14_24 gram.y `CreateTrigStmt`; b73d13c gram.y 6096). Only
    /// the plain-trigger arm, [`CreateTriggerStmt`], keeps `OR REPLACE`.
    #[derive(Debug)]
    #[meta(description = "Define a new constraint trigger.", docs = "sql-createtrigger")]
    pub struct CreateConstraintTriggerStmt {
        #[prefix(CREATE CONSTRAINT TRIGGER)]
        #[suffix(AFTER)]
        pub name: crate::tokens::ColId,
        pub events: TriggerEventList,
        #[prefix(ON)]
        pub table: QualifiedName,
        pub from_table: Option<ConstrFromTable>,
        pub constraint_attrs: zero_or_many!(ConstraintTriggerAttr),
        pub for_each_row: ForEachRow,
        pub when_clause: Option<TriggerWhenClause>,
        pub execute_clause: TriggerExecuteClause,
    }
}

recursa::ast_node! {
    /// Mandatory row-level marker on a constraint trigger.
    #[derive(Debug)]
    pub enum ForEachRow {
        #[token(FOR EACH ROW)]
        Value,
    }
}

recursa::ast_node! {
    /// `DROP TRIGGER [IF EXISTS] name ON table [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP TRIGGER)]
    #[meta(description = "Remove a trigger.", docs = "sql-droptrigger")]
    pub struct DropTriggerStmt {
        pub if_exists: Option<IfExists>,
        pub name: crate::tokens::ColId,
        #[prefix(ON)]
        pub table: crate::ast::shared::names::AnyName,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// One or more event-trigger filter values enclosed in parentheses.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct EventTriggerValueList {
        #[sep(COMMA)]
        pub values: one_or_many!(crate::ast::shared::expr::Sconst),
    }
}

recursa::ast_node! {
    /// A single `event_trigger_when_item`: `tag IN ('a', 'b', …)`. The
    /// filter-tag name is a `ColId` (identifier or unreserved keyword); the
    /// values are `Sconst` (single-quoted strings).
    #[derive(Debug)]
    #[meta(docs = "sql-createeventtrigger: filter_variable; sql-createeventtrigger: filter_value")]
    pub struct EventTriggerWhenItem {
        #[suffix(IN)]
        pub tag: crate::tokens::ColId,
        pub values: EventTriggerValueList,
    }
}

recursa::ast_node! {
    /// `WHEN item AND item AND …` — Postgres' `event_trigger_when_list`.
    #[derive(Debug)]
    #[prefix(WHEN)]
    pub struct EventTriggerWhenClause {
        #[sep(AND)]
        pub items: one_or_many!(EventTriggerWhenItem),
    }
}

recursa::ast_node! {
    /// `CREATE EVENT TRIGGER name ON event_name [WHEN filters]
    /// EXECUTE {FUNCTION|PROCEDURE} func_name()` — Postgres' `CreateEventTrigStmt`.
    #[derive(Debug)]
    #[meta(description = "Define a new event trigger.", docs = "sql-createeventtrigger")]
    pub struct CreateEventTriggerStmt {
        #[prefix(CREATE EVENT TRIGGER)]
        pub name: crate::tokens::ColId,
        #[prefix(ON)]
        /// The event name (e.g. `sql_drop`, `ddl_command_start`) is a `ColLabel`
        /// in gram.y — any identifier-or-keyword.
        pub event_name: literal::AliasName,
        pub when_filters: Option<EventTriggerWhenClause>,
        #[prefix(EXECUTE)]
        pub kind: FunctionOrProcedure,
        /// gram.y `func_name '(' ')'` (REL_17_11 gram.y 6147): an event
        /// trigger function takes no arguments, so the parentheses are
        /// always empty (issue #54).
        #[suffix(LPAREN RPAREN)]
        pub func_name: crate::ast::shared::expr::FuncCallName,
    }
}

recursa::ast_node! {
    /// `DROP EVENT TRIGGER [IF EXISTS] name [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP EVENT TRIGGER)]
    #[meta(description = "Remove an event trigger.", docs = "sql-dropeventtrigger")]
    pub struct DropEventTriggerStmt {
        pub if_exists: Option<IfExists>,
        pub names: crate::ast::shared::names::ColIdList,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// `enable_trigger` — Postgres' four-way enable/disable toggle on an event
    /// trigger (and on regular triggers in ALTER TABLE).
    ///
    /// Variant ordering: the two-token `ENABLE REPLICA` / `ENABLE ALWAYS` forms
    /// come before bare `ENABLE` so longest-match-wins picks the longer spelling
    /// first. `DISABLE` is keyword-disjoint, so its position is for clarity only.
    #[derive(Debug)]
    #[meta(docs = "sql-altereventtrigger: DISABLE/ENABLE")]
    pub enum EnableTrigger {
        #[token(ENABLE REPLICA)]
        EnableReplica,
        #[token(ENABLE ALWAYS)]
        EnableAlways,
        #[token(ENABLE)]
        Enable,
        #[token(DISABLE)]
        Disable,
    }
}

recursa::ast_node! {
    /// One action on `ALTER EVENT TRIGGER name action` — Postgres'
    /// `AlterEventTrigStmt` (`enable_trigger`) plus the event-trigger branches
    /// of `RenameStmt` and `AlterOwnerStmt`.
    ///
    /// Variant ordering: variants begin with distinct leading keywords
    /// (`ENABLE`/`DISABLE`/`RENAME`/`OWNER`), so order is for clarity only.
    #[derive(Debug)]
    pub enum AlterEventTriggerAction {
        Enable(EnableTrigger),
        Rename(RenameTo),
        Owner(OwnerTo),
    }
}

recursa::ast_node! {
    /// `ALTER EVENT TRIGGER name action` — Postgres' `AlterEventTrigStmt` plus
    /// the event-trigger branches of `RenameStmt` / `AlterOwnerStmt`.
    #[derive(Debug)]
    #[meta(description = "Change the definition of an event trigger.", docs = "sql-altereventtrigger")]
    pub struct AlterEventTriggerStmt {
        #[prefix(ALTER EVENT TRIGGER)]
        pub name: crate::tokens::ColId,
        pub action: AlterEventTriggerAction,
    }
}
