/// CREATE FUNCTION / DROP FUNCTION statement AST.
use crate::ast::shared::expr::{CastType, Expr};
use crate::tokens::literal;
// ---------------------------------------------------------------------------
// Additional imports for the ALTER/DROP types appended to this file as part
// of the DDL physical-extraction migration. Glob imports keep cross-batch
// type references resolvable regardless of migration order; a polish pass
// will tighten these once the migration completes.
use crate::ast::ddl::trigger::DependsOnExtension;
#[allow(unused_imports)]
use crate::ast::shared::expr::*;
#[allow(unused_imports)]
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
// ---------------------------------------------------------------------------

recursa::ast_node! {
    /// SETOF type: `SETOF typename`
    #[derive(Debug)]
    pub struct SetofReturn {
        #[prefix(SETOF)]
        pub type_name: CastType,
    }
}

recursa::ast_node! {
    /// Function return type: `SETOF type` or plain `type`.
    #[derive(Debug)]
    pub enum ReturnType {
        Setof(SetofReturn),
        Plain(CastType),
    }
}

recursa::ast_node! {
    /// LANGUAGE clause: `LANGUAGE name` or `LANGUAGE 'name'`. Postgres accepts
    /// the language name as an identifier or as a single-quoted string literal:
    /// gram.y `NonReservedWord_or_Sconst`.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: lang_name")]
    pub enum LanguageName {
        Ident(crate::tokens::NonReservedWord),
        String(Sconst),
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: lang_name")]
    pub struct LanguageOption {
        #[prefix(LANGUAGE)]
        pub name: LanguageName,
    }
}

recursa::ast_node! {
    /// Full function body — `AS body [, symbol]`, gram.y's `func_as: Sconst |
    /// Sconst ',' Sconst`. The second comma-separated form is used for
    /// C-language functions where the first part names the shared object file
    /// and the second names the exported C symbol.
    ///
    /// psql's `AS :'regresslib'` is not a form of this: psql substitutes the
    /// variable before the server lexes, so what reaches gram.y is an ordinary
    /// `Sconst`. Render such a script through the `pgtk-psql` crate first.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: definition; sql-createfunction: obj_file, link_symbol")]
    pub struct FuncBody {
        pub obj_file: Sconst,
        #[prefix(COMMA)]
        pub symbol: Option<Sconst>,
    }
}

recursa::ast_node! {
    /// Function return type name, including both ordinary cast types and the
    /// PostgreSQL-specific `qualified%TYPE` reference form.
    #[derive(Debug)]
    pub struct FuncReturnTypeName {
        pub value: FunctionType,
    }
}

recursa::ast_node! {
    /// A single column in `RETURNS TABLE(col type, ...)`: `name type`.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: column_name; sql-createfunction: column_type")]
    pub struct TableColumn {
        /// gram.y `table_func_column: param_name func_type`, and
        /// `param_name` is a `type_function_name`, which takes
        /// `current_schema`.
        pub name: crate::tokens::type_function_name,
        pub type_name: FuncArgType,
    }
}

recursa::ast_node! {
    /// `TABLE(col type, ...)` — tabular function return type.
    #[derive(Debug)]
    #[prefix(TABLE LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "xfunc-sql-functions-returning-table")]
    pub struct FuncReturnsTable {
        #[sep(COMMA)]
        pub columns: one_or_many!(TableColumn),
    }
}

recursa::ast_node! {
    /// Function return type: TABLE(...), SETOF type, or plain type.
    ///
    /// `Table` before `Setof` and `Plain` — `TABLE` is a keyword that won't
    /// match as an identifier-based type.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: rettype")]
    pub enum FuncReturnType {
        Table(FuncReturnsTable),
        Setof(FuncSetofReturn),
        Plain(FuncReturnTypeName),
    }
}

recursa::ast_node! {
    /// SETOF type for function returns.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: rettype")]
    pub struct FuncSetofReturn {
        #[prefix(SETOF)]
        pub type_name: FuncReturnTypeName,
    }
}

// --- Function parameters ---

recursa::ast_node! {
    /// An argument mode that takes a value in: `IN | VARIADIC`.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: argmode")]
    pub enum InputArgMode {
        #[token(IN)]
        In,
        #[token(VARIADIC)]
        Variadic,
    }
}

recursa::ast_node! {
    /// An argument mode that gives a value back: `OUT | INOUT | IN OUT`.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: argmode")]
    pub enum OutputArgMode {
        #[token(INOUT)]
        Inout,
        /// gram.y `arg_class: IN_P OUT_P`, another spelling of `INOUT`.
        #[token(IN OUT)]
        InOut,
        #[token(OUT)]
        Out,
    }
}

recursa::ast_node! {
    /// The keyword-spelled arms of gram.y `SimpleTypename` (REL_17_11
    /// 14339-14368). Identifier-spelled type names are factored separately so
    /// their shared qualified prefix can be parsed once. `json` is
    /// [`FunctionJsonType`] from 17.
    #[derive(Debug)]
    pub enum FunctionBuiltinTypeHead {
        Numeric(NumericType),
        Bit(BitType),
        Character(CharacterType),
        DateTime(DateTimeCastType),
        Interval(IntervalCastType),
    }
}

recursa::ast_node! {
    /// A keyword-spelled type with the array forms of gram.y `Typename`.
    #[derive(Debug)]
    pub struct FunctionBuiltinType {
        pub head: FunctionBuiltinTypeHead,
        pub array: Option<TypeArray>,
    }
}

recursa::ast_node! {
    /// One dotted attribute in an identifier-spelled function type.
    #[derive(Debug)]
    pub struct FunctionTypeNamePart {
        #[prefix(DOT)]
        pub name: literal::AliasName,
    }
}

recursa::ast_node! {
    /// Shared qualified-name prefix of a cast type and `%TYPE` reference.
    #[derive(Debug)]
    pub struct FunctionTypeName {
        pub first: crate::tokens::type_function_name,
        pub rest: zero_or_many!(FunctionTypeNamePart),
    }
}

recursa::ast_node! {
    /// `%TYPE` suffix on a function type reference.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: argtype")]
    pub enum FunctionPctTypeSuffix {
        #[token(PERCENT TYPE)]
        Value,
    }
}

recursa::ast_node! {
    /// The suffix following a shared identifier-spelled type name.
    #[derive(Debug)]
    pub enum FunctionIdentifierTypeSuffix {
        Pct(FunctionPctTypeSuffix),
        Cast(FunctionGenericTypeTail),
    }
}

recursa::ast_node! {
    /// gram.y `GenericType: type_function_name [attrs] opt_type_modifiers` with
    /// `Typename`'s `opt_array_bounds` / `ARRAY` forms: an identifier-spelled
    /// type takes type modifiers and array bounds only. The datetime, interval
    /// and `VARYING` tails belong to the keyword-spelled types; on a generic
    /// type they made `f(mytype year)` ambiguous between a type with an
    /// interval qualifier and a parameter named `mytype` of type `year`.
    #[derive(Debug)]
    pub struct FunctionGenericTypeTail {
        pub precision: Option<TypePrecision>,
        pub array: Option<TypeArray>,
    }
}

recursa::ast_node! {
    /// Identifier-spelled cast type or `qualified%TYPE` reference.
    #[derive(Debug)]
    pub struct FunctionIdentifierType {
        pub first: crate::tokens::type_function_name,
        pub rest: FunctionIdentifierTypeRest,
    }
}

recursa::ast_node! {
    /// What follows the first name of a [`FunctionIdentifierType`]. gram.y
    /// `func_type: type_function_name attrs '%' TYPE_P` (REL_17_11 8489)
    /// has `attrs`, which is one or more `'.' attr_name`, so `%TYPE` follows
    /// only a dotted name: `f(a%TYPE)` is a syntax error (issue #51).
    #[derive(Debug)]
    pub enum FunctionIdentifierTypeRest {
        Qualified(FunctionQualifiedType),
        Plain(FunctionGenericTypeTail),
    }
}

recursa::ast_node! {
    /// The dotted parts after the first name, then `%TYPE` or the generic
    /// type tail.
    #[derive(Debug)]
    pub struct FunctionQualifiedType {
        pub parts: one_or_many!(FunctionTypeNamePart),
        pub suffix: FunctionIdentifierTypeSuffix,
    }
}

// Added in 17: `JsonType` (research, PostgreSQL 17, "Keywords"; REL_17_11
// gram.y 14744). In 16, `json` is unreserved and is an identifier-spelled type
// name.
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// gram.y `SimpleTypename: JsonType`, with the array suffixes of
    /// `Typename`. `json` is a `COL_NAME` keyword, so it is excluded from
    /// `type_function_name` and reaches a type only through `JsonType`, which
    /// takes no type modifiers: `f(json(1))` is a syntax error.
    #[derive(Debug)]
    #[prefix(JSON)]
    #[meta(since = "pg14")]
    pub struct FunctionJsonType {
        pub array: Option<TypeArray>,
    }
}

