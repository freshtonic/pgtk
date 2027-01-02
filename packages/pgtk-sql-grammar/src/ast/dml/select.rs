/// SELECT statement AST.
use crate::ast::dml::values::Subquery;
use crate::ast::shared::expr::{
    CastType, Expr, FunctionApplicationExpr, FunctionCallApplication, XmlPassingBy,
};
// The SQL/JSON query clauses exist from 17, as `JSON_TABLE` does.
#[cfg(feature = "since-pg17")]
use crate::ast::shared::expr::{
    JsonBehaviorClause, JsonEncoding, JsonOnError, JsonPassing, JsonQuotes, JsonWrapper,
};
use crate::ast::shared::names::QualifiedName;
use crate::tokens::literal;

recursa::ast_node! {
    /// A bare wildcard token used by target lists and inherited table names.
    #[derive(Debug)]
    pub enum SelectStar {
        #[token(STAR)]
        Value,
    }
}

recursa::ast_node! {
    /// An expression target with its optional output alias.
    #[derive(Debug)]
    pub struct SelectExprItem {
        pub expr: Expr,
        pub alias: Option<Alias>,
    }
}

recursa::ast_node! {
    /// A SELECT/RETURNING target item.
    ///
    /// PostgreSQL gives bare `*` its own `target_el` production rather than
    /// admitting it as an expression. The enum also makes `* AS alias`
    /// unconstructible while preserving aliases for expression targets.
    #[derive(Debug)]
    #[allow(
        clippy::large_enum_variant,
        reason = "keep the public parser AST variants inline and source-compatible"
    )]
    #[meta(docs = "sql-select-list")]
    pub enum SelectItem {
        Star(SelectStar),
        Expr(SelectExprItem),
    }
}

recursa::ast_node! {
    /// Alias with explicit AS keyword: `AS name`. The name can be a Unicode
    /// identifier with a `UESCAPE` clause, as every identifier can
    /// (`crate::tokens::UnicodeIdent`).
    /// Uses AliasName so keywords are accepted (e.g., `SELECT 1 AS true`).
    #[derive(Debug)]
    #[meta(docs = "queries-column-labels")]
    pub struct AsAlias {
        #[prefix(AS)]
        pub name: literal::AliasName,
    }
}

impl<'input> AsAlias<'input> {
    /// The alias name as written, without a `UESCAPE` clause.
    pub fn text(&self) -> &str {
        self.name.text()
    }
}

recursa::ast_node! {
    /// AS alias clause, or bare alias.
    ///
    /// Variant ordering: WithAs (`AS name`) has a longer first_pattern than
    /// Bare (`ident`), so longest-match-wins picks it when AS is present.
    #[derive(Debug)]
    #[meta(docs = "queries-column-labels")]
    pub enum Alias {
        WithAs(AsAlias),
        Bare(literal::SelectBareAliasName),
    }
}

impl<'input> Alias<'input> {
    /// Returns the alias name regardless of variant.
    pub fn name(&self) -> &str {
        match self {
            Alias::WithAs(a) => a.text(),
            Alias::Bare(ident) => ident.text(),
        }
    }
}

recursa::ast_node! {
    /// FROM clause: `FROM table [, table ...]`.
    ///
    /// PostgreSQL's `from_list` is nonempty: `FROM` commits to at least one
    /// `TableRef` (`SELECT FROM` must fail; only the target list may be empty).
    ///
    /// The statement puts the break before `FROM`. The first table stays on the
    /// line of `FROM`, and a join too wide for the line starts a line at the
    /// level of `FROM` ([`TableRef`]).
    #[derive(Debug)]
    #[prefix(FROM)]
    #[meta(docs = "sql-from")]
    pub struct FromClause {
        #[sep(COMMA)]
        pub tables: one_or_many!(TableRef),
    }
}

recursa::ast_node! {
    /// Table name with inheritance marker and optional alias: `person* p`
    #[derive(Debug)]
    pub struct InheritedTable {
        pub name: QualifiedName,
        #[prefix(STAR)]
        pub alias: Option<crate::tokens::ColId>,
    }
}

recursa::ast_node! {
    /// `AS name [(col1, col2)]` table alias form.
    #[derive(Debug)]
    pub struct TableAliasWithAs {
        /// gram.y `alias_clause: AS ColId ...`.
        #[prefix(AS)]
        pub name: crate::tokens::ColId,
        pub columns: Option<TableAliasColumnList>,
    }
}

recursa::ast_node! {
    /// Bare `name [(col1, col2)]` table alias form. PostgreSQL's `alias_clause`
    /// admits `ColId`; the narrower category keeps join and clause starters from
    /// being consumed as aliases.
    #[derive(Debug)]
    pub struct TableAliasBare {
        pub name: crate::tokens::ColId,
        pub columns: Option<TableAliasColumnList>,
    }
}

recursa::ast_node! {
    /// Parenthesized column aliases attached to a table alias.
    ///
    /// The delimiters wrap the list as a whole. Attaching them to the repeated
    /// field would instead require a fresh pair of parentheses around every
    /// element after a comma.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct TableAliasColumnList(
        /// gram.y `name_list`.
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(crate::tokens::ColId),
    );
}

recursa::ast_node! {
    /// Table alias: `AS name [(col1, col2)]` or bare `name [(col1, col2)]`.
    ///
    /// Variant ordering: `WithAs` (`AS`) before `Bare` (ident).
    #[derive(Debug)]
    #[meta(docs = "sql-from: alias")]
    pub enum TableAlias {
        WithAs(TableAliasWithAs),
        Bare(TableAliasBare),
    }
}

recursa::ast_node! {
    /// Subquery in FROM: `(SELECT ...) AS alias`
    #[derive(Debug)]
    pub struct SubqueryRef {
        pub query: boxed!(crate::ast::dml::values::SelectWithParens),
        pub alias: Option<TableAlias>,
    }
}

recursa::ast_node! {
    /// A parenthesized FROM source: gram.y `select_with_parens
    /// opt_alias_clause` or `'(' joined_table ')' alias_clause`. The
    /// parentheses hold a query or a join, never a lone relation: `FROM (t)`
    /// is a syntax error.
    ///
    /// Variant ordering: both lead with `(` and part on what follows it.
    #[derive(Debug)]
    pub enum ParenTableRef {
        Query(ParenQueryRef),
        Join(ParenJoinRef),
    }
}

recursa::ast_node! {
    /// gram.y `table_ref: select_with_parens opt_alias_clause` (REL_17_11
    /// gram.y 13296). Before 16 the alias is required.
    ///
    /// The query carries its own parentheses, as gram.y has it, so
    /// `select_with_parens: '(' select_with_parens ')'` (REL_17_11 gram.y
    /// 12685) is what parses `FROM ((SELECT 1))`. A `'(' select_no_parens ')'`
    /// written here instead shared one `(`-led production with
    /// `select_with_parens` and left a decision on the inner `)` that only a
    /// merged lookahead kind on every `))` in the language could answer.
    #[derive(Debug)]
    #[meta(docs = "sql-from: select")]
    pub struct ParenQueryRef {
        pub query: boxed!(crate::ast::dml::values::SelectWithParens),
        // The alias is optional from 16: research, PostgreSQL 16, "Queries and
        // expressions" (commit bcedd8f5f). The REL_15_19 gram.y action of
        // `table_ref: select_with_parens opt_alias_clause` raises "subquery in
        // FROM must have an alias", so the raw parser rejects the form.
        //
        // A shape rule, so the requirement belongs to the absence of the
        // alias (ADR 0010). The same action raises "VALUES in FROM must have
        // an alias" when the body is a VALUES list (REL_15_19 gram.y
        // 13257-13261); one declaration carries one message, so it carries
        // the general one.
        #[config(
            since = pg16,
            on = absent,
            code = "42601",
            message = "subquery in FROM must have an alias",
            hint = "For example, FROM (SELECT ...) [AS] foo.",
            cite = "gram.y REL_15_19:13235 `table_ref: select_with_parens opt_alias_clause`, \
                    ereport 13263-13267; optional from 16, commit bcedd8f5f"
        )]
        pub alias: Option<PlainTableAlias>,
        #[config(before = pg16)]
        pub alias: PlainTableAlias,
    }
}

recursa::ast_node! {
    /// `( joined_table ) [alias]`: gram.y `'(' joined_table ')' alias_clause`,
    /// and with no alias the `joined_table: '(' joined_table ')'` that stands
    /// as the operand of a further join.
    #[derive(Debug)]
    pub struct ParenJoinRef {
        pub group: ParenJoinGroup,
        pub alias: Option<PlainTableAlias>,
    }
}

recursa::ast_node! {
    /// gram.y `joined_table` (gram.y:13529): `'(' joined_table ')'`, or a
    /// `table_ref` with at least one join after it.
    ///
    /// Variant ordering: both can lead with `(`. A group is a `joined_table`
    /// when `)` follows it, and the base of a chain when a join does.
    #[derive(Debug)]
    #[meta(docs = "queries-join")]
    pub enum JoinedTable {
        Chain(boxed!(JoinChain)),
        Group(ParenJoinGroup),
    }
}

recursa::ast_node! {
    /// `table_ref join ...`: one table reference and one or more joins.
    #[derive(Debug)]
    pub struct JoinChain {
        pub base: SimpleTableRef,
        /// Each join starts a line when the chain is too wide for one line.
        #[pretty(break_before = soft)]
        pub joins: one_or_many!(JoinSuffix),
    }
}

recursa::ast_node! {
    /// `'(' joined_table ')'`, with no alias. [`ParenJoinRef`] and
    /// [`JoinedTable::Group`] share it, so the parser decides between them on
    /// the token after the `)` and not before it.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct ParenJoinGroup {
        pub joined: boxed!(JoinedTable),
    }
}

recursa::ast_node! {
    /// `LATERAL (subquery) [alias]` — the parenthesized-subquery LATERAL form.
    #[derive(Debug)]
    pub struct LateralSubquery {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub query: boxed!(Subquery),
        // The alias is optional from 16, as in `ParenQueryRef` (REL_15_19
        // gram.y `table_ref: LATERAL_P select_with_parens opt_alias_clause`).
        #[config(
            since = pg16,
            on = absent,
            code = "42601",
            message = "subquery in FROM must have an alias",
            hint = "For example, FROM (SELECT ...) [AS] foo.",
            cite = "gram.y REL_15_19:13271 `table_ref: LATERAL_P select_with_parens \
                    opt_alias_clause`, ereport 13289-13293; optional from 16, commit bcedd8f5f"
        )]
        pub alias: Option<PlainTableAlias>,
        #[config(before = pg16)]
        pub alias: PlainTableAlias,
    }
}

recursa::ast_node! {
    /// The table reference a `LATERAL` prefixes: a parenthesized subquery, a
    /// function table (gram.y `func_table`, which is a call, a special form or
    /// a `ROWS FROM`), or an `XMLTABLE` / `JSON_TABLE`.
    ///
    /// Variant ordering: `JsonTable` / `XmlTable` (soft keyword) before `Func`,
    /// which would otherwise reclaim them as ordinary function names.
    #[derive(Debug)]
    pub enum LateralBody {
        Subquery(LateralSubquery),
        // Added in 17: see `JsonTableRef`.
        #[config(since = pg17)]
        JsonTable(boxed!(JsonTableRef)),
        XmlTable(boxed!(XmlTableRef)),
        RowsFrom(boxed!(RowsFromRef)),
        SpecialFunc(boxed!(SpecialFuncTableRef)),
        Func(boxed!(FuncTableRef)),
    }
}

recursa::ast_node! {
    /// `LATERAL` table reference in FROM: `LATERAL (VALUES(...)) v`,
    /// `LATERAL func(...)`, `LATERAL XMLTABLE(...)`, `LATERAL JSON_TABLE(...)`.
    #[derive(Debug)]
    #[meta(docs = "sql-from: LATERAL")]
    pub struct LateralRef {
        #[prefix(LATERAL)]
        pub body: LateralBody,
    }
}