recursa::ast_node! {
    /// A function type with the qualified identifier prefix factored before the
    /// `%TYPE` versus cast-suffix decision.
    #[derive(Debug)]
    pub enum FunctionType {
        Builtin(FunctionBuiltinType),
        // From 17: see `FunctionJsonType`. Every version has the type, so the
        // gate only moves the word and records no version (see
        // `CastTypeHead::Json`).
        #[cfg(feature = "since-pg17")]
        Json(FunctionJsonType),
        Identifier(FunctionIdentifierType),
    }
}

recursa::ast_node! {
    /// gram.y `func_type`: the type of a function parameter, and of a
    /// [`DefArg`](crate::ast::ddl::role::DefArg).
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: argtype")]
    pub struct FuncArgType {
        /// `SETOF`. PostgreSQL refuses it on a parameter when it executes the
        /// statement, not when it parses it.
        #[presence(SETOF)]
        pub setof: bool,
        pub value: FunctionType,
    }
}

recursa::ast_node! {
    /// `[mode] name type`: an input argument with the mode first.
    #[derive(Debug)]
    pub struct InputNamedArg {
        pub mode: Option<InputArgMode>,
        pub name: crate::tokens::type_function_name,
        pub type_name: FuncArgType,
    }
}

recursa::ast_node! {
    /// `name mode type`: an input argument with the mode after the name.
    #[derive(Debug)]
    pub struct InputNameModeArg {
        pub name: crate::tokens::type_function_name,
        pub mode: InputArgMode,
        pub type_name: FuncArgType,
    }
}

recursa::ast_node! {
    /// `[mode] type`: an input argument with no name.
    #[derive(Debug)]
    pub struct InputUnnamedArg {
        pub mode: Option<InputArgMode>,
        pub type_name: FuncArgType,
    }
}

recursa::ast_node! {
    /// gram.y `func_arg` with no `OUT` or `INOUT` mode.
    #[derive(Debug)]
    pub enum InputArg {
        /// `param_name arg_class func_type`.
        NameMode(InputNameModeArg),
        /// `[arg_class] param_name func_type`.
        Named(InputNamedArg),
        /// `[arg_class] func_type`.
        Unnamed(InputUnnamedArg),
    }
}