recursa::ast_node! {
    /// Alias of a plain table reference in FROM: `[AS] name [(col, col, ...)]`.
    ///
    /// Unlike `TableAlias` (which is used for subqueries, function tables, etc.,
    /// where an alias is mandatory), this one uses `literal::Ident` for the bare
    /// form so that SQL keywords like `WHERE`, `ORDER`, `GROUP` are not swallowed
    /// as the alias name when the alias is absent. The `WithAs` variant can still
    /// use `literal::AliasName` because the `AS` keyword disambiguates.
    ///
    /// Variant ordering: `WithAs` (starts with `AS`) must be listed before `Bare`
    /// so longest-match-wins picks it when `AS` is present.
    #[derive(Debug)]
    #[meta(docs = "sql-from: alias")]
    pub enum PlainTableAlias {
        WithAs(PlainTableAliasWithAs),
        Bare(PlainTableAliasBare),
    }
}

recursa::ast_node! {
    /// `AS name [(col, ...)]` form.
    #[derive(Debug)]
    pub struct PlainTableAliasWithAs {
        /// gram.y `alias_clause: AS ColId ...`.
        #[prefix(AS)]
        pub name: crate::tokens::ColId,
        pub columns: Option<TableAliasColumnList>,
    }
}

recursa::ast_node! {
    /// Bare `name [(col, ...)]` form using PostgreSQL's `ColId` alias category.
    #[derive(Debug)]
    pub struct PlainTableAliasBare {
        pub name: crate::tokens::ColId,
        pub columns: Option<TableAliasColumnList>,
    }
}

recursa::ast_node! {
    /// A column definition inside a function-table column-def-list:
    /// `name type` (e.g., `a int`).
    #[derive(Debug)]
    pub struct FuncTableColumnDef {
        /// gram.y `TableFuncElement: ColId Typename opt_collate_clause`.
        pub name: crate::tokens::ColId,
        pub type_name: crate::ast::shared::expr::CastType,
        pub collate: Option<crate::ast::ddl::table::CollateClause>,
    }
}

recursa::ast_node! {
    /// `[AS] alias (col type, ...)` or just `(col type, ...)` -- the
    /// column definition list form for table-returning functions.
    #[derive(Debug)]
    pub struct ColumnDefList {
        /// gram.y `func_alias_clause: [AS] ColId '(' TableFuncElementList ')'`.
        #[prefix(optional(AS))]
        pub name: Option<crate::tokens::ColId>,
        /// `prefix_each` and `suffix_each` state the element-wise attachment
        /// this site already lowers to: the parentheses wrap every column, so `(a int), (b text)`
        /// is accepted and `(a int, b text)` is not, where gram.y
        /// `func_alias_clause: ... ColId '(' TableFuncElementList ')'`
        /// (REL_17_11 gram.y 13694-13712, `TableFuncElementList` 13935) reads
        /// them once around the whole list. RCA3152 asks only that the reading
        /// be explicit; #59 section B holds the container repair, which waits
        /// on the question of what absorbs the multi-column list.
        #[prefix_each(LPAREN)]
        #[suffix_each(RPAREN)]
        #[sep(COMMA)]
        pub columns: zero_or_many!(FuncTableColumnDef),
    }
}