recursa::ast_node! {
    /// An input argument and its default value.
    #[derive(Debug)]
    pub struct InputParam {
        pub arg: InputArg,
        pub default: Option<ParamDefault>,
    }
}

recursa::ast_node! {
    /// `mode name type`: an output argument with the mode first.
    #[derive(Debug)]
    pub struct OutputNamedArg {
        pub mode: OutputArgMode,
        pub name: crate::tokens::type_function_name,
        pub type_name: FuncArgType,
    }
}

recursa::ast_node! {
    /// `name mode type`: an output argument with the mode after the name.
    #[derive(Debug)]
    pub struct OutputNameModeArg {
        pub name: crate::tokens::type_function_name,
        pub mode: OutputArgMode,
        pub type_name: FuncArgType,
    }
}

recursa::ast_node! {
    /// `mode type`: an output argument with no name.
    #[derive(Debug)]
    pub struct OutputUnnamedArg {
        pub mode: OutputArgMode,
        pub type_name: FuncArgType,
    }
}

recursa::ast_node! {
    /// gram.y `func_arg` with an `OUT` or `INOUT` mode.
    #[derive(Debug)]
    pub enum OutputArg {
        /// `param_name arg_class func_type`.
        NameMode(OutputNameModeArg),
        /// `arg_class param_name func_type`.
        Named(OutputNamedArg),
        /// `arg_class func_type`.
        Unnamed(OutputUnnamedArg),
    }
}

recursa::ast_node! {
    /// An output argument and its default value.
    #[derive(Debug)]
    pub struct OutputParam {
        pub arg: OutputArg,
        pub default: Option<ParamDefault>,
    }
}

recursa::ast_node! {
    /// Default value separator: `DEFAULT` or `=`.
    #[derive(Debug)]
    pub enum ParamDefaultSep {
        #[token(DEFAULT)]
        Default,
        #[token(EQ)]
        Eq,
    }
}

recursa::ast_node! {
    /// `DEFAULT expr` or `= expr` trailing default on a function parameter.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: default_expr")]
    pub struct ParamDefault {
        pub sep: ParamDefaultSep,
        pub value: Expr,
    }
}

recursa::ast_node! {
    /// gram.y `func_arg`, in any mode.
    #[derive(Debug)]
    #[meta(name = "Routine Parameter")]
    pub enum FunctionArg {
        Input(InputArg),
        Output(OutputArg),
    }
}

recursa::ast_node! {
    /// gram.y `func_arg_with_default`, in any mode.
    #[derive(Debug)]
    pub enum FuncParam {
        Input(InputParam),
        Output(OutputParam),
    }
}

// --- Function options (unordered list) ---

recursa::ast_node! {
    /// `IMMUTABLE` / `STABLE` / `VOLATILE` volatility.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: IMMUTABLE")]
    pub enum VolatilityOption {
        #[token(IMMUTABLE)]
        Immutable,
        #[token(STABLE)]
        Stable,
        #[token(VOLATILE)]
        Volatile,
    }
}

recursa::ast_node! {
    /// The word after `PARALLEL`.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: PARALLEL")]
    pub enum ParallelMode {
        #[token(SAFE)]
        Safe,
        #[token(RESTRICTED)]
        Restricted,
        #[token(UNSAFE)]
        Unsafe,
        /// Any other `ColId`, which parses and then fails when it runs.
        Other(crate::tokens::ParallelModeWord),
    }
}

recursa::ast_node! {
    /// `PARALLEL { SAFE | RESTRICTED | UNSAFE }` function option. gram.y takes
    /// any `ColId`, and `CREATE FUNCTION` refuses another word when it runs.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: PARALLEL")]
    pub struct ParallelOption {
        #[prefix(PARALLEL)]
        pub mode: ParallelMode,
    }
}

recursa::ast_node! {
    /// `STRICT` / `CALLED ON NULL INPUT` / `RETURNS NULL ON NULL INPUT`.
    ///
    /// Variant ordering: longer (multi-keyword) forms before `Strict`.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: CALLED ON NULL INPUT")]
    pub enum StrictnessOption {
        #[token(CALLED ON NULL INPUT)]
        CalledOnNullInput,
        #[allow(
            clippy::duplicated_attributes,
            reason = "NULL occurs twice in the PostgreSQL RETURNS NULL ON NULL INPUT syntax"
        )]
        #[token(RETURNS NULL ON NULL INPUT)]
        ReturnsNullOnNullInput,
        #[token(STRICT)]
        Strict,
    }
}

recursa::ast_node! {
    /// `AS body` clause.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: definition")]
    pub struct AsOption {
        #[prefix(AS)]
        pub body: FuncBody,
    }
}