recursa::ast_node! {
    /// Alias of a function table reference.
    ///
    /// gram.y:13694 `func_alias_clause: alias_clause | AS '('
    /// TableFuncElementList ')' | AS ColId '(' TableFuncElementList ')' | ColId
    /// '(' TableFuncElementList ')'`, where `alias_clause` is `[AS] ColId ['('
    /// name_list ')']`. So a list needs `AS` or a name before it, a named list
    /// holds names or definitions ([`FuncTableAliasColumnList`]), and a list
    /// with `AS` and no name holds definitions only.
    #[derive(Debug)]
    #[meta(docs = "queries-tablefunctions")]
    pub enum FuncTableAlias {
        WithAs(FuncTableAliasWithAs),
        Named(FuncTableAliasNamed),
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct FuncTableAliasWithAs {
        pub as_keyword: SelectAsKeyword,
        pub body: FuncTableAliasAfterAs,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum SelectAsKeyword {
        #[token(AS)]
        Value,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum FuncTableAliasAfterAs {
        Named(FuncTableAliasAsNamed),
        /// `AS ( definitions )`: with no alias name the list is a
        /// `TableFuncElementList`, never a `name_list`.
        Definitions(FuncTableDefinitionList),
    }
}

recursa::ast_node! {
    /// `'(' TableFuncElementList ')'`.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct FuncTableDefinitionList {
        #[sep(COMMA)]
        pub columns: one_or_many!(FuncTableColumnDef),
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct FuncTableAliasAsNamed {
        /// gram.y `alias_clause: AS ColId ...`.
        pub name: crate::tokens::ColId,
        pub columns: Option<FuncTableAliasColumns>,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct FuncTableAliasNamed {
        /// gram.y `alias_clause: ColId ...`; `Ident` (every non-reserved word)
        /// also admitted `left`, `join` and the other `type_func_name`
        /// keywords that continue a join chain.
        pub name: crate::tokens::ColId,
        pub columns: Option<FuncTableAliasColumns>,
    }
}

recursa::ast_node! {
    /// The parenthesized list of a function table alias: gram.y's `'('
    /// name_list ')'` or `'(' TableFuncElementList ')'`.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct FuncTableAliasColumns {
        pub columns: FuncTableAliasColumnList,
    }
}

recursa::ast_node! {
    /// Column names, or column definitions, and never a mix: PostgreSQL
    /// rejects `AS x (a int, b)`.
    ///
    /// Both lists lead with a `ColId`, and the parser tells them apart on the
    /// token after it: a `,` or `)` ends a name, anything else starts a type.
    #[derive(Debug)]
    pub enum FuncTableAliasColumnList {
        /// gram.y `name_list`.
        Names(#[sep(COMMA)] one_or_many!(crate::tokens::ColId)),
        /// gram.y `TableFuncElementList`.
        Definitions(#[sep(COMMA)] one_or_many!(FuncTableColumnDef)),
    }
}

recursa::ast_node! {
    /// Function call used as table reference with optional WITH ORDINALITY and alias.
    #[derive(Debug)]
    #[meta(docs = "sql-from: function_name")]
    pub struct FuncTableRef {
        pub func: FunctionApplicationExpr,
        #[presence(WITH ORDINALITY)]
        pub ordinality: bool,
        pub alias: Option<FuncTableAlias>,
    }
}

recursa::ast_node! {
    /// The function of a [`SpecialFuncTableRef`].
    #[derive(Debug)]
    pub enum SpecialTableFunc {
        /// A `func_expr_common_subexpr`. The field holds an [`Expr`]: the node
        /// `SELECT coalesce(a, b)` builds for the same text.
        Special(boxed!(crate::ast::shared::expr::FuncExprCommonSubexpr)),
        /// A `json_aggregate_func`.
        // Added in 16: see `JsonAggregateFunc`.
        #[config(since = pg16)]
        JsonAggregate(boxed!(crate::ast::shared::expr::JsonAggregateFunc)),
    }
}

recursa::ast_node! {
    /// `FROM`-clause special-form function expression with optional alias.
    #[derive(Debug)]
    pub struct SpecialFuncTableRef {
        /// gram.y `func_table: func_expr_windowless opt_ordinality`, less its
        /// `func_application`.
        pub func: SpecialTableFunc,
        #[presence(WITH ORDINALITY)]
        pub ordinality: bool,
        pub alias: Option<FuncTableAlias>,
    }
}

recursa::ast_node! {
    /// A function name in FROM that is a `type_func_name_keyword` (REL_17_11
    /// gram.y 17685; the same 23 words in every version from 14 to 19).
    ///
    /// Such a word is a gram.y `type_function_name`, so it names a function,
    /// and no `ColId`, so it names no relation: `FROM left(1)` parses and
    /// `FROM left` does not (issue #260). `TableFunctionName`
    /// (`crate::tokens`) therefore holds them back.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum KeywordFuncName {
        /// A bare `current_schema` is `SQLValueFunction`
        /// ([`SpecialFuncTableRef`]) and never a relation.
        #[token(CURRENT_SCHEMA)]
        CurrentSchema,
        /// `COLLATION` also leads `COLLATION FOR (...)`.
        #[token(COLLATION)]
        Collation,
        #[token(AUTHORIZATION)]
        Authorization,
        #[token(BINARY)]
        Binary,
        #[token(CONCURRENTLY)]
        Concurrently,
        #[token(CROSS)]
        Cross,
        #[token(FREEZE)]
        Freeze,
        #[token(FULL)]
        Full,
        #[token(ILIKE)]
        Ilike,
        #[token(INNER)]
        Inner,
        #[token(IS)]
        Is,
        #[token(ISNULL)]
        IsNull,
        #[token(JOIN)]
        Join,
        #[token(LEFT)]
        Left,
        #[token(LIKE)]
        Like,
        #[token(NATURAL)]
        Natural,
        #[token(NOTNULL)]
        NotNull,
        #[token(OUTER)]
        Outer,
        #[token(OVERLAPS)]
        Overlaps,
        #[token(RIGHT)]
        Right,
        #[token(SIMILAR)]
        Similar,
        #[token(TABLESAMPLE)]
        TableSample,
        #[token(VERBOSE)]
        Verbose,
    }
}

impl KeywordFuncName {
    /// The name of the function: the keyword in lower case.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CurrentSchema => "current_schema",
            Self::Collation => "collation",
            Self::Authorization => "authorization",
            Self::Binary => "binary",
            Self::Concurrently => "concurrently",
            Self::Cross => "cross",
            Self::Freeze => "freeze",
            Self::Full => "full",
            Self::Ilike => "ilike",
            Self::Inner => "inner",
            Self::Is => "is",
            Self::IsNull => "isnull",
            Self::Join => "join",
            Self::Left => "left",
            Self::Like => "like",
            Self::Natural => "natural",
            Self::NotNull => "notnull",
            Self::Outer => "outer",
            Self::Overlaps => "overlaps",
            Self::Right => "right",
            Self::Similar => "similar",
            Self::TableSample => "tablesample",
            Self::Verbose => "verbose",
        }
    }
}

recursa::ast_node! {
    /// `left(...)`, `current_schema(...)` and the like in FROM: gram.y `func_table`
    /// with a `func_application` whose `func_name` is the keyword (REL_17_11
    /// gram.y 17482). The `(` after the keyword selects this node.
    #[derive(Debug)]
    pub struct KeywordFuncTableRef {
        pub name: KeywordFuncName,
        pub tail: NamedFunctionTableTail,
    }
}

recursa::ast_node! {
    /// `[AS] ‹name›` — a path-variable name (after the JSON_TABLE path, or on a
    /// `NESTED PATH`).
    #[derive(Debug)]
    #[meta(docs = "functions-sqljson-table: AS json_path_name")]
    pub struct JsonTablePathName {
        #[prefix(AS)]
        pub name: crate::tokens::ColId,
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `PATH '‹jsonpath›'` clause on a JSON_TABLE column.
    #[derive(Debug)]
    pub struct JsonTableColumnPath {
        #[prefix(PATH)]
        pub path_str: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// `FOR ORDINALITY` — the row-counter column kind.
    #[derive(Debug)]
    #[meta(docs = "functions-sqljson-table: name FOR ORDINALITY")]
    pub enum JsonTableOrdinality {
        #[token(FOR ORDINALITY)]
        Value,
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// The typed-column tail: `‹type› EXISTS [PATH '...'] [behavior ON
    /// ERROR]`, or `‹type› [FORMAT JSON ...] [PATH '...'] [wrapper] [quotes]
    /// [behavior ON EMPTY] [behavior ON ERROR]`.
    ///
    /// gram.y `json_table_column_definition` gives an `EXISTS` column only a
    /// path and an `ON ERROR` behavior (REL_17_11 gram.y 14228-14246), so the
    /// two tails are separate.
    #[derive(Debug)]
    pub struct JsonTableTypedColumn {
        pub ty: CastType,
        pub tail: JsonTableTypedTail,
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// The part of a typed JSON_TABLE column after its type.
    ///
    /// Variant ordering: `Exists` starts with `EXISTS`; `Regular` may be
    /// empty.
    #[derive(Debug)]
    pub enum JsonTableTypedTail {
        Exists(JsonTableExistsTail),
        Regular(JsonTableRegularTail),
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `EXISTS [PATH '...'] [behavior ON ERROR]`.
    #[derive(Debug)]
    #[prefix(EXISTS)]
    #[meta(docs = "functions-sqljson-table: name type EXISTS")]
    pub struct JsonTableExistsTail {
        pub path: Option<JsonTableColumnPath>,
        /// gram.y `json_on_error_clause_opt`.
        pub on_error: Option<crate::ast::shared::expr::JsonOnError>,
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `[FORMAT JSON ...] [PATH '...'] [wrapper] [quotes] [behavior ON EMPTY]
    /// [behavior ON ERROR]`.
    #[derive(Debug)]
    pub struct JsonTableRegularTail {
        pub format: Option<JsonTableFormat>,
        pub path: Option<JsonTableColumnPath>,
        pub wrapper: Option<JsonWrapper>,
        pub quotes: Option<JsonQuotes>,
        /// gram.y `json_behavior_clause_opt`.
        pub on_behavior: Option<JsonBehaviorClause>,
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `FORMAT JSON [ENCODING name]` within JSON_TABLE.
    ///
    /// The required FORMAT/JSON pair wraps the complete optional-encoding body.
    /// This keeps the clause present even when ENCODING is absent.
    #[derive(Debug)]
    #[prefix(FORMAT JSON)]
    pub struct JsonTableFormat {
        pub encoding: Option<JsonEncoding>,
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// The tail of a non-`NESTED` column, after its name.
    ///
    /// `Ordinality` leads with `FOR`, `Typed` with a type — distinct first
    /// tokens, so the enum dispatches cleanly.
    #[derive(Debug)]
    #[allow(clippy::large_enum_variant)]
    pub enum JsonTableColumnKind {
        Ordinality(JsonTableOrdinality),
        Typed(JsonTableTypedColumn),
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// A non-`NESTED` JSON_TABLE column: `‹name› {FOR ORDINALITY | ‹type› ...}`.
    #[derive(Debug)]
    pub struct JsonTableValuedColumn {
        /// gram.y `json_table_column_definition` names the column with a
        /// `ColId` (REL_17_11 gram.y 14178).
        pub name: crate::tokens::ColId,
        pub kind: JsonTableColumnKind,
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `NESTED [PATH] '‹jsonpath›' [AS ‹name›] COLUMNS ( ... )` — projects a
    /// nested jsonpath into additional columns.
    #[derive(Debug)]
    #[meta(docs = "functions-sqljson-table: NESTED")]
    pub struct JsonTableNestedColumn {
        #[prefix(NESTED optional(PATH))]
        pub path_str: crate::ast::shared::expr::Sconst,
        pub as_name: Option<JsonTablePathName>,
        pub columns: JsonTableColumnList,
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// One column of a JSON_TABLE `COLUMNS ( ... )` list.
    ///
    /// Variant ordering: `Nested` (leads with `NESTED`) before `Valued` — a
    /// column literally named `nested` would also match `Valued`'s `ColId`
    /// (`NESTED` is an unreserved keyword), so `Nested` is tried first and
    /// falls through on non-NESTED syntax.
    // A large variant: boxing it would change the AST of a published crate.
    #[allow(clippy::large_enum_variant)]
    #[derive(Debug)]
    pub enum JsonTableColumn {
        Nested(JsonTableNestedColumn),
        Valued(JsonTableValuedColumn),
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `COLUMNS ( ‹column› [, ...] )`: gram.y `json_table_column_definition_list`
    /// (REL_17_11 gram.y 14171), which is not empty (issue #56).
    #[derive(Debug)]
    #[prefix(COLUMNS LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-sqljson-table: COLUMNS")]
    pub struct JsonTableColumnList {
        #[sep(COMMA)]
        pub list: one_or_many!(JsonTableColumn),
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `JSON_TABLE ( ‹ctx› , ‹path› [AS name] [PASSING ...] COLUMNS ( ... )
    /// [behavior ON ERROR] )`.
    ///
    /// The keyword and the parentheses belong to this Node, so its check of the
    /// path runs after the `)`, as the gram.y action does.
    #[derive(Debug)]
    #[prefix(JSON_TABLE LPAREN)]
    #[suffix(RPAREN)]
    #[validate(crate::ast::validation::json_table_path)]
    pub struct JsonTableInner {
        pub context: boxed!(Expr),
        pub context_format: Option<JsonTableFormat>,
        #[prefix(COMMA)]
        /// gram.y writes `a_expr`, and the action refuses each value that is
        /// not a string constant (REL_17_11 gram.y 14150-14155; issue #247).
        /// So the path of a parsed statement is a string literal of any
        /// spelling, which can be in parentheses.
        pub path: boxed!(Expr),
        pub path_name: Option<JsonTablePathName>,
        pub passing: Option<JsonPassing>,
        pub column_list: JsonTableColumnList,
        pub on_error: Option<JsonOnError>,
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// The `JSON_TABLE ( ... )` construct.
    #[derive(Debug)]
    #[meta(docs = "functions-sqljson-table")]
    pub struct JsonTable {
        pub inner: JsonTableInner,
    }
}

// Added in 17: `JSON_TABLE` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14138-14283, `table_ref` 13519).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `JSON_TABLE(...)` as a table reference, with an optional table alias.
    #[derive(Debug)]
    pub struct JsonTableRef {
        pub table: JsonTable,
        pub alias: Option<TableAlias>,
    }
}

// --- XMLTABLE table reference ---
//
// `XMLTABLE(...)` is the XML analogue of `JSON_TABLE` — an XML table
// function in FROM/JOIN, projecting an XPath match into rows and columns.

recursa::ast_node! {
    /// One entry of an `XMLNAMESPACES(...)` list: `‹uri› AS ‹prefix›`.
    #[derive(Debug)]
    pub struct XmlNamespaceNamed {
        /// gram.y `xml_namespace_el: b_expr AS ColLabel` (exclusions as in
        /// `PositionInner`).
        pub uri: boxed!(crate::ast::shared::expr::BExpr),
        #[prefix(AS)]
        pub prefix: literal::AliasName,
    }
}

recursa::ast_node! {
    /// The `DEFAULT ‹uri›` entry of an `XMLNAMESPACES(...)` list.
    #[derive(Debug)]
    pub struct XmlNamespaceDefault {
        /// gram.y `xml_namespace_el: DEFAULT b_expr`.
        #[prefix(DEFAULT)]
        pub uri: boxed!(crate::ast::shared::expr::BExpr),
    }
}

recursa::ast_node! {
    /// One namespace declaration: a `DEFAULT ‹uri›` or a `‹uri› AS ‹prefix›`.
    #[derive(Debug)]
    pub enum XmlNamespaceItem {
        Default(XmlNamespaceDefault),
        Named(XmlNamespaceNamed),
    }
}

recursa::ast_node! {
    /// `XMLNAMESPACES ( ‹item› [, ...] ) ,` — the optional namespace prefix of
    /// `XMLTABLE`. The trailing comma separates it from the row expression.
    #[derive(Debug)]
    #[prefix(XMLNAMESPACES LPAREN)]
    #[suffix(RPAREN COMMA)]
    pub struct XmlTableNamespaces {
        #[sep(COMMA)]
        pub items: one_or_many!(XmlNamespaceItem),
    }
}

recursa::ast_node! {
    /// gram.y `xmltable_column_option_el`: one option of an XMLTABLE column.
    ///
    /// The options come in any order (`xmltable_column_option_list`), and the
    /// `xmltable_column_el` action reads them (REL_17_11 gram.y 14000-14090). An
    /// `IDENT b_expr` option counts as the option its folded name names: `path`
    /// and `default` count as the keyword arms of the same name, and before 15
    /// `is_not_null` counts as the nullability. Every other name is an
    /// unrecognized column option, and PATH, DEFAULT and the nullability may
    /// each appear once. The action's messages name the column or the option;
    /// a declared rule carries one static message, so these leave the name out.
    ///
    /// 15 renames the nullability to `__pg__is_not_null` and refuses that name
    /// in the `IDENT b_expr` action itself (commit 2f48b4f075f; REL_15_19 gram.y
    /// 13867 and 13877), so `is_not_null` is then an unrecognized option.
    #[config_attr(
        before = pg15,
        classify(
            Named.name,
            fold = crate::ident::fold_name,
            text("path", Path),
            text("default", Default),
            text("is_not_null", NotNull),
        )
    )]
    #[config_attr(
        since = pg15,
        classify(
            Named.name,
            fold = crate::ident::fold_name,
            text("path", Path),
            text("default", Default),
        )
    )]
    // Added in 15: commit 2f48b4f075f, REL_15_19 gram.y 13867-13871.
    #[config_attr(
        since = pg15,
        reject(
            one_of(Named, "__pg__is_not_null"),
            code = "42601",
            message = "option name cannot be used in XMLTABLE",
            cite = "REL_17_11 gram.y 14098, xmltable_column_option_el",
        )
    )]
    #[reject(
        once(Default),
        code = "42601",
        message = "only one DEFAULT value is allowed",
        cite = "REL_17_11 gram.y 14038, xmltable_column_el",
    )]
    #[reject(
        once(Path),
        code = "42601",
        message = "only one PATH value per column is allowed",
        cite = "REL_17_11 gram.y 14047, xmltable_column_el",
    )]
    #[reject(
        once(NotNull, Null),
        code = "42601",
        message = "conflicting or redundant NULL / NOT NULL declarations",
        cite = "REL_17_11 gram.y 14056, xmltable_column_el",
    )]
    // Removed in 15: `is_not_null` is no option name from 15 (commit
    // 2f48b4f075f; REL_14_24 gram.y 12737, REL_15_19 gram.y 13877).
    #[config_attr(
        before = pg15,
        reject(
            not_in(Named, "path", "default", "is_not_null"),
            code = "42601",
            message = "unrecognized column option",
            cite = "REL_14_24 gram.y 12696, xmltable_column_el",
        )
    )]
    #[config_attr(
        since = pg15,
        reject(
            not_in(Named, "path", "default"),
            code = "42601",
            message = "unrecognized column option",
            cite = "REL_17_11 gram.y 14065, xmltable_column_el",
        )
    )]
    #[derive(Debug)]
    pub enum XmlTableColumnOption {
        /// gram.y `xmltable_column_option_el: PATH b_expr`, an arm from 17,
        /// because `path` is a keyword from 17 (REL_17_11 gram.y 14108).
        /// Before 17 the same text is `IDENT b_expr` named `path`, which the
        /// classification counts as this option, so 17 adds no shape a user
        /// can write. The gate is a plain `cfg`, which removes the arm and
        /// records no requirement: a widening (`docs/minimum-version.md`,
        /// class 4). Research, PostgreSQL 17, "Keywords" and "Queries and
        /// expressions" (`XMLTABLE`): "Users see no change". The path ends
        /// before a following `NOT NULL` (exclusions as in `PositionInner`).
        #[cfg(feature = "since-pg17")]
        Path(#[prefix(PATH)] boxed!(crate::ast::shared::expr::BExpr)),
        /// gram.y `DEFAULT b_expr` (exclusions as in `PositionInner`), so the
        /// default ends before a following `NOT NULL`.
        Default(#[prefix(DEFAULT)] boxed!(crate::ast::shared::expr::BExpr)),
        /// gram.y `NOT NULL_P`.
        #[token(NOT NULL)]
        NotNull,
        /// gram.y `NULL_P`.
        #[token(NULL)]
        Null,
        /// gram.y `IDENT b_expr`: an option named by an identifier.
        Named(XmlTableNamedOption),
    }
}

recursa::ast_node! {
    /// gram.y `xmltable_column_option_el: IDENT b_expr`.
    #[derive(Debug)]
    pub struct XmlTableNamedOption {
        pub name: crate::tokens::literal::IdentOnly,
        pub value: boxed!(crate::ast::shared::expr::BExpr),
    }
}

recursa::ast_node! {
    /// `‹type› [‹option›...]` — the typed-column tail: gram.y `ColId Typename`
    /// and `ColId Typename xmltable_column_option_list`.
    #[derive(Debug)]
    pub struct XmlTableTypedColumn {
        pub ty: CastType,
        pub options: zero_or_many!(XmlTableColumnOption),
    }
}

recursa::ast_node! {
    /// The tail of an XMLTABLE column, after its name: `FOR ORDINALITY` or a type.
    #[derive(Debug)]
    pub enum XmlTableColumnKind {
        Ordinality(JsonTableOrdinality),
        Typed(XmlTableTypedColumn),
    }
}

recursa::ast_node! {
    /// One column of an XMLTABLE `COLUMNS` list: `‹name› ‹kind›`.
    #[derive(Debug)]
    pub struct XmlTableColumn {
        /// gram.y `xmltable_column_el` names the column with a `ColId`
        /// (REL_17_11 gram.y 14000).
        pub name: crate::tokens::ColId,
        pub kind: XmlTableColumnKind,
    }
}

recursa::ast_node! {
    /// `COLUMNS ‹column› [, ...]` — the non-empty XMLTABLE column list.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(COLUMNS)]
    pub struct XmlTableColumnList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(XmlTableColumn),
    );
}