recursa::ast_node! {
    /// A single function option clause.
    ///
    /// Variant ordering: multi-token options listed before single-keyword
    /// options, and `StrictnessOption` (which itself has multi-keyword variants)
    /// listed before plain `VolatilityOption`.
    #[derive(Debug)]
    pub enum FuncOption {
        Strictness(StrictnessOption),
        Volatility(VolatilityOption),
        Parallel(ParallelOption),
        // `SET set_rest_more` and `RESET reset_rest` — the
        // FunctionSetResetClause branch of common_func_opt_item.
        Set(crate::ast::session::set_reset::FunctionSetStmt),
        Reset(crate::ast::session::set_reset::ResetStmt),
        Language(LanguageOption),
        /// `SECURITY DEFINER` / `SECURITY INVOKER`.
        Security(SecurityOption),
        /// `EXTERNAL SECURITY DEFINER` / `EXTERNAL SECURITY INVOKER` — older
        /// SQL standard spelling, still accepted.
        ExternalSecurity(ExternalSecurityOption),
        /// `LEAKPROOF` / `NOT LEAKPROOF`.
        Leakproof(LeakproofOption),
        #[token(WINDOW)]
        /// `WINDOW` — declares the function as a window function.
        Window,
        /// `COST numeric`.
        Cost(CostOption),
        /// `ROWS numeric`.
        Rows(RowsOption),
        /// `SUPPORT qualified_name` — planner support function.
        Support(SupportOption),
        /// `TRANSFORM FOR TYPE typ [, ...]`.
        Transform(TransformOption),
        As(AsOption),
    }
}

recursa::ast_node! {
    /// gram.y `opt_routine_body`, the SQL-standard body that follows the option
    /// list of `CREATE FUNCTION` / `CREATE PROCEDURE`: `RETURN a_expr` or
    /// `BEGIN ATOMIC routine_body_stmt_list END`. It comes after every option,
    /// so the `RETURN` expression is never followed by an option such as
    /// `NOT LEAKPROOF`. The rules are the same from 14 (where they were added)
    /// to 19 (REL_14_24 gram.y 7942-7981, REL_17_11 gram.y 8731-8770).
    #[derive(Debug)]
    #[allow(
        clippy::large_enum_variant,
        reason = "keep the public parser AST variants inline and source-compatible"
    )]
    #[meta(docs = "sql-createfunction: sql_body")]
    pub enum RoutineBody {
        /// `RETURN expr` — SQL-standard single-expression function body.
        Return(ReturnOption),
        /// `BEGIN ATOMIC ... END`.
        BeginAtomic(BeginAtomicBody),
    }
}

recursa::ast_node! {
    /// `BEGIN_P ATOMIC routine_body_stmt_list END_P`. The list can be empty
    /// (`BEGIN ATOMIC END`), and each statement in it ends with a `;`.
    #[derive(Debug)]
    #[prefix(BEGIN ATOMIC)]
    #[suffix(END)]
    #[meta(docs = "sql-createfunction: sql_body")]
    pub struct BeginAtomicBody {
        pub statements: zero_or_many!(RoutineBodyItem),
    }
}

recursa::ast_node! {
    /// One element of gram.y `routine_body_stmt_list: routine_body_stmt_list
    /// routine_body_stmt ';'`. `stmt` can be empty, so a `;` alone is an
    /// element too; the action discards it, as `stmtmulti` does.
    #[derive(Debug)]
    pub enum RoutineBodyItem {
        #[token(SEMI)]
        Empty,
        Statement(RoutineBodyStatementItem),
    }
}

recursa::ast_node! {
    /// A `routine_body_stmt` and the `;` after it.
    #[derive(Debug)]
    pub struct RoutineBodyStatementItem {
        #[suffix(SEMI)]
        pub statement: RoutineBodyStmt,
    }
}

recursa::ast_node! {
    /// gram.y `routine_body_stmt: stmt | ReturnStmt`.
    #[derive(Debug)]
    pub enum RoutineBodyStmt {
        /// `RETURN a_expr` (gram.y `ReturnStmt`).
        Return(ReturnOption),
        /// A gram.y `stmt`.
        Statement(boxed!(RoutineBodyStatement)),
    }
}

recursa::ast_node! {
    /// gram.y `stmt`: each [`Statement`](crate::ast::Statement) except
    /// `TransactionStmtLegacy` (`BEGIN ...` and `END ...`), which only
    /// `toplevel_stmt` takes (REL_17_11 gram.y 991-998). So an `END` after a
    /// `;` in a routine body always closes the body. Like
    /// [`crate::ast::shared::expr::CExpr`], it is not an AST type: a field
    /// typed `RoutineBodyStatement` holds a `Statement`.
    #[restricts(crate::ast::Statement)]
    pub enum RoutineBodyStatement {
        Explain,
        CreateFunction,
        CreateProcedure,
        CreateTablespace,
        ImportForeignSchema,
        CreateConstraintTrigger,
        CreateTrigger,
        CreateEventTrigger,
        CreateAccessMethod,
        CreateMaterializedView,
        CreateTextSearch,
        CreateForeign,
        CreateIndex,
        CreateView,
        CreateRule,
        CreateGroup,
        CreateRole,
        CreateUserMapping,
        CreateUser,
        CreateSchema,
        CreateSequence,
        CreateType,
        CreateDomain,
        CreateAggregate,
        CreateOperatorClass,
        CreateOperatorFamily,
        CreateOperator,
        CreateCast,
        CreateTransform,
        CreateCollation,
        CreateExtension,
        CreatePolicy,
        CreateStatistics,
        CreatePublication,
        CreateSubscription,
        CreateConversion,
        CreateServer,
        CreateLanguage,
        CreateDatabase,
        CreateTable,
        DropFunction,
        DropProcedure,
        DropRoutine,
        DropTablespace,
        DropTrigger,
        DropEventTrigger,
        DropAccessMethod,
        DropMaterializedView,
        DropTextSearch,
        DropForeign,
        DropOwned,
        DropIndex,
        DropView,
        DropRule,
        DropGroup,
        DropRole,
        DropUserMapping,
        DropUser,
        DropSchema,
        DropSequence,
        DropType,
        DropDomain,
        DropAggregate,
        DropOperatorClass,
        DropOperatorFamily,
        DropOperator,
        DropCast,
        DropTransform,
        DropCollation,
        DropExtension,
        DropPolicy,
        DropStatistics,
        DropPublication,
        DropSubscription,
        DropConversion,
        DropServer,
        DropLanguage,
        DropDatabase,
        DropTable,
        AlterDefaultPrivileges,
        AlterForeign,
        AlterEventTrigger,
        AlterTrigger,
        AlterMaterializedView,
        AlterTextSearch,
        AlterLargeObject,
        AlterTablespace,
        AlterTable,
        AlterSystem,
        AlterRule,
        AlterGroup,
        AlterRole,
        AlterUserMapping,
        AlterUser,
        AlterSchema,
        AlterSequence,
        AlterType,
        AlterDomain,
        AlterAggregate,
        AlterOperatorClass,
        AlterOperatorFamily,
        AlterOperator,
        AlterCollation,
        AlterExtension,
        AlterPolicy,
        AlterStatistics,
        AlterPublication,
        AlterSubscription,
        AlterConversion,
        AlterServer,
        AlterLanguage,
        AlterDatabase,
        AlterIndex,
        AlterView,
        AlterFunction,
        AlterProcedure,
        AlterRoutine,
        Call,
        Insert,
        Update,
        #[config(since = pg15)]
        Merge,
        Delete,
        Rollback,
        Savepoint,
        Release,
        StartTransaction,
        Commit,
        Abort,
        Deallocate,
        Prepare,
        Execute,
        Grant,
        Revoke,
        SecurityLabel,
        Comment,
        Copy,
        Truncate,
        Reindex,
        Refresh,
        Cluster,
        Checkpoint,
        #[config(since = pg19)]
        Repack,
        #[config(since = pg19)]
        Wait,
        Vacuum,
        Lock,
        Notify,
        Listen,
        Unlisten,
        Discard,
        Reassign,
        Do,
        Declare,
        Fetch,
        Close,
        Move,
        SetConstraints,
        Set,
        Reset,
        Show,
        Load,
        Analyze,
        Query,
        With,
    }
}