recursa::ast_node! {
    /// Inner contents of `XMLTABLE ( [XMLNAMESPACES(...),] ‹row_xpath›
    /// PASSING [BY {REF|VALUE}] ‹doc› [BY {REF|VALUE}] COLUMNS ‹col› [, ...] )`.
    ///
    /// gram.y `xmltable: XMLTABLE '(' c_expr xmlexists_argument COLUMNS ...`
    /// (REL_17_11 13971-13993): the row expression and the document are each a
    /// `c_expr`, so an operator expression needs parentheses (issue #59).
    #[derive(Debug)]
    pub struct XmlTableInner {
        pub namespaces: Option<XmlTableNamespaces>,
        pub row_expr: boxed!(crate::ast::shared::expr::CExpr),
        pub passing: XmlTablePassing,
        pub by_after: Option<XmlPassingBy>,
        pub column_list: XmlTableColumnList,
    }
}

recursa::ast_node! {
    /// Mandatory `PASSING` clause with an optional `BY` mode.
    #[derive(Debug)]
    #[prefix(PASSING)]
    pub struct XmlTablePassing {
        pub by: Option<XmlPassingBy>,
        pub doc: boxed!(crate::ast::shared::expr::CExpr),
    }
}

recursa::ast_node! {
    /// The `XMLTABLE ( ... )` construct.
    #[derive(Debug)]
    #[meta(docs = "functions-xml-processing-xmltable")]
    pub struct XmlTable {
        #[prefix(XMLTABLE LPAREN)]
        #[suffix(RPAREN)]
        pub inner: XmlTableInner,
    }
}

recursa::ast_node! {
    /// `XMLTABLE(...)` as a table reference, with an optional table alias.
    #[derive(Debug)]
    pub struct XmlTableRef {
        pub table: XmlTable,
        pub alias: Option<TableAlias>,
    }
}

// --- ROWS FROM (...) table reference ---

recursa::ast_node! {
    /// `AS ( col type [, ...] )` column-definition list on a `ROWS FROM` item.
    #[derive(Debug)]
    #[prefix(AS LPAREN)]
    #[suffix(RPAREN)]
    pub struct RowsFromColDef {
        #[sep(COMMA)]
        pub columns: one_or_many!(FuncTableColumnDef),
    }
}

recursa::ast_node! {
    /// The function of a `rowsfrom_item`: gram.y:13891 `func_expr_windowless
    /// opt_col_def_list`. The two variants lead with disjoint words: a
    /// `COL_NAME` keyword is never a `func_application` name.
    #[derive(Debug)]
    pub enum RowsFromFunc {
        /// A `func_expr_common_subexpr`, held as an [`Expr`].
        Special(boxed!(crate::ast::shared::expr::FuncExprCommonSubexpr)),
        /// A `json_aggregate_func`.
        // Added in 16: see `JsonAggregateFunc`.
        #[config(since = pg16)]
        JsonAggregate(boxed!(crate::ast::shared::expr::JsonAggregateFunc)),
        Func(FunctionApplicationExpr),
    }
}

recursa::ast_node! {
    /// One function entry of a `ROWS FROM (...)` list: a function call with an
    /// optional `AS (coldef, ...)` column-definition list.
    #[derive(Debug)]
    pub struct RowsFromItem {
        pub func: RowsFromFunc,
        pub coldef: Option<RowsFromColDef>,
    }
}

recursa::ast_node! {
    /// `ROWS FROM ( func [, ...] ) [WITH ORDINALITY] [alias]` — the multi-function
    /// table reference, evaluating several set-returning functions in parallel.
    #[derive(Debug)]
    #[meta(docs = "sql-from: function_name")]
    pub struct RowsFromRef {
        pub items: RowsFromItemList,
        #[presence(WITH ORDINALITY)]
        pub ordinality: bool,
        pub alias: Option<FuncTableAlias>,
    }
}

recursa::ast_node! {
    /// The parenthesized function list inside `ROWS FROM`.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(ROWS FROM LPAREN)]
    #[suffix(RPAREN)]
    pub struct RowsFromItemList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(RowsFromItem),
    );
}

recursa::ast_node! {
    /// Function/table name admission used in FROM.
    ///
    /// The unqualified name is an identifier or an unreserved keyword, which
    /// can name a relation and a function. A `type_func_name_keyword` names
    /// only a function ([`KeywordFuncTableRef`]), and a `col_name_keyword` only
    /// a relation ([`ColNameTableRef`]). Qualified names retain PostgreSQL's
    /// ordinary `ColId` admission.
    ///
    /// A relation name is gram.y `qualified_name`, whose action rejects a
    /// name of more than three parts (issue #50), so the dotted arm has at
    /// most three. A function name of four parts or more is
    /// [`LongFunctionTableRef`], which takes only the function tail.
    #[derive(Debug)]
    pub enum TableFunctionName {
        Qualified(NamedTableQualifiedName),
        Name(crate::tokens::table_function_name),
    }
}

recursa::ast_node! {
    /// `name.name` or `name.name.name`: the dotted arm of
    /// [`TableFunctionName`], gram.y `ColId indirection` of `qualified_name`
    /// and of `func_name`, with at most three parts.
    #[derive(Debug)]
    pub struct NamedTableQualifiedName {
        pub first: crate::tokens::ColId,
        pub second: crate::ast::shared::expr::FuncCallNamePart,
        pub third: Option<crate::ast::shared::expr::FuncCallNamePart>,
    }
}

recursa::ast_node! {
    /// A function in FROM whose name has four parts or more: gram.y
    /// `func_table` with a `func_name` that no `qualified_name` can be, so
    /// only the function tail can follow it.
    #[derive(Debug)]
    pub struct LongFunctionTableRef {
        pub name: LongFuncCallName,
        pub tail: NamedFunctionTableTail,
    }
}

recursa::ast_node! {
    /// A dotted `func_name` of four parts or more.
    #[derive(Debug)]
    pub struct LongFuncCallName {
        pub first: crate::tokens::ColId,
        pub second: crate::ast::shared::expr::FuncCallNamePart,
        pub third: crate::ast::shared::expr::FuncCallNamePart,
        pub fourth: crate::ast::shared::expr::FuncCallNamePart,
        pub more: zero_or_many!(crate::ast::shared::expr::FuncCallNamePart),
    }
}

recursa::ast_node! {
    /// Identifier-led FROM source. PostgreSQL's callable-name admission covers
    /// ordinary identifiers and every qualified `ColId` name. Parsing that name
    /// once lets `(`, `*`, an alias, or the absence of a suffix select the source
    /// shape without comparing arbitrarily long dotted names.
    #[derive(Debug)]
    pub struct NamedTableRef {
        pub name: TableFunctionName,
        pub tail: Option<NamedTableRefTail>,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum NamedTableRefTail {
        Function(boxed!(NamedFunctionTableTail)),
        Inherited(NamedInheritedTail),
        Alias(SampledTableAlias),
        /// `TABLESAMPLE ...` with no alias before it.
        Sample(boxed!(TableSampleClause)),
    }
}

recursa::ast_node! {
    /// Function-call tail after the shared function/table name.
    #[derive(Debug)]
    pub struct NamedFunctionTableTail {
        pub application: FunctionCallApplication,
        #[presence(WITH ORDINALITY)]
        pub ordinality: bool,
        pub alias: Option<FuncTableAlias>,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct NamedInheritedTail {
        pub star: SelectStar,
        pub alias: Option<PlainTableAlias>,
        pub tablesample: Option<boxed!(TableSampleClause)>,
    }
}

recursa::ast_node! {
    /// `ONLY name [alias]`, separated from identifier-led sources by its required
    /// keyword.
    #[derive(Debug)]
    #[meta(docs = "sql-from: table_name")]
    pub struct OnlyTableRef {
        pub only: SelectOnly,
        pub name: OnlyRelationName,
        pub alias: Option<PlainTableAlias>,
        pub tablesample: Option<boxed!(TableSampleClause)>,
    }
}

recursa::ast_node! {
    /// gram.y `extended_relation_expr: ONLY qualified_name | ONLY '('
    /// qualified_name ')'`.
    #[derive(Debug)]
    pub enum OnlyRelationName {
        Parens(crate::ast::shared::names::ParenthesizedQualifiedName),
        Plain(QualifiedName),
    }
}

recursa::ast_node! {
    /// gram.y `opt_alias_clause tablesample_clause` after a relation name: the
    /// alias, then the sample that only a relation can have.
    #[derive(Debug)]
    pub struct SampledTableAlias {
        pub alias: PlainTableAlias,
        pub tablesample: Option<boxed!(TableSampleClause)>,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum SelectOnly {
        #[token(ONLY)]
        Value,
    }
}

recursa::ast_node! {
    /// An unqualified `COL_NAME` keyword used as a relation name. These are the
    /// only valid table-name starters not covered by `TableFunctionName`; keeping them
    /// relation-only prevents XML/JSON special forms from re-entering the generic
    /// function-table grammar.
    #[derive(Debug)]
    pub enum ColNameTableName {
        #[token(VALUES)]
        Values,
        #[token(BIGINT)]
        Bigint,
        #[token(CHAR)]
        Char,
        #[token(DEC)]
        Dec,
        #[token(DECIMAL)]
        Decimal,
        #[token(FLOAT)]
        Float,
        #[token(NATIONAL)]
        National,
        #[token(NCHAR)]
        Nchar,
        #[token(REAL)]
        Real,
        #[token(SMALLINT)]
        Smallint,
        #[token(TREAT)]
        Treat,
        // `json` is `COL_NAME` from 17 (research, PostgreSQL 17, "Keywords"). In 16
        // it is unreserved, so `TableFunctionName` admits it.
        #[config(since = pg17)]
        #[token(JSON)]
        Json,
        // Added in 17: research, PostgreSQL 17, "Keywords".
        #[config(since = pg17)]
        #[token(JSON_VALUE)]
        JsonValue,
        // Added in 17: research, PostgreSQL 17, "Keywords".
        #[config(since = pg17)]
        #[token(JSON_QUERY)]
        JsonQuery,
        // Added in 17: research, PostgreSQL 17, "Keywords".
        #[config(since = pg17)]
        #[token(JSON_EXISTS)]
        JsonExists,
        // Added in 16: research, PostgreSQL 16, "Keywords".
        #[config(since = pg16)]
        #[token(JSON_OBJECT)]
        JsonObject,
        // Added in 16: research, PostgreSQL 16, "Keywords".
        #[config(since = pg16)]
        #[token(JSON_ARRAY)]
        JsonArray,
        // Added in 16: research, PostgreSQL 16, "Keywords".
        #[config(since = pg16)]
        #[token(JSON_OBJECTAGG)]
        JsonObjectAgg,
        // Added in 16: research, PostgreSQL 16, "Keywords".
        #[config(since = pg16)]
        #[token(JSON_ARRAYAGG)]
        JsonArrayAgg,
        // Added in 17: research, PostgreSQL 17, "Keywords".
        #[config(since = pg17)]
        #[token(JSON_SERIALIZE)]
        JsonSerialize,
        // Added in 17: research, PostgreSQL 17, "Keywords".
        #[config(since = pg17)]
        #[token(JSON_SCALAR)]
        JsonScalar,
        // Added in 17: research, PostgreSQL 17, "Keywords".
        #[config(since = pg17)]
        #[token(JSON_TABLE)]
        JsonTable,
        // From 17, `merge_action` is a COL_NAME keyword: research, PostgreSQL
        // 17, "Keywords". Before 17 `TableFunctionName` takes the word, so the
        // gate only moves it and records no version.
        #[cfg(feature = "since-pg17")]
        #[token(MERGE_ACTION)]
        MergeAction,
        #[token(BOOLEAN)]
        Boolean,
        #[token(INT)]
        Int,
        #[token(SETOF)]
        Setof,
        #[token(EXISTS)]
        Exists,
        #[token(ROW)]
        Row,
        #[token(INTEGER)]
        Integer,
        #[token(NUMERIC)]
        Numeric,
        #[token(VARCHAR)]
        Varchar,
        #[token(BETWEEN)]
        Between,
        #[token(TIMESTAMP)]
        Timestamp,
        #[token(TIME)]
        Time,
        #[token(NONE)]
        None,
        #[token(XMLELEMENT)]
        XmlElement,
        #[token(XMLATTRIBUTES)]
        XmlAttributes,
        #[token(XMLFOREST)]
        XmlForest,
        #[token(XMLPI)]
        XmlPi,
        #[token(OUT)]
        Out,
        #[token(INOUT)]
        InOut,
        #[token(TRIM)]
        Trim,
        #[token(SUBSTRING)]
        Substring,
        #[token(POSITION)]
        Position,
        #[token(OVERLAY)]
        Overlay,
        #[token(EXTRACT)]
        Extract,
        #[token(GROUPING)]
        Grouping,
        #[token(COALESCE)]
        Coalesce,
        #[token(GREATEST)]
        Greatest,
        #[token(LEAST)]
        Least,
        #[token(NULLIF)]
        NullIf,
        #[token(NORMALIZE)]
        Normalize,
        #[token(XMLCONCAT)]
        XmlConcat,
        #[token(INTERVAL)]
        Interval,
        #[token(PRECISION)]
        Precision,
        #[token(BIT)]
        Bit,
        #[token(CHARACTER)]
        Character,
        #[token(XMLSERIALIZE)]
        XmlSerialize,
        #[token(XMLROOT)]
        XmlRoot,
        #[token(XMLEXISTS)]
        XmlExists,
        #[token(XMLTABLE)]
        XmlTable,
        #[token(XMLPARSE)]
        XmlParse,
        #[token(XMLNAMESPACES)]
        XmlNamespaces,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct ColNameTableRef {
        pub name: ColNameTableName,
        pub tail: Option<ColNameTableTail>,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum ColNameTableTail {
        Inherited(NamedInheritedTail),
        Alias(SampledTableAlias),
        /// `TABLESAMPLE ...` with no alias before it.
        Sample(boxed!(TableSampleClause)),
    }

}

recursa::ast_node! {
    /// A single table reference (no joins). Used as building block for JoinTableRef.
    ///
    /// Keyword-led special forms have distinct FIRST sets. Identifier-led table,
    /// inherited-table, alias, and function-application forms share one
    /// [`NamedTableRef`] prefix and select their continuation after the name.
    #[derive(Debug)]
    pub enum SimpleTableRef {
        Lateral(boxed!(LateralRef)),
        // Added in 17: see `JsonTableRef`.
        #[config(since = pg17)]
        JsonTable(boxed!(JsonTableRef)),
        XmlTable(boxed!(XmlTableRef)),
        RowsFrom(boxed!(RowsFromRef)),
        /// `CAST(expr AS type) [alias]`, `COLLATION FOR (expr) [alias]`. Each
        /// special form is keyword-led, giving it distinct LR actions from
        /// `Func` and `Table`.
        SpecialFunc(boxed!(SpecialFuncTableRef)),
        /// A function whose name is a keyword, such as `left(...)`.
        KeywordFunc(boxed!(KeywordFuncTableRef)),
        Paren(boxed!(ParenTableRef)),
        Only(boxed!(OnlyTableRef)),
        ColName(boxed!(ColNameTableRef)),
        /// A function whose name has four parts or more. It shares its first
        /// three name parts with `Named` and takes the `.` after the third.
        LongFunction(boxed!(LongFunctionTableRef)),
        Named(boxed!(NamedTableRef)),
    }
}

recursa::ast_node! {
    /// Join head, including the required JOIN keyword.
    ///
    /// Every alternative is non-nullable. This lets plain JOIN participate in the
    /// same deterministic prefix decision as its qualified forms.
    #[derive(Debug)]
    #[meta(docs = "sql-from: join_type")]
    pub enum JoinType {
        #[token(LEFT OUTER JOIN)]
        LeftOuter,
        #[token(LEFT JOIN)]
        Left,
        #[token(RIGHT OUTER JOIN)]
        RightOuter,
        #[token(RIGHT JOIN)]
        Right,
        #[token(FULL OUTER JOIN)]
        FullOuter,
        #[token(FULL JOIN)]
        Full,
        #[token(INNER JOIN)]
        Inner,
        #[token(JOIN)]
        Plain,
    }
}

recursa::ast_node! {
    /// JOIN condition: ON expr or USING (col, ...)
    #[derive(Debug)]
    pub enum JoinCondition {
        On(JoinOn),
        Using(JoinUsing),
    }
}

recursa::ast_node! {
    /// ON condition for JOIN
    #[derive(Debug)]
    #[meta(docs = "sql-from: ON join_condition")]
    pub struct JoinOn {
        #[prefix(ON)]
        pub condition: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `AS alias` suffix on a JOIN ... USING column list.
    ///
    /// gram.y `opt_alias_clause_for_join_using` is `AS ColId | /*EMPTY*/`: there
    /// is no bare-identifier spelling here, unlike every other alias position.
    /// Keeping `AS` mandatory is what lets a following `JOIN` (or `LEFT`,
    /// `NATURAL`, ...) continue the join chain instead of being taken as the
    /// alias name — those words are `type_func_name` keywords, which a bare
    /// `Ident` would admit.
    #[derive(Debug)]
    #[prefix(AS)]
    #[meta(docs = "sql-from: USING ( join_column")]
    pub struct JoinUsingAlias {
        /// gram.y `USING '(' name_list ')' opt_alias_clause`: `AS ColId`.
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// Parenthesized comma-separated column list in a JOIN USING clause.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct JoinUsingColumns(
        /// gram.y `name_list`: one or more `ColId`.
        #[deref]
        #[sep(COMMA)]
        pub one_or_many!(crate::tokens::ColId),
    );
}

recursa::ast_node! {
    /// USING clause for JOIN: `USING (col, ...) [AS alias]`
    #[derive(Debug)]
    #[prefix(USING)]
    #[meta(docs = "sql-from: USING ( join_column")]
    pub struct JoinUsing {
        pub columns: JoinUsingColumns,
        pub alias: Option<JoinUsingAlias>,
    }
}

recursa::ast_node! {
    /// A single join suffix:
    /// `[NATURAL] [LEFT|RIGHT|FULL|INNER|CROSS] [OUTER] JOIN table [ON expr | USING (...)]`.
    ///
    /// `OUTER` is optional after `LEFT`/`RIGHT`/`FULL`; the exact JoinType variants
    /// keep those longer spellings deterministic without admitting it after INNER
    /// or CROSS.
    #[derive(Debug)]
    #[allow(
        clippy::large_enum_variant,
        reason = "keep the public parser AST variants inline and source-compatible"
    )]
    pub enum JoinSuffix {
        /// `CROSS JOIN table_ref` and `NATURAL [join_type] JOIN table_ref`.
        Unqualified(UnqualifiedJoin),
        /// `[join_type] JOIN table_ref join_qual`.
        Qualified(QualifiedJoin),
    }
}

recursa::ast_node! {
    /// gram.y `joined_table`'s forms without a `join_qual`. Its precedence
    /// declaration `%left JOIN CROSS LEFT FULL RIGHT INNER_P NATURAL` makes a
    /// chain of them left-associative (`a CROSS JOIN b CROSS JOIN c` is
    /// `(a CROSS JOIN b) CROSS JOIN c`), so the right operand is one table
    /// reference and never a join; a parenthesized join is a
    /// the parenthesized `SimpleTableRef` variants.
    #[derive(Debug)]
    pub struct UnqualifiedJoin {
        pub kind: UnqualifiedJoinKind,
        pub table: SimpleTableRef,
    }
}

recursa::ast_node! {
    /// `CROSS JOIN` or `NATURAL [join_type] JOIN`.
    #[derive(Debug)]
    #[meta(docs = "sql-from: CROSS JOIN; sql-from: NATURAL")]
    pub enum UnqualifiedJoinKind {
        #[token(CROSS JOIN)]
        Cross,
        Natural(NaturalJoin),
    }
}

recursa::ast_node! {
    /// `NATURAL [join_type] JOIN` — gram.y `NATURAL join_type JOIN | NATURAL JOIN`.
    #[derive(Debug)]
    #[meta(docs = "sql-from: NATURAL")]
    pub struct NaturalJoin {
        #[prefix(NATURAL)]
        pub join_type: JoinType,
    }
}

recursa::ast_node! {
    /// gram.y `table_ref join_type JOIN table_ref join_qual` and `table_ref JOIN
    /// table_ref join_qual`: the qualification is required, so `a JOIN b JOIN c
    /// ON x ON y` nests to the right (the inner join must own an `ON` before the
    /// outer one can) and `a JOIN b` alone is rejected, as PostgreSQL rejects it.
    /// PostgreSQL assigns an unparenthesized joined table recursively to the
    /// right operand, preserving each condition at the grammar level that owns
    /// it.
    #[derive(Debug)]
    pub struct QualifiedJoin {
        pub join_type: JoinType,
        pub table: boxed!(TableRef),
        pub condition: JoinCondition,
    }
}

recursa::ast_node! {
    /// TABLESAMPLE clause: `TABLESAMPLE method (args) [REPEATABLE (seed)]`.
    ///
    /// gram.y attaches it to one `table_ref` form only, gram.y:13451
    /// `relation_expr opt_alias_clause tablesample_clause`: a table name, with
    /// `*` or `ONLY` or an alias, and never a subquery, a function, a
    /// parenthesized join, `LATERAL` or `ROWS FROM`. So the relation forms hold
    /// it ([`NamedTableRefTail`], [`ColNameTableTail`], [`NamedInheritedTail`],
    /// [`OnlyTableRef`]) and [`TableRef`] does not. It follows the alias, and a
    /// join operand takes it because the operand is a `table_ref`.
    #[derive(Debug)]
    #[meta(docs = "sql-from: TABLESAMPLE sampling_method")]
    pub struct TableSampleClause {
        /// gram.y `func_name`: the method may be schema-qualified.
        #[prefix(TABLESAMPLE)]
        pub method: crate::ast::shared::expr::FuncCallName,
        /// gram.y `tablesample_clause: TABLESAMPLE func_name '(' expr_list ')'`.
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub args: TableSampleArgs,
        pub repeatable: Option<TableSampleRepeatable>,
    }
}

recursa::ast_node! {
    /// gram.y `expr_list`: one or more expressions.
    #[derive(Debug, derive_more :: Deref)]
    pub struct TableSampleArgs(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(Expr),
    );
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-from: TABLESAMPLE sampling_method")]
    pub struct TableSampleRepeatable {
        #[prefix(REPEATABLE LPAREN)]
        #[suffix(RPAREN)]
        pub seed: Expr,
    }
}

recursa::ast_node! {
    /// A table reference that may have zero or more JOIN suffixes.
    #[derive(Debug)]
    #[meta(docs = "queries-from")]
    pub struct TableRef {
        pub base: SimpleTableRef,
        /// Each join starts a line when the table reference is too wide for one
        /// line.
        #[pretty(break_before = soft)]
        pub joins: zero_or_many!(JoinSuffix),
    }
}

recursa::ast_node! {
    /// WHERE-clause body: either a normal expression or the cursor-current
    /// row filter `CURRENT OF cursor_name` (used by positioned UPDATE/DELETE).
    ///
    /// Variant ordering: `CurrentOf` must come before `Expr` since `CURRENT`
    /// is a specific keyword lead-in.
    #[derive(Debug)]
    #[allow(
        clippy::large_enum_variant,
        reason = "keep the public parser AST variants inline and source-compatible"
    )]
    pub enum WhereCondition {
        CurrentOf(WhereCurrentOf),
        Expr(Expr),
    }
}

recursa::ast_node! {
    /// `CURRENT OF cursor_name` filter.
    #[derive(Debug)]
    #[meta(docs = "sql-update: cursor_name")]
    pub struct WhereCurrentOf {
        #[prefix(CURRENT OF)]
        pub cursor: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// gram.y `where_or_current_clause` (REL_17_11 13915-13928): `WHERE
    /// expr` or `WHERE CURRENT OF cursor`. Only UPDATE and DELETE take it.
    #[derive(Debug)]
    pub struct WhereOrCurrentClause {
        #[prefix(WHERE)]
        pub condition: WhereCondition,
    }
}

recursa::ast_node! {
    /// gram.y `where_clause: WHERE a_expr` (REL_17_11 13909). `CURRENT OF`
    /// is only in [`WhereOrCurrentClause`], so `SELECT WHERE CURRENT OF c`
    /// is a syntax error (issue #59).
    #[derive(Debug)]
    #[meta(docs = "sql-where")]
    pub struct WhereClause {
        /// A condition too wide for one line breaks before each `AND` and `OR`
        /// ([`Expr`]).
        #[prefix(WHERE)]
        pub condition: Expr,
    }
}

recursa::ast_node! {
    /// gram.y:16498 `qual_all_Op: all_Op | OPERATOR '(' any_operator ')'`, the
    /// operator of `sortby: a_expr USING qual_all_Op` (gram.y:13095).
    ///
    /// `all_Op` is `Op | MathOp`, so every operator spelling is legal here,
    /// `+`, `=` and `<>` included. Whether the operator orders anything is
    /// for parse analysis: PostgreSQL parses `ORDER BY x USING +` and then
    /// reports "operator + is not a valid ordering operator".
    ///
    /// Variant ordering: `Decorated` leads with `OPERATOR`, `Plain` with an
    /// operator token.
    #[derive(Debug)]
    pub enum UsingOp {
        Decorated(crate::ast::shared::expr::DecoratedOperator),
        Plain(crate::ast::shared::names::OperatorName),
    }
}

recursa::ast_node! {
    /// USING clause in ORDER BY: `USING op`
    #[derive(Debug)]
    pub struct UsingClause {
        #[prefix(USING)]
        pub op: UsingOp,
    }
}

recursa::ast_node! {
    /// Sort direction: ASC or DESC.
    #[derive(Debug)]
    pub enum SortDir {
        #[token(ASC)]
        Asc,
        #[token(DESC)]
        Desc,
    }
}

recursa::ast_node! {
    /// NULLS FIRST or NULLS LAST.
    #[derive(Debug)]
    pub enum NullsOrder {
        #[token(NULLS FIRST)]
        First,
        #[token(NULLS LAST)]
        Last,
    }
}

recursa::ast_node! {
    /// A single ORDER BY item, gram.y:13095 `sortby: a_expr USING qual_all_Op
    /// opt_nulls_order | a_expr opt_asc_desc opt_nulls_order`.
    ///
    /// The order is `ASC`, `DESC` or `USING op`, one of them at most: `ORDER
    /// BY x ASC USING <` is a syntax error.
    #[derive(Debug)]
    #[meta(docs = "sql-orderby")]
    pub struct OrderByItem {
        pub expr: Expr,
        pub order: Option<SortOrder>,
        pub nulls: Option<NullsOrder>,
    }
}

recursa::ast_node! {
    /// How a `sortby` orders: `opt_asc_desc`'s two words, or `USING
    /// qual_all_Op`.
    ///
    /// Variant ordering: the three lead with `ASC`, `DESC` and `USING`.
    #[derive(Debug)]
    pub enum SortOrder {
        Dir(SortDir),
        Using(UsingClause),
    }
}

recursa::ast_node! {
    /// ORDER BY clause: `ORDER BY item [, item ...]`.
    #[derive(Debug)]
    #[prefix(ORDER BY)]
    #[meta(docs = "sql-orderby")]
    pub struct OrderByClause {
        /// gram.y `sortby_list`: one or more items. A list too wide for the
        /// line puts each item on its own line, one level in.
        #[sep(COMMA)]
        #[pretty(group = consistent, indent, break_before = soft)]
        pub items: one_or_many!(OrderByItem),
    }
}

recursa::ast_node! {
    /// `OFFSET select_offset_value`, the first arm of PostgreSQL's
    /// `offset_clause` (REL_17_11 gram.y 13212).
    #[derive(Debug)]
    pub struct OffsetCount {
        #[prefix(OFFSET)]
        pub count: Expr,
    }
}

recursa::ast_node! {
    /// `OFFSET select_fetch_first_value row_or_rows`, the second arm of
    /// PostgreSQL's `offset_clause` (REL_17_11 gram.y 13215). The count is a
    /// `c_expr` or a signed constant, so `OFFSET 1 + 1 ROWS` is a syntax error
    /// and `OFFSET (1 + 1) ROWS` is not.
    #[derive(Debug)]
    pub struct OffsetRows {
        #[prefix(OFFSET)]
        pub count: FetchFirstValue,
        pub row_or_rows: FetchRowOrRows,
    }
}

recursa::ast_node! {
    /// PostgreSQL's `offset_clause`. Only the token after the count tells
    /// the two arms apart.
    #[derive(Debug)]
    #[meta(docs = "sql-limit")]
    pub enum OffsetClause {
        Rows(OffsetRows),
        Count(OffsetCount),
    }
}

recursa::ast_node! {
    /// `'+' I_or_F_const` or `'-' I_or_F_const`, the signed arms of
    /// PostgreSQL's `select_fetch_first_value` (REL_17_11 gram.y 13250). The
    /// sign takes only a constant: `OFFSET -x ROWS` is a syntax error.
    ///
    /// The sign is part of each variant, not a node of its own: after
    /// `OFFSET +` the parser cannot yet tell this arm from an `a_expr`, so it
    /// cannot reduce a sign node there.
    #[derive(Debug)]
    pub enum SignedFetchConst {
        Pos(#[prefix(PLUS)] crate::ast::shared::numbers::UnsignedNumberLit),
        Neg(#[prefix(MINUS)] crate::ast::shared::numbers::UnsignedNumberLit),
    }
}

recursa::ast_node! {
    /// PostgreSQL's `select_fetch_first_value`: `c_expr`, or a signed
    /// constant (REL_17_11 gram.y 13248).
    // A large variant: boxing it would change the AST of a published crate.
    #[allow(clippy::large_enum_variant)]
    #[derive(Debug)]
    pub enum FetchFirstValue {
        Signed(SignedFetchConst),
        Value(crate::ast::shared::expr::CExpr),
    }
}

recursa::ast_node! {
    /// LIMIT clause: `LIMIT { expr | ALL }`
    #[derive(Debug)]
    #[meta(docs = "sql-limit")]
    pub struct LimitClause {
        #[prefix(LIMIT)]
        pub count: LimitCount,
    }
}

recursa::ast_node! {
    /// gram.y `select_limit_value: a_expr | ALL`. `LIMIT ALL` is no limit, as
    /// `LIMIT NULL` is.
    // A large variant: a box would cost each `LIMIT` an allocation.
    #[allow(clippy::large_enum_variant)]
    #[derive(Debug)]
    pub enum LimitCount {
        #[token(ALL)]
        All,
        Value(Expr),
    }
}

recursa::ast_node! {
    /// `FIRST` or `NEXT` keyword in FETCH clause.
    #[derive(Debug)]
    pub enum FetchFirstOrNext {
        #[token(FIRST)]
        First,
        #[token(NEXT)]
        Next,
    }
}

recursa::ast_node! {
    /// `ROW` or `ROWS` keyword in FETCH clause.
    #[derive(Debug)]
    pub enum FetchRowOrRows {
        #[token(ROWS)]
        Rows,
        #[token(ROW)]
        Row,
    }
}

recursa::ast_node! {
    /// `ONLY` or `WITH TIES` — FETCH clause termination mode.
    ///
    /// `WithTies` declared first since it's longer and both start after a keyword.
    #[derive(Debug)]
    pub enum FetchMode {
        #[token(WITH TIES)]
        WithTies,
        #[token(ONLY)]
        Only,
    }
}

recursa::ast_node! {
    /// FETCH without count: `{ ROW | ROWS } { ONLY | WITH TIES }`.
    #[derive(Debug)]
    pub struct FetchNoCount {
        pub row_or_rows: FetchRowOrRows,
        pub mode: FetchMode,
    }
}

recursa::ast_node! {
    /// FETCH with count: `select_fetch_first_value { ROW | ROWS } { ONLY |
    /// WITH TIES }` (REL_17_11 gram.y 13186-13213). The count is a `c_expr`
    /// or a signed constant, so `FETCH FIRST 1 + 1 ROWS ONLY` is a syntax
    /// error and `FETCH FIRST (1 + 1) ROWS ONLY` is not.
    #[derive(Debug)]
    pub struct FetchWithCount {
        pub count: boxed!(FetchFirstValue),
        pub row_or_rows: FetchRowOrRows,
        pub mode: FetchMode,
    }
}

recursa::ast_node! {
    /// Body of FETCH clause: either `{ ROW | ROWS } mode` (no count)
    /// or `expr { ROW | ROWS } mode` (with count).
    ///
    /// `NoCount` (peeks `ROW`/`ROWS`) must come first so it's tried before
    /// `WithCount` which would greedily consume `ROWS` as an identifier.
    #[derive(Debug)]
    pub enum FetchFirstBody {
        NoCount(FetchNoCount),
        WithCount(FetchWithCount),
    }
}

recursa::ast_node! {
    /// `FETCH { FIRST | NEXT } [count] { ROW | ROWS } { ONLY | WITH TIES }`
    #[derive(Debug)]
    #[meta(docs = "sql-limit")]
    pub struct FetchFirstClause {
        #[prefix(FETCH)]
        pub first_or_next: FetchFirstOrNext,
        pub body: FetchFirstBody,
    }
}

recursa::ast_node! {
    /// A limiting clause: `LIMIT expr` or `FETCH FIRST ...`. PostgreSQL's
    /// `select_limit` production admits at most one limiting clause per query,
    /// so `Offset` is deliberately not part of this enum.
    ///
    /// `FetchFirst` and `Limit` start on distinct keywords (`FETCH` vs `LIMIT`).
    #[derive(Debug)]
    #[allow(
        clippy::large_enum_variant,
        reason = "keep the public parser AST variants inline and source-compatible"
    )]
    pub enum LimitingClause {
        FetchFirst(FetchFirstClause),
        Limit(LimitClause),
    }
}

recursa::ast_node! {
    /// A limiting clause followed by an optional `OFFSET` clause.
    #[derive(Debug)]
    pub struct LimitThenOffset {
        pub limit: LimitingClause,
        #[pretty(break_before = soft)]
        pub offset: Option<boxed!(OffsetClause)>,
    }
}

recursa::ast_node! {
    /// An `OFFSET` clause followed by an optional limiting clause.
    #[derive(Debug)]
    pub struct OffsetThenLimit {
        pub offset: OffsetClause,
        #[pretty(break_before = soft)]
        pub limit: Option<boxed!(LimitingClause)>,
    }
}

recursa::ast_node! {
    /// The limit/offset tail of a query, restricted to the clause orders
    /// PostgreSQL's `select_limit` production accepts: a limiting clause with an
    /// optional `OFFSET` after it, or an `OFFSET` clause with an optional
    /// limiting clause after it. Duplicate same-kind clauses and `LIMIT` mixed
    /// with `FETCH FIRST` are structurally unrepresentable, and rendering
    /// preserves the written order via the variant.
    #[derive(Debug)]
    #[meta(docs = "sql-limit")]
    pub enum LimitOffsetClause {
        LimitOffset(LimitThenOffset),
        OffsetLimit(OffsetThenLimit),
    }
}

recursa::ast_node! {
    /// The limit and locking tails of a query, in the two orders gram.y's
    /// `select_no_parens` has (gram.y:12707-12715):
    ///
    /// ```text
    /// select_clause opt_sort_clause for_locking_clause opt_select_limit
    /// select_clause opt_sort_clause select_limit opt_for_locking_clause
    /// ```
    ///
    /// so `ORDER BY 1 FOR UPDATE LIMIT 1` and `ORDER BY 1 LIMIT 1 FOR UPDATE`
    /// are both queries, and `FOR UPDATE LIMIT 1 FOR SHARE` is not. The variant
    /// keeps the written order for rendering.
    ///
    /// Variant ordering: `LockingFirst` leads with `FOR`, `LimitFirst` with
    /// `LIMIT`, `OFFSET` or `FETCH`.
    #[derive(Debug)]
    pub enum LimitLockingClause {
        LockingFirst(LockingThenLimit),
        LimitFirst(LimitThenLocking),
    }
}

recursa::ast_node! {
    /// `for_locking_clause opt_select_limit`.
    #[derive(Debug)]
    pub struct LockingThenLimit {
        pub locking: ForLockingClause,
        #[pretty(break_before = soft)]
        pub limit_offset: Option<boxed!(LimitOffsetClause)>,
    }
}

recursa::ast_node! {
    /// `select_limit opt_for_locking_clause`.
    #[derive(Debug)]
    pub struct LimitThenLocking {
        pub limit_offset: boxed!(LimitOffsetClause),
        #[pretty(break_before = soft)]
        pub locking: Option<ForLockingClause>,
    }
}

recursa::ast_node! {
    /// gram.y:13362 `for_locking_clause: for_locking_items | FOR READ ONLY`.
    ///
    /// `for_locking_items` is a list with no separator (gram.y:13372): `FOR
    /// SHARE OF a FOR UPDATE OF b` holds two items, and PostgreSQL applies
    /// each one. `FOR READ ONLY` locks nothing; PostgreSQL reads it as no
    /// locking clause at all.
    ///
    /// Variant ordering: `ReadOnly` is three fixed tokens; an item's second
    /// token is never `READ`.
    #[derive(Debug)]
    #[meta(docs = "sql-for-update-share")]
    pub enum ForLockingClause {
        #[token(FOR READ ONLY)]
        ReadOnly,
        Items(one_or_many!(ForUpdateClause)),
    }
}

impl<'input> LimitLockingClause<'input> {
    /// The `select_limit` of either order.
    pub fn limit_offset(&self) -> Option<&LimitOffsetClause<'input>> {
        match self {
            Self::LockingFirst(tail) => tail.limit_offset.as_deref(),
            Self::LimitFirst(tail) => Some(&tail.limit_offset),
        }
    }

    /// The `for_locking_clause` of either order.
    pub fn locking(&self) -> Option<&ForLockingClause<'input>> {
        match self {
            Self::LockingFirst(tail) => Some(&tail.locking),
            Self::LimitFirst(tail) => tail.locking.as_ref(),
        }
    }
}

impl<'input> ForLockingClause<'input> {
    /// The locking items, in source order; none for `FOR READ ONLY`.
    pub fn items(&self) -> &[ForUpdateClause<'input>] {
        match self {
            Self::ReadOnly => &[],
            Self::Items(items) => items.as_slice(),
        }
    }
}

recursa::ast_node! {
    /// gram.y:13377 `for_locking_item: for_locking_strength locked_rels_list
    /// opt_nowait_or_skip`: FOR UPDATE / FOR SHARE / FOR NO KEY UPDATE / FOR KEY
    /// SHARE.
    #[derive(Debug)]
    #[meta(docs = "sql-for-update-share")]
    pub struct ForUpdateClause {
        #[prefix(FOR)]
        pub mode: LockingMode,
        /// Optional `OF table[, ...]` restricting the lock to a subset of the
        /// FROM-list entries (plain tables or table aliases).
        pub of: Option<ForUpdateOf>,
        /// Optional wait-behavior modifier: `NOWAIT` or `SKIP LOCKED`.
        pub wait: Option<ForUpdateWait>,
    }
}

recursa::ast_node! {
    /// `OF name[, ...]` in a `FOR UPDATE` locking clause.
    #[derive(Debug)]
    #[prefix(OF)]
    pub struct ForUpdateOf {
        /// gram.y:13396 `locked_rels_list: OF qualified_name_list`: one or more
        /// names, each a `qualified_name`. PostgreSQL's parse analysis rejects a
        /// qualified one ("FOR UPDATE must specify unqualified relation names"),
        /// and the grammar accepts it.
        ///
        /// `OF` is on the node, not on this field: on the list field it took the
        /// separator's place and `OF a, b` did not parse.
        #[sep(COMMA)]
        pub names: one_or_many!(crate::ast::shared::names::QualifiedName),
    }
}

recursa::ast_node! {
    /// `NOWAIT | SKIP LOCKED` suffix on a `FOR UPDATE` clause.
    ///
    /// Variant ordering: `SkipLocked` (two tokens) before `Nowait` (one token).
    #[derive(Debug)]
    #[meta(docs = "sql-for-update-share")]
    pub enum ForUpdateWait {
        #[token(SKIP LOCKED)]
        SkipLocked,
        #[token(NOWAIT)]
        Nowait,
    }
}

recursa::ast_node! {
    /// Lock strength for `SELECT ... FOR ...` locking clauses.
    ///
    /// Variant ordering: longer (`NO KEY UPDATE`, `KEY SHARE`) before shorter
    /// (`UPDATE`, `SHARE`) so longest-match wins.
    #[derive(Debug)]
    #[meta(docs = "sql-for-update-share")]
    pub enum LockingMode {
        #[token(NO KEY UPDATE)]
        NoKeyUpdate,
        #[token(KEY SHARE)]
        KeyShare,
        #[token(UPDATE)]
        Update,
        #[token(SHARE)]
        Share,
    }
}

recursa::ast_node! {
    /// GROUP BY clause: `GROUP BY item, ...` where each item is an expression
    /// or one of the grouping primitives (GROUPING SETS, ROLLUP, CUBE).
    #[derive(Debug)]
    #[prefix(GROUP BY)]
    #[meta(docs = "sql-groupby")]
    pub struct GroupByClause {
        /// Optional `DISTINCT` / `ALL` modifier (Postgres 16+).
        pub modifier: Option<GroupByModifier>,
        /// gram.y `group_by_list`: one or more items. A list too wide for the
        /// line puts each item on its own line, one level in.
        #[sep(COMMA)]
        #[pretty(group = consistent, indent, break_before = soft)]
        pub items: one_or_many!(GroupByItem),
    }
}

recursa::ast_node! {
    /// `GROUP BY [DISTINCT|ALL]` modifier.
    #[derive(Debug)]
    pub enum GroupByModifier {
        #[token(DISTINCT)]
        Distinct,
        #[token(ALL)]
        All,
    }
}

recursa::ast_node! {
    /// `GROUPING SETS ( item, ... )`.
    #[derive(Debug)]
    #[prefix(GROUPING SETS LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "queries-grouping-sets")]
    pub struct GroupingSetsItem {
        #[sep(COMMA)]
        pub groups: one_or_many!(boxed!(GroupByItem)),
    }
}

recursa::ast_node! {
    /// gram.y:13336 `rollup_clause: ROLLUP '(' expr_list ')'`, PostgreSQL's
    /// `GroupingSet` of kind `GROUPING_SET_ROLLUP`.
    ///
    /// `ROLLUP` is an unreserved keyword, so `rollup(a, b)` is also the
    /// spelling of a function call. gram.y settles it with `%nonassoc CUBE
    /// ROLLUP` below `'('` (gram.y:871-873, 13330-13334): as a
    /// `group_by_item` the word followed by `(` is always this clause. A
    /// parenthesized `(rollup(a, b))` and a qualified `s.rollup(a, b)` stay
    /// function calls, because neither starts a `group_by_item` with the word.
    #[derive(Debug)]
    #[prefix(ROLLUP LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "queries-grouping-sets")]
    pub struct RollupItem {
        #[sep(COMMA)]
        pub items: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// gram.y:13343 `cube_clause: CUBE '(' expr_list ')'`, PostgreSQL's
    /// `GroupingSet` of kind `GROUPING_SET_CUBE`. [`RollupItem`] describes how
    /// it wins over the function call of the same spelling.
    #[derive(Debug)]
    #[prefix(CUBE LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "queries-grouping-sets")]
    pub struct CubeItem {
        #[sep(COMMA)]
        pub items: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// A single element in a GROUP BY clause.
    ///
    /// gram.y:13315 `group_by_item: a_expr | empty_grouping_set | cube_clause |
    /// rollup_clause | grouping_sets_clause`. `Expr` also handles `(a, b)`
    /// row-style groupings.
    #[derive(Debug)]
    pub enum GroupByItem {
        GroupingSets(GroupingSetsItem),
        Rollup(RollupItem),
        Cube(CubeItem),
        Empty(EmptyGroupingSet),
        Expr(boxed!(Expr)),
    }
}

recursa::ast_node! {
    /// The empty grouping set `()`, used inside `GROUPING SETS` and also valid as
    /// a top-level grouping item.
    #[derive(Debug)]
    pub enum EmptyGroupingSet {
        #[token(LPAREN RPAREN)]
        Value,
    }
}

recursa::ast_node! {
    /// HAVING clause: `HAVING expr`
    #[derive(Debug)]
    #[meta(docs = "sql-having")]
    pub struct HavingClause {
        #[prefix(HAVING)]
        pub condition: Expr,
    }
}

recursa::ast_node! {
    /// A single named window definition: `name AS (inline_window_spec)`.
    #[derive(Debug)]
    #[meta(docs = "sql-window")]
    pub struct WindowDef {
        pub name: crate::tokens::ColId,
        #[prefix(AS LPAREN)]
        #[suffix(RPAREN)]
        pub spec: crate::ast::shared::expr::InlineWindowSpec,
    }
}

recursa::ast_node! {
    /// `WINDOW name AS (...)[, name AS (...), ...]` clause in SELECT.
    #[derive(Debug)]
    #[prefix(WINDOW)]
    #[meta(docs = "sql-window")]
    pub struct WindowClause {
        #[sep(COMMA)]
        pub defs: one_or_many!(WindowDef),
    }
}

recursa::ast_node! {
    /// The persistence keywords of `SELECT ... INTO`: gram.y
    /// `OptTempTableName`.
    #[derive(Debug)]
    #[meta(docs = "sql-selectinto: TEMPORARY or TEMP; sql-selectinto: UNLOGGED")]
    pub enum SelectIntoPersistence {
        #[token(TEMP)]
        Temp,
        #[token(TEMPORARY)]
        Temporary,
        #[token(LOCAL TEMPORARY)]
        LocalTemporary,
        #[token(LOCAL TEMP)]
        LocalTemp,
        #[token(GLOBAL TEMPORARY)]
        GlobalTemporary,
        #[token(GLOBAL TEMP)]
        GlobalTemp,
        #[token(UNLOGGED)]
        Unlogged,
    }
}

recursa::ast_node! {
    /// `INTO [[LOCAL|GLOBAL] {TEMP|TEMPORARY} | UNLOGGED] [TABLE] target` clause for the
    /// Postgres `SELECT ... INTO new_table` statement form: gram.y
    /// `into_clause: INTO OptTempTableName` (REL_17_11 gram.y 12979-13040).
    /// It has no access method (issue #57).
    #[derive(Debug)]
    #[prefix(INTO)]
    #[meta(docs = "sql-selectinto")]
    pub struct SelectIntoClause {
        pub persistence: Option<SelectIntoPersistence>,
        #[prefix(optional(TABLE))]
        pub target: crate::ast::shared::names::QualifiedName,
    }
}

recursa::ast_node! {
    /// `DISTINCT` or `DISTINCT ON (exprs)` qualifier on a SELECT.
    ///
    /// Variant ordering: `On` (longer, starts with `DISTINCT ON`) before `All`
    /// (just `DISTINCT`).
    #[derive(Debug)]
    pub enum SelectDistinct {
        On(SelectDistinctOn),
        #[token(DISTINCT)]
        All,
    }
}

/// Borrowed projection of a SELECT's optional DISTINCT qualifier.
#[derive(Debug)]
pub enum SelectDistinctRef<'view, 'input> {
    On(&'view SelectDistinctOn<'input>),
    All,
}

recursa::ast_node! {
    #[derive(Debug)]
    #[prefix(DISTINCT ON LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-distinct")]
    pub struct SelectDistinctOn {
        #[sep(COMMA)]
        pub exprs: one_or_many!(crate::ast::shared::expr::Expr),
    }
}

recursa::ast_node! {
    /// SELECT statement.
    ///
    /// The statement opens no group of its own: its clause breaks belong to the
    /// group of the query around it, so that `ORDER BY` and `LIMIT` break with
    /// `FROM` and `WHERE`. A query too wide for one line puts each clause on a
    /// line of its own, at the level of `SELECT`. The target list decides on its
    /// own whether it breaks after `SELECT` (see [`SelectTargetList`]).
    #[derive(Debug)]
    #[pretty(group = none)]
    #[prefix(SELECT)]
    #[meta(description = "Retrieve rows from tables and views.", docs = "sql-select")]
    pub struct SelectStmt {
        /// gram.y `simple_select: SELECT opt_all_clause opt_target_list ...`.
        /// `opt_target_list` is nullable, so a bare `SELECT` with no targets,
        /// no `INTO` and no `FROM` is a complete `simple_select` (`select;`).
        pub head: Option<SelectHead>,
        #[pretty(break_before = soft)]
        pub where_clause: Option<boxed!(WhereClause)>,
        #[pretty(break_before = soft)]
        pub group_by: Option<boxed!(GroupByClause)>,
        #[pretty(break_before = soft)]
        pub having: Option<boxed!(HavingClause)>,
        #[pretty(break_before = soft)]
        pub window: Option<boxed!(WindowClause)>,
    }
}

recursa::ast_node! {
    /// The DISTINCT ON, bare DISTINCT, or unqualified head of a SELECT statement.
    ///
    /// Each qualified alternative owns its fixed prefix directly. This keeps the
    /// prefix nonnullable while sharing the complete target grammar after it.
    #[derive(Debug)]
    #[pretty(group = none)]
    pub enum SelectHead {
        DistinctOn(SelectDistinctOnTargets),
        Distinct(SelectDistinctTargets),
        All(SelectAllTargets),
        Plain(SelectTargets),
    }
}

recursa::ast_node! {
    /// `ALL` followed by the optional SELECT targets: gram.y:12791 `SELECT
    /// opt_all_clause opt_target_list` with `opt_all_clause: ALL`
    /// (gram.y:13071). `ALL` is a noise word, and unlike `DISTINCT` it keeps
    /// the nullable `opt_target_list`: `SELECT ALL FROM t` and a bare `SELECT
    /// ALL` are complete.
    #[derive(Debug)]
    #[pretty(group = none)]
    #[prefix(ALL)]
    pub struct SelectAllTargets {
        pub targets: Option<SelectTargets>,
    }
}

recursa::ast_node! {
    /// A required `DISTINCT ON (...)` qualifier followed by the SELECT targets.
    ///
    /// gram.y `simple_select: SELECT distinct_clause target_list into_clause
    /// ...`: the list is `target_list`, not the nullable `opt_target_list` of
    /// the `opt_all_clause` form, so `SELECT DISTINCT ON (x) FROM t` is a
    /// syntax error.
    #[derive(Debug)]
    #[pretty(group = none)]
    #[meta(docs = "sql-distinct")]
    pub struct SelectDistinctOnTargets {
        pub qualifier: SelectDistinctOn,
        pub targets: SelectTargetList,
    }
}

recursa::ast_node! {
    /// A required bare `DISTINCT` prefix followed by the SELECT targets.
    ///
    /// The list is gram.y's `target_list`, as [`SelectDistinctOnTargets`]
    /// describes: `SELECT DISTINCT FROM t` is a syntax error (errors.sql).
    #[derive(Debug)]
    #[pretty(group = none)]
    #[prefix(DISTINCT)]
    #[meta(docs = "sql-distinct")]
    pub struct SelectDistinctTargets {
        pub targets: SelectTargetList,
    }
}

recursa::ast_node! {
    /// SELECT targets together with their optional INTO/FROM clauses.
    ///
    /// `INTO` and `FROM` are reserved exact prefixes for the zero-target
    /// PostgreSQL forms. Keeping those alternatives beside the required nonempty
    /// target list avoids a nullable expression-list decision on the same token:
    /// a target item can never start with either keyword, so the three
    /// alternatives stay disjoint on their first token.
    #[derive(Debug)]
    #[pretty(group = none)]
    pub enum SelectTargets {
        Into(SelectIntoTargets),
        Empty(FromClause),
        Items(SelectTargetList),
    }
}

recursa::ast_node! {
    /// A zero-target `SELECT INTO tbl [FROM ...]`.
    ///
    /// gram.y reaches this through the nullable `opt_target_list` followed by a
    /// present `into_clause`; `create_am.sql` exercises the spelling.
    #[derive(Debug)]
    #[pretty(group = none)]
    pub struct SelectIntoTargets {
        pub into: boxed!(SelectIntoClause),
        #[pretty(break_before = soft)]
        pub from_clause: Option<boxed!(FromClause)>,
    }
}

recursa::ast_node! {
    /// A nonempty SELECT target list and the clauses that immediately follow it.
    ///
    /// The Node opens no group: the breaks before `INTO` and `FROM` belong to
    /// the query, as the other clause breaks of [`SelectStmt`] do. The items
    /// have their own group. When they are too wide for the line, the list
    /// starts on the line after `SELECT` and puts each item on its own line,
    /// one level in.
    #[derive(Debug)]
    #[pretty(group = none)]
    #[meta(docs = "sql-select-list")]
    pub struct SelectTargetList {
        #[sep(COMMA)]
        #[pretty(group = consistent, indent, break_before = soft)]
        pub items: one_or_many!(SelectItem),
        #[pretty(break_before = soft)]
        pub into: Option<boxed!(SelectIntoClause)>,
        #[pretty(break_before = soft)]
        pub from_clause: Option<boxed!(FromClause)>,
    }
}

impl<'input> SelectStmt<'input> {
    /// Return an owned semantic projection of the optional DISTINCT qualifier.
    pub fn distinct(&self) -> Option<SelectDistinctRef<'_, 'input>> {
        match self.head.as_ref()? {
            SelectHead::DistinctOn(head) => Some(SelectDistinctRef::On(&head.qualifier)),
            SelectHead::Distinct(_) => Some(SelectDistinctRef::All),
            SelectHead::All(_) | SelectHead::Plain(_) => None,
        }
    }

    /// Return the nonempty target list of any SELECT-head form, or `None`
    /// for a zero-target `SELECT`, which only the head without `DISTINCT` has.
    pub fn target_list(&self) -> Option<&SelectTargetList<'input>> {
        match self.head.as_ref()? {
            SelectHead::DistinctOn(head) => Some(&head.targets),
            SelectHead::Distinct(head) => Some(&head.targets),
            SelectHead::All(_) | SelectHead::Plain(_) => match self.plain_targets()? {
                SelectTargets::Items(targets) => Some(targets),
                SelectTargets::Into(_) | SelectTargets::Empty(_) => None,
            },
        }
    }

    /// Return the targets of a head without `DISTINCT`, the only kind that
    /// has the zero-target forms.
    fn plain_targets(&self) -> Option<&SelectTargets<'input>> {
        match self.head.as_ref()? {
            SelectHead::All(head) => head.targets.as_ref(),
            SelectHead::Plain(targets) => Some(targets),
            SelectHead::DistinctOn(_) | SelectHead::Distinct(_) => None,
        }
    }

    /// Number of items in the SELECT list (zero if the list is empty,
    /// e.g. the regression-test form `SELECT FROM tbl`).
    pub fn item_count(&self) -> usize {
        self.target_list().map_or(0, |targets| targets.items.len())
    }

    /// Iterate over the SELECT items.
    pub fn items(&self) -> impl Iterator<Item = &SelectItem<'input>> {
        self.target_list()
            .map(|targets| targets.items.as_slice())
            .into_iter()
            .flatten()
    }

    /// Return the FROM clause from any target-list form.
    pub fn from_clause(&self) -> Option<&FromClause<'input>> {
        if let Some(targets) = self.target_list() {
            return targets.from_clause.as_deref();
        }
        match self.plain_targets()? {
            SelectTargets::Into(targets) => targets.from_clause.as_deref(),
            SelectTargets::Empty(from_clause) => Some(from_clause),
            SelectTargets::Items(_) => None,
        }
    }

    /// Return the `INTO` clause from any target-list form.
    pub fn into_clause(&self) -> Option<&SelectIntoClause<'input>> {
        if let Some(targets) = self.target_list() {
            return targets.into.as_deref();
        }
        match self.plain_targets()? {
            SelectTargets::Into(targets) => Some(&targets.into),
            SelectTargets::Empty(_) | SelectTargets::Items(_) => None,
        }
    }
}

recursa::ast_node! {
    /// One row of a `VALUES` list: gram.y `'(' expr_list ')'` of
    /// `values_clause` (REL_17_11 gram.y 12935).
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct ValuesRow {
        /// Breaks as the column list of an INSERT does.
        #[sep(COMMA)]
        pub values: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// VALUES body: `VALUES (expr, ...), (expr, ...)` — gram.y `values_clause`,
    /// which has at least one row. Can appear standalone or inside subqueries;
    /// the expression-level subquery forms share it, so `(VALUES (1))` has one
    /// row grammar wherever it occurs.
    #[derive(Debug)]
    #[prefix(VALUES)]
    #[meta(docs = "sql-values")]
    pub struct ValuesBody {
        /// When the rows are too wide for one line, each further row is on its
        /// own line, one level in.
        #[sep(COMMA)]
        #[pretty(indent)]
        pub rows: one_or_many!(ValuesRow),
    }
}