recursa::ast_node! {
    /// `RETURN expr` option on CREATE FUNCTION (SQL-standard body form).
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: sql_body")]
    pub struct ReturnOption {
        #[prefix(RETURN)]
        pub expr: Expr,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum SecurityMode {
        #[token(DEFINER)]
        Definer,
        #[token(INVOKER)]
        Invoker,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: EXTERNAL SECURITY INVOKER")]
    pub struct SecurityOption {
        #[prefix(SECURITY)]
        pub mode: SecurityMode,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: EXTERNAL SECURITY INVOKER")]
    pub struct ExternalSecurityOption {
        #[prefix(EXTERNAL)]
        pub inner: SecurityOption,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: LEAKPROOF")]
    pub enum LeakproofOption {
        #[token(NOT LEAKPROOF)]
        NotLeakproof,
        #[token(LEAKPROOF)]
        Leakproof,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: COST execution_cost")]
    pub struct CostOption {
        /// gram.y `common_func_opt_item: COST NumericOnly`.
        #[prefix(COST)]
        pub value: crate::ast::shared::numbers::NumericOnly,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: ROWS result_rows")]
    pub struct RowsOption {
        /// gram.y `common_func_opt_item: ROWS NumericOnly`.
        #[prefix(ROWS)]
        pub value: crate::ast::shared::numbers::NumericOnly,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: SUPPORT support_function")]
    pub struct SupportOption {
        #[prefix(SUPPORT)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[prefix(TRANSFORM)]
    #[meta(docs = "sql-createfunction: TRANSFORM")]
    pub struct TransformOption {
        #[sep(COMMA)]
        pub items: one_or_many!(TransformForType),
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct TransformForType {
        #[prefix(FOR TYPE)]
        pub type_name: CastType,
    }
}

/// Extracted function body: the language name and the raw source text.
///
/// This is a convenience view assembled post-parse from the unordered
/// option list. The body text has its delimiters (`$$`, `'`) stripped.
#[derive(Debug, Clone)]
pub struct ExtractedFuncBody<'a> {
    pub lang: &'a str,
    pub body: &'a str,
}

recursa::ast_node! {
    /// Parenthesized function or procedure parameter list.
    ///
    /// The wrapper keeps the delimiters around the complete comma-separated list
    /// while dereferencing to the underlying vector for callers.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct FunctionParameters(
        #[sep(COMMA)]
        #[deref]
        pub zero_or_many!(FuncParam),
    );
}

recursa::ast_node! {
    /// The parameters of a function with no `OUT` or `INOUT` parameter.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct InputParameters(
        #[sep(COMMA)]
        #[deref]
        pub zero_or_many!(InputParam),
    );
}

recursa::ast_node! {
    /// The parameters of a function with an `OUT` or `INOUT` parameter.
    #[derive(Debug)]
    pub enum OutputParameters {
        /// The first parameter is an output parameter.
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        First(OutputParam, #[prefix_each(COMMA)] zero_or_many!(FuncParam)),
        /// Input parameters, the first output parameter, and the rest.
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        After(
            #[sep(COMMA)] one_or_many!(InputParam),
            #[prefix(COMMA)] OutputParam,
            #[prefix_each(COMMA)] zero_or_many!(FuncParam),
        ),
    }
}

recursa::ast_node! {
    /// `CREATE FUNCTION` after the name.
    ///
    /// The return type depends on the parameters: a function with an output
    /// parameter can't be `RETURNS TABLE`. The options are in here because an
    /// option can start with `RETURNS` too (`RETURNS NULL ON NULL INPUT`).
    #[derive(Debug)]
    #[refused(
        syntax(
            OutputParameters,
            #[prefix(RETURNS)] FuncReturnsTable,
            zero_or_many!(FuncOption),
            Option<RoutineBody>,
        ),
        code = "42601",
        message = "OUT and INOUT arguments aren't allowed in TABLE functions",
        cite = "gram.y REL_17_11 19129, mergeTableFuncParameters",
    )]
    pub enum FunctionDefinition {
        /// No parameter is `OUT` or `INOUT`.
        Inputs(boxed!(InputFunctionDefinition)),
        /// A parameter is `OUT` or `INOUT`.
        Outputs(boxed!(OutputFunctionDefinition)),
    }
}

recursa::ast_node! {
    /// The definition of a function with no output parameter.
    #[derive(Debug)]
    pub struct InputFunctionDefinition {
        pub args: InputParameters,
        #[prefix(RETURNS)]
        pub returns: Option<FuncReturnType>,
        pub options: zero_or_many!(FuncOption),
        /// gram.y `opt_routine_body`, after `opt_createfunc_opt_list`.
        pub body: Option<RoutineBody>,
    }
}

recursa::ast_node! {
    /// The definition of a function with an output parameter.
    #[derive(Debug)]
    pub struct OutputFunctionDefinition {
        pub args: OutputParameters,
        #[prefix(RETURNS)]
        pub returns: Option<OutputReturnType>,
        pub options: zero_or_many!(FuncOption),
        /// gram.y `opt_routine_body`, after `opt_createfunc_opt_list`.
        pub body: Option<RoutineBody>,
    }
}

recursa::ast_node! {
    /// The return type of a function with an output parameter.
    #[derive(Debug)]
    pub enum OutputReturnType {
        Setof(FuncSetofReturn),
        Plain(FuncReturnTypeName),
    }
}

recursa::ast_node! {
    /// CREATE [OR REPLACE] FUNCTION statement.
    ///
    /// Function options after the signature may appear in any order.
    #[derive(Debug)]
    #[prefix(CREATE)]
    #[meta(description = "Define a new function.", docs = "sql-createfunction")]
    pub struct CreateFunctionStmt {
        #[presence(OR REPLACE)]
        pub or_replace: bool,
        /// gram.y `func_name`: an unqualified name is a `type_function_name`,
        /// so a COL_NAME keyword such as `coalesce` (or, from 17, `json`)
        /// names a function only when qualified.
        #[prefix(FUNCTION)]
        pub name: crate::ast::shared::expr::FuncCallName,
        pub definition: FunctionDefinition,
    }
}

impl<'input> CreateFunctionStmt<'input> {
    /// The options, in the order that they were written.
    pub fn options(&self) -> &[FuncOption<'input>] {
        match &self.definition {
            FunctionDefinition::Inputs(definition) => &definition.options,
            FunctionDefinition::Outputs(definition) => &definition.options,
        }
    }

    /// Extract the function body and language from the unordered option list.
    ///
    /// Scans for `AS body` and `LANGUAGE name` options; returns `None` if
    /// either is missing (e.g. a `RETURN expr` form has no AS clause).
    pub fn func_body(&self) -> Option<ExtractedFuncBody<'_>> {
        let lang = self.options().iter().find_map(|opt| match opt {
            FuncOption::Language(l) => Some(match &l.name {
                LanguageName::Ident(id) => id.text(),
                LanguageName::String(s) => strip_body_delimiters(s),
            }),
            _ => None,
        })?;
        let body = self.options().iter().find_map(|opt| match opt {
            FuncOption::As(a) => Some(strip_body_delimiters(&a.body.obj_file)),
            _ => None,
        })?;
        Some(ExtractedFuncBody { lang, body })
    }
}

fn strip_quotes(s: &str) -> &str {
    s.strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .unwrap_or(s)
}

/// The text of an `Sconst` without its delimiters. The escapes of an
/// `E'...'` or a `U&'...'` string and the quotes inside a continued string
/// stay as written.
fn strip_body_delimiters<'a>(part: &'a Sconst<'a>) -> &'a str {
    match part {
        Sconst::Dollar(d) => strip_dollar_quotes(d.text()),
        Sconst::Plain(s) => strip_quotes(s.text()),
        Sconst::Sequence(s) => strip_quotes(s.text()),
        Sconst::Escape(s) => strip_quotes(&s.text()[1..]),
        Sconst::Unicode(u) => strip_quotes(&u.lit.text()[2..]),
    }
}

fn strip_dollar_quotes(s: &str) -> &str {
    if let Some(end_of_open) = s
        .find('$')
        .and_then(|i| s[i + 1..].find('$').map(|j| i + 1 + j + 1))
    {
        let inner = &s[end_of_open..];
        if let Some(close_start) = inner.rfind('$') {
            let before_close = &inner[..close_start];
            if let Some(tag_start) = before_close.rfind('$') {
                return &inner[..tag_start];
            }
        }
    }
    s
}

recursa::ast_node! {
    /// gram.y `function_with_argtypes`: a function named with or without its
    /// argument list.
    ///
    /// With arguments the name is `func_name`, so an unqualified name is a
    /// `type_function_name`. Without them gram.y writes the name out as
    /// `type_func_name_keyword | ColId | ColId indirection`, which also takes
    /// a COL_NAME keyword: `DROP FUNCTION coalesce` parses, `DROP FUNCTION
    /// coalesce()` does not.
    ///
    /// Variant ordering: the variants share their leading name and part on
    /// the token after it, where only `WithArgs` takes `(`.
    #[derive(Debug)]
    pub enum DropFunctionTarget {
        WithArgs(FunctionWithArgs),
        Qualified(crate::ast::shared::expr::FuncCallQualifiedName),
        Name(crate::tokens::NonReservedWord),
    }
}

recursa::ast_node! {
    /// gram.y `function_with_argtypes: func_name func_args`.
    #[derive(Debug)]
    pub struct FunctionWithArgs {
        pub name: crate::ast::shared::expr::FuncCallName,
        pub args: FunctionArgs,
    }
}

recursa::ast_node! {
    /// gram.y `func_args: '(' func_args_list ')' | '(' ')'` (REL_17_11 gram.y
    /// 8323-8331): the argument types that name an existing function.
    ///
    /// `func_args_list` is a list of `func_arg`, which has no default value.
    /// Only `func_args_with_defaults` of `CREATE FUNCTION` and `CREATE
    /// PROCEDURE` ([`FunctionParameters`]) takes one, so `DROP FUNCTION
    /// f(int = 1)` is a syntax error (issue #54).
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct FunctionArgs(
        #[sep(COMMA)]
        #[deref]
        pub zero_or_many!(FunctionArg),
    );
}

impl<'input> DropFunctionTarget<'input> {
    /// The last part of the function name, without its schema.
    pub fn object(&self) -> &str {
        match self {
            DropFunctionTarget::WithArgs(target) => target.name.object(),
            DropFunctionTarget::Qualified(name) => name.tail.last().name.text(),
            DropFunctionTarget::Name(name) => name.text(),
        }
    }

    /// The argument list, when the target has one.
    pub fn args(&self) -> Option<&FunctionArgs<'input>> {
        match self {
            DropFunctionTarget::WithArgs(target) => Some(&target.args),
            DropFunctionTarget::Qualified(_) | DropFunctionTarget::Name(_) => None,
        }
    }
}

recursa::ast_node! {
    /// DROP FUNCTION statement: `DROP FUNCTION name[(args)] [, name[(args)] ...]`.
    ///
    /// The argument list on each target is optional: when the function name is
    /// unambiguous in the current schema, Postgres allows omitting the signature.
    #[derive(Debug)]
    #[prefix(DROP FUNCTION)]
    #[meta(description = "Remove a function.", docs = "sql-dropfunction")]
    pub struct DropFunctionStmt {
        #[presence(IF EXISTS)]
        pub if_exists: bool,
        #[sep(COMMA)]
        /// gram.y `function_with_argtypes_list`: one or more targets.
        pub targets: one_or_many!(DropFunctionTarget),
        pub behavior: Option<crate::ast::shared::flags::DropBehavior>,
    }
}

recursa::ast_node! {
    /// DROP ROUTINE statement — Postgres synonym for DROP FUNCTION/PROCEDURE
    /// that dispatches by name/signature at lookup time.
    #[derive(Debug)]
    #[prefix(DROP ROUTINE)]
    #[meta(description = "Remove a routine.", docs = "sql-droproutine")]
    pub struct DropRoutineStmt {
        #[presence(IF EXISTS)]
        pub if_exists: bool,
        #[sep(COMMA)]
        /// gram.y `function_with_argtypes_list`: one or more targets.
        pub targets: one_or_many!(DropFunctionTarget),
        pub behavior: Option<crate::ast::shared::flags::DropBehavior>,
    }
}

// =========================================================================
// ALTER/DROP FUNCTION — appended from simple_stmts.rs during physical extraction.
// =========================================================================

recursa::ast_node! {
    /// `PARALLEL { SAFE | RESTRICTED | UNSAFE }` function option. gram.y takes
    /// any `ColId`, and `CREATE FUNCTION` refuses another word when it runs.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: PARALLEL")]
    pub struct AlterFuncParallelItem {
        #[prefix(PARALLEL)]
        pub mode: ParallelMode,
    }
}

recursa::ast_node! {
    /// `SECURITY { DEFINER | INVOKER }` mode keyword.
    #[derive(Debug)]
    pub enum AlterFuncSecurityMode {
        #[token(DEFINER)]
        Definer,
        #[token(INVOKER)]
        Invoker,
    }
}

recursa::ast_node! {
    /// `SECURITY { DEFINER | INVOKER }` function option.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: EXTERNAL SECURITY INVOKER")]
    pub struct AlterFuncSecurityItem {
        #[prefix(SECURITY)]
        pub mode: AlterFuncSecurityMode,
    }
}

recursa::ast_node! {
    /// `EXTERNAL SECURITY { DEFINER | INVOKER }` function option — older
    /// SQL-standard spelling, still accepted by gram.y.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: EXTERNAL SECURITY INVOKER")]
    pub struct AlterFuncExternalSecurityItem {
        #[prefix(EXTERNAL)]
        pub inner: AlterFuncSecurityItem,
    }
}

recursa::ast_node! {
    /// `COST NumericOnly` function option.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: COST execution_cost")]
    pub struct AlterFuncCostItem {
        #[prefix(COST)]
        pub value: NumericOnly,
    }
}

recursa::ast_node! {
    /// `ROWS NumericOnly` function option.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: ROWS result_rows")]
    pub struct AlterFuncRowsItem {
        #[prefix(ROWS)]
        pub value: NumericOnly,
    }
}

recursa::ast_node! {
    /// `SUPPORT any_name` function option — names a planner-support function.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: SUPPORT support_function")]
    pub struct AlterFuncSupportItem {
        #[prefix(SUPPORT)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// One item of the function action list — gram.y's `common_func_opt_item`
    /// (the options common to `CREATE FUNCTION` and `ALTER FUNCTION`).
    ///
    /// The list itself is one-or-more **space-separated** items (no commas)
    /// followed by an optional `RESTRICT` (see [`AlterFuncOptions`]).
    ///
    /// Variant ordering: longest leading keyword sequence first, so the
    /// longest-match peek picks the most specific variant. `CALLED ON NULL
    /// INPUT` and `RETURNS NULL ON NULL INPUT` are 4 tokens; `EXTERNAL
    /// SECURITY ...` and `NOT LEAKPROOF` and `PARALLEL ...` and `SECURITY
    /// ...` are 2-3 tokens; the bare keyword variants are 1 token. All
    /// leading tokens are distinct so longest-match is for clarity.
    #[derive(Debug)]
    pub enum CommonFuncOptItem {
        // Multi-keyword forms first.
        #[token(CALLED ON NULL INPUT)]
        CalledOnNullInput,
        #[allow(
            clippy::duplicated_attributes,
            reason = "NULL occurs twice in the PostgreSQL RETURNS NULL ON NULL INPUT syntax"
        )]
        #[token(RETURNS NULL ON NULL INPUT)]
        ReturnsNullOnNullInput,
        ExternalSecurity(AlterFuncExternalSecurityItem),
        Security(AlterFuncSecurityItem),
        #[token(NOT LEAKPROOF)]
        NotLeakproof,
        Parallel(AlterFuncParallelItem),
        Cost(AlterFuncCostItem),
        Rows(AlterFuncRowsItem),
        Support(AlterFuncSupportItem),
        // `SET set_rest_more` and `RESET reset_rest` — the
        // FunctionSetResetClause branch of common_func_opt_item.
        Set(crate::ast::session::set_reset::FunctionSetStmt),
        Reset(crate::ast::session::set_reset::ResetStmt),
        // Single-keyword forms.
        #[token(LEAKPROOF)]
        Leakproof,
        #[token(STRICT)]
        Strict,
        #[token(IMMUTABLE)]
        Immutable,
        #[token(STABLE)]
        Stable,
        #[token(VOLATILE)]
        Volatile,
    }
}

recursa::ast_node! {
    /// `common_func_opt_item …+ [RESTRICT]` — the action-list branch of
    /// `ALTER FUNCTION / PROCEDURE / ROUTINE`. At least one option is
    /// required (gram.y's `alterfunc_opt_list` is right-recursive with
    /// `common_func_opt_item` as the base case, not empty). The trailing
    /// `RESTRICT` is gram.y's deprecated `opt_restrict`, present for SQL
    /// compliance and ignored semantically.
    #[derive(Debug)]
    pub struct AlterFuncOptions {
        pub items: one_or_many!(CommonFuncOptItem),
        #[presence(RESTRICT)]
        pub restrict: bool,
    }
}

recursa::ast_node! {
    /// One action on `ALTER { FUNCTION | PROCEDURE | ROUTINE }
    /// function_with_argtypes action` — covers Postgres' `RenameStmt`,
    /// `AlterOwnerStmt`, `AlterObjectSchemaStmt`, `AlterObjectDependsStmt`,
    /// and the in-place `alterfunc_opt_list` action.
    ///
    /// Variant ordering:
    /// - `SetSchema` (`SET SCHEMA name`) before `Options`. The `Set` item of
    ///   `Options` also has a `SET SCHEMA` form, `SET SCHEMA 'string'`, so
    ///   only the token after `SCHEMA` tells the two apart.
    /// - Other variants have distinct leading keywords (`RENAME`, `OWNER`,
    ///   `DEPENDS`, `NO`, plus all the `common_func_opt_item` first tokens),
    ///   so order is for clarity.
    #[derive(Debug)]
    pub enum AlterFuncAction {
        Rename(RenameTo),
        Owner(OwnerTo),
        SetSchema(SetSchemaClause),
        Depends(DependsOnExtension),
        Options(AlterFuncOptions),
    }
}

recursa::ast_node! {
    /// `ALTER FUNCTION function_with_argtypes action` — Postgres'
    /// `AlterFunctionStmt` (the `alterfunc_opt_list` branch) plus the
    /// `RenameStmt` / `AlterOwnerStmt` / `AlterObjectSchemaStmt` /
    /// `AlterObjectDependsStmt` branches that share the leading `ALTER
    /// FUNCTION` keywords.
    ///
    /// The argument signature reuses [`DropFunctionTarget`] (gram.y's
    /// `function_with_argtypes`), which already covers both the `name(args)`
    /// and bare-`name` shapes.
    #[derive(Debug)]
    #[meta(description = "Change the definition of a function.", docs = "sql-alterfunction")]
    pub struct AlterFunctionStmt {
        #[prefix(ALTER FUNCTION)]
        pub target: crate::ast::ddl::function::DropFunctionTarget,
        pub action: AlterFuncAction,
    }
}

recursa::ast_node! {
    /// `ALTER ROUTINE function_with_argtypes action` — same action shape as
    /// [`AlterFunctionStmt`]. `ROUTINE` is gram.y's dispatch-at-lookup
    /// synonym that resolves to a function or procedure by name/signature.
    #[derive(Debug)]
    #[meta(description = "Change the definition of a routine.", docs = "sql-alterroutine")]
    pub struct AlterRoutineStmt {
        #[prefix(ALTER ROUTINE)]
        pub target: crate::ast::ddl::function::DropFunctionTarget,
        pub action: AlterFuncAction,
    }
}
