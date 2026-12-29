//! The Analyzer: the walk over `pgtk-sql`'s arena AST that ties the resolution
//! algorithms together and records what they decide as Annotations.

use pgtk_catalog::{Builtin, Catalog};
use pgtk_sql::ast::Statement;
use pgtk_sql::ast::ddl::table::CreateTableBody;
use pgtk_sql::ast::dml::select::{
    Alias, ColNameTableTail, FromClause, NamedTableRefTail, PlainTableAlias, SelectHead,
    SelectItem, SelectStmt, SelectTargets, SimpleTableRef, TableFunctionName, WhereCondition,
};
use pgtk_sql::ast::dml::select::{
    FetchFirstValue, GroupByItem, LimitCount, LimitOffsetClause, LimitingClause, OffsetClause,
    OrderByClause,
};
#[cfg(feature = "since-pg17")]
use pgtk_sql::ast::dml::select::{
    JsonTableColumn, JsonTableColumnKind, JsonTableColumnList, JsonTableFormat, JsonTableInner,
    JsonTableRef, JsonTableTypedTail,
};
use pgtk_sql::ast::dml::values::{SelectClause, SetQuantifier};
use pgtk_sql::ast::session::set_reset::{ShowStmt, ShowTarget};

mod collate;
mod node_map;
mod utility_check;
use crate::analysis::NodeHandle;
use crate::analysis::{CollContext, Strength};
use collate::SublinkInfo;
use node_map::{NodeMap, NodeSet};
use pgtk_catalog::{BtreeStrategy, Collation};
use pgtk_sql::ast::shared::expr::DecoratedOperator;
use pgtk_sql::ast::shared::expr::IsNormalizedTail;
use pgtk_sql::ast::shared::expr::{
    ArrayElements, ArrayExpr, CaseBody, CastType, ExtractField, FunctionArgumentList, InContent,
    OverlayInner, SubstringInner, SubstringTail, TrimDir, TrimTail, TrimValuesRest,
};
use pgtk_sql::ast::shared::expr::{
    BitType, BoolTestKind, CastTypeHead, CharacterType, CharacterTypeName, DateTimeCastTypeName,
    Expr, FixedTypeCastFuncName, FloatPrecision, FuncArg, FunctionCallTail, GenericTypeName,
    IconstPrecision, IntervalCastTypeModifier, IntervalQualifier, NumericType,
    PrecisionSqlValueFuncName, Sconst, SqlValueFunction, StringLitSeq0, TimeZoneQualifier,
    TypeCastFunc, TypeNameAttr, TypeNameKeyword, UescapeString, UescapeSuffix,
    UnicodeStringLitWithEscape,
};
#[cfg(feature = "since-pg16")]
use pgtk_sql::ast::shared::expr::{
    FilterClause, JsonAggregateFunc, JsonArrayAggInner, JsonEncoding, JsonObjectAggInner,
};
use pgtk_sql::ast::shared::expr::{IntervalLitForm, TypeArray};
use pgtk_sql::ast::shared::names::QualifiedOperatorName;
use pgtk_sql::ident::{DEFAULT_UESCAPE, string_value};
use pgtk_sql::tokens::literal::AliasName;
use pgtk_sql::tokens::{ColId, NonReservedWord};
use recursa::Span;
use recursa::explorer::ExplorerNode;

use crate::analysis::RecordField;
use crate::analysis::{
    Analysis, ExprType, FunctionResolution, ResultColumn, ResultDescriptor, TargetEntry,
};
use crate::coerce::{Coercer, LiteralCheck};
use crate::consts::{LiteralKind, make_const};
use crate::diagnostic::{AnalyzeError, Diagnostic, NO_LOCATION, Result, unsupported};
use crate::func::{Decoration, FuncResolver, ObjectName, Projection, ResolvedFunc};
use crate::literal::LiteralValidator;
use crate::relation::{
    CteColumn, CteEntry, FIRST_NORMAL_OID, JoinType, NamespaceItem, Relations, RteKind, Scope, Var,
};
use crate::row_security::{Conflict, DmlEvent, QueryNode, QueryStack, SublinkPlace};
use crate::session::{Cursor, Placeholder, PreparedStatement, Session, SessionEffect};
use crate::settings::Settings;
use crate::typename::{TypeName, TypeNames, TypmodArg};
use crate::types::Typmod;
use crate::types::{TypeRef, Types};
use crate::value::{Coercion, CoercionContext, Form, Typed};
use pgtk_catalog::RelationKind;
use pgtk_catalog::{ArgMode, FunctionKind, PseudoType, RuleEvent, TypeCategory, TypeKind};
use pgtk_sql::TargetVersion;
use pgtk_sql::ast::cursor::declare::{CursorHold, CursorOption, DeclareStmt};
use pgtk_sql::ast::cursor::fetch::{CloseStmt, CloseTarget, FetchStmt, MoveStmt};
use pgtk_sql::ast::ddl::index::IndexTarget;
use pgtk_sql::ast::ddl::materialized_view::CreateMaterializedViewStmt;
use pgtk_sql::ast::ddl::procedure::CallStmt;
use pgtk_sql::ast::ddl::rule::{RuleActionStmt, RuleActions, RuleWithBody};
use pgtk_sql::ast::ddl::table::CtasSource;
use pgtk_sql::ast::dml::delete::{DeleteStmt, DeleteTableAlias};
use pgtk_sql::ast::dml::insert::{
    ConflictAction, ConflictTarget, ConflictTargetItem, OnConflictClause,
};
use pgtk_sql::ast::dml::insert::{InsertRest, InsertStmt, OverridingKind};
#[cfg(feature = "since-pg15")]
use pgtk_sql::ast::dml::merge::{
    InsertAction, MatchedAction, MatchedKind, MergeStmt, MergeTableAlias, NotMatchedAction,
    UpdateAction, WhenClause,
};
use pgtk_sql::ast::dml::select::{
    CubeItem, FetchFirstBody, FetchFirstClause, FetchMode, ForUpdateWait, GroupByModifier,
    OnlyRelationName, RollupItem, SortOrder, UsingClause, UsingOp,
};
use pgtk_sql::ast::dml::select::{
    ForLockingClause, ForUpdateClause, LimitLockingClause, LockingMode, TableSampleClause,
};
use pgtk_sql::ast::dml::select::{
    FuncTableAlias, FuncTableAliasAfterAs, FuncTableAliasColumnList, FuncTableAliasColumns,
    FuncTableColumnDef, RowsFromColDef, RowsFromFunc, RowsFromRef, SpecialFuncTableRef,
    SpecialTableFunc,
};
use pgtk_sql::ast::dml::select::{
    JoinCondition, JoinSuffix, JoinType as AstJoinType, JoinedTable, LateralBody, ParenJoinGroup,
    ParenTableRef, TableRef, UnqualifiedJoinKind,
};
use pgtk_sql::ast::dml::select::{SelectIntoClause, ValuesBody};
use pgtk_sql::ast::dml::select::{
    TableAlias, XmlNamespaceItem, XmlTableColumnKind, XmlTableColumnOption, XmlTableRef,
};
use pgtk_sql::ast::dml::select::{ValuesRow, WhereClause, WhereOrCurrentClause};
#[cfg(feature = "since-pg18")]
use pgtk_sql::ast::dml::update::ReturningOptionKind;
use pgtk_sql::ast::dml::update::{ReturningClause, SetAssignment, UpdateStmt, UpdateTableAlias};
use pgtk_sql::ast::dml::values::{QueryBody, Subquery, TableStmt};
use pgtk_sql::ast::session::set_reset::{
    GenericSetRest, GenericSetValue, VariableSetRest, VariableSetStmt,
};
use pgtk_sql::ast::shared::expr::{
    BetweenModifier, IndirectionEl, XmlElement, XmlElementTail, XmlExists, XmlExistsDocument,
    XmlForest, XmlNamedArg, XmlParse, XmlPi, XmlRoot, XmlRootVersion, XmlSerialize,
    XmlVersionValue,
};
use pgtk_sql::ast::shared::expr::{BracketSubscript, BracketSubscriptValue};
use pgtk_sql::ast::shared::expr::{FuncCallName, FunctionApplicationExpr};
use pgtk_sql::ast::shared::expr::{
    FunctionCallApplication, InlineWindowSpec, QuantifiedComparisonOperand,
    QuantifiedComparisonTail, QuantifiedLikeOperator, WindowFrameBody, WindowFrameClause,
    WindowFrameUnit, WindowSpec, WindowSpecBody, WithinGroupClause,
};
#[cfg(feature = "since-pg16")]
use pgtk_sql::ast::shared::expr::{
    JsonArray, JsonArrayArgs, JsonFormat, JsonKeyValue, JsonObject, JsonObjectLegacyArg,
    JsonReturning as JsonReturningClause, NullOrAbsent, WithOrWithout,
};
#[cfg(feature = "since-pg17")]
use pgtk_sql::ast::shared::expr::{
    JsonBehavior, JsonBehaviorClause, JsonConstructor, JsonExists, JsonPassing, JsonQuery,
    JsonQuotes, JsonScalar, JsonSerialize, JsonValue, JsonWrapper, KeepOrOmit,
};
use pgtk_sql::ast::shared::names::{AnyName, ParameterName, QualifiedName};
use pgtk_sql::ast::shared::names::{OnlyRelation, RelationExpr};
use pgtk_sql::ast::shared::with_clause::{CteDefinition, WithBody, WithClause, WithStatement};
use pgtk_sql::ast::shared::with_clause::{CycleClause, SearchDirection};
use pgtk_sql::ast::tcl::prepared::PreparableStmt;
use pgtk_sql::ast::tcl::prepared::{
    DeallocateStmt, DeallocateTarget, ExecuteStmt, PrepareStmt, PrepareStmtBody,
};
use pgtk_sql::ast::tcl::transaction::{
    CommitBody, RollbackAfterWork, RollbackBody, RollbackStmt, RollbackToClause,
};
use pgtk_sql::ast::utility::explain::{
    ExplainInput, ExplainOptValue, ExplainStmt, ExplainableStmt,
};
use pgtk_sql::tokens::literal::WindowRefNameIdent;
use pgtk_sql::tokens::literal::{ExtractFieldWord, RelationAliasName, UtilityOptionName};
use pgtk_sql::tokens::type_function_name;

/// The Analysis of one Statement, keyed by the [`NodeHandle`] of each node.
pub type StatementAnalysis = Analysis<NodeHandle, NodeHandle, NodeHandle, NodeHandle>;

/// Where a function call is written: an expression, or a `FROM` item.
#[derive(Clone, Copy, Debug)]
enum CallSite<'a> {
    Expr(&'a Expr<'a>),
    From(&'a FunctionCallApplication<'a>),
    /// The procedure of a CALL statement.
    Statement,
}

/// The alias of a subquery in FROM, as an `Option` of a reference. The grammar
/// requires the alias before 16, so the field is not an `Option` there.
#[cfg(feature = "since-pg16")]
macro_rules! subquery_alias {
    ($alias:expr) => {
        $alias.as_ref()
    };
}
#[cfg(not(feature = "since-pg16"))]
macro_rules! subquery_alias {
    ($alias:expr) => {
        Some(&$alias)
    };
}

/// The arena family of a parsed `pgtk-sql` Statement.
type StatementFamily =
    <Statement<'static> as recursa::__private::ArenaGeneratedParse<'static>>::Family;

/// The parsed statement Analysis reads: `pgtk-sql`'s arena parse of one
/// Statement, with spans.
pub type ParsedStatement<'input> = recursa::ArenaParsed<'input, StatementFamily>;

/// What a caller builds once and asks to analyse Statements.
///
/// An Analyzer holds a Catalog and the [`Settings`]. Make it once, then give
/// it each Statement with [`Analyzer::analyze_sql`] (text) or
/// [`Analyzer::analyze`] (a Statement that `pgtk-sql` parsed).
///
/// ```
/// use pgtk_analyze::{Analyzer, GRAMMAR_VERSION, Session, Settings};
///
/// let catalog = pgtk_catalog::fixture::pg17();
/// let settings = Settings::new(&catalog, GRAMMAR_VERSION, ["public"])?;
/// let analyzer = Analyzer::new(&catalog, settings);
///
/// let analysis = analyzer
///     .analyze_sql("SELECT 1 AS one", &[], &Session::new())
///     .expect("PostgreSQL accepts it");
/// assert_eq!(analysis.result.columns[0].name, "one");
/// # Ok::<(), pgtk_analyze::TargetVersionError>(())
/// ```
pub struct Analyzer<'c> {
    catalog: &'c Catalog,
    settings: Settings,
    literal_validator: Option<&'c dyn LiteralValidator>,
}

impl<'c> Analyzer<'c> {
    /// An Analyzer over a Catalog with the given Settings.
    pub fn new(catalog: &'c Catalog, settings: Settings) -> Self {
        Self {
            catalog,
            settings,
            literal_validator: None,
        }
    }

    /// The Analyzer with a Literal Validator, which can reject a literal for
    /// its text. [`LiteralValidator`] has an example.
    pub fn with_literal_validator(mut self, validator: &'c dyn LiteralValidator) -> Self {
        self.literal_validator = Some(validator);
        self
    }

    /// The Catalog.
    pub fn catalog(&self) -> &'c Catalog {
        self.catalog
    }

    /// The Settings.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Analyse one parsed Statement. `source` is the text it was parsed
    /// from, for cursor positions. It does not yet reject a construct newer
    /// than the Target Version; [`Self::analyze_sql`] does. `declared_params` gives a Declared
    /// Parameter Type per positional parameter, in `$n` order; a missing or
    /// `None` entry is inferred. `session` is the Session snapshot that
    /// EXECUTE, FETCH and SHOW of a placeholder read; use
    /// [`Session::new`] when there is none.
    ///
    /// ```
    /// use pgtk_analyze::{Analyzer, GRAMMAR_VERSION, Session, Settings};
    /// use pgtk_catalog::Builtin;
    ///
    /// let catalog = pgtk_catalog::fixture::pg17();
    /// let settings = Settings::new(&catalog, GRAMMAR_VERSION, ["public"]).unwrap();
    /// let analyzer = Analyzer::new(&catalog, settings);
    ///
    /// // Analysis reads pgtk-sql's arena parse of the Statement.
    /// let sql = "SELECT $1 + 1";
    /// let lexed = pgtk_sql::lex(sql);
    /// let mut input = lexed.input();
    /// let statement = pgtk_sql::ast::Statement::parse(&mut input).expect("a statement");
    ///
    /// // Declare `$1` as int8. The result of `int8 + int4` is int8.
    /// let int8 = catalog.builtin(Builtin::Int8);
    /// let analysis = analyzer
    ///     .analyze(sql, &statement, &[Some(int8)], &Session::new())
    ///     .expect("PostgreSQL accepts it");
    /// assert_eq!(analysis.result.params, [int8]);
    /// assert_eq!(analysis.result.columns[0].ty, int8);
    /// ```
    pub fn analyze(
        &self,
        source: &str,
        statement: &ParsedStatement<'_>,
        declared_params: &[Option<TypeRef>],
        session: &Session,
    ) -> Result<StatementAnalysis> {
        if session.in_failed_transaction() && !leaves_failed_transaction(statement.ast()) {
            // `exec_parse_message` checks this between the raw parse and the
            // analysis.
            return Err(Diagnostic::new(
                "25P02",
                "current transaction is aborted, commands ignored until end of transaction block",
            )
            .into());
        }
        let mut walker = self.walker(source, statement, session);
        *walker.resolver.coercer.params.borrow_mut() = declared_params.to_vec();
        match walker
            .statement()
            .and_then(|()| walker.nonsystem_view_check())
            .and_then(|()| walker.row_security_check())
        {
            Ok(()) => Ok(walker.analysis),
            Err(AnalyzeError::Diagnostic(mut d)) => {
                d.resolve(source);
                Err(AnalyzeError::Diagnostic(d))
            }
            Err(other) => Err(other),
        }
    }

    /// What the rewriter needs to know about a view's query, from its
    /// definition text as `pg_get_viewdef` prints it.
    fn view_info(&self, sql: &str) -> Result<ViewInfo> {
        let statement = parse_definition(sql)
            .ok_or_else(|| unsupported("view definition does not parse", None))?;
        let mut walker = self.walker(sql, &statement, &crate::session::EMPTY_SESSION);
        // The server accepted these literals. It prints a date with the
        // `DateStyle` of the session that loaded the Catalog.
        walker.resolver.coercer.literals = None;
        walker.statement()?;
        walker.view_shape()
    }

    /// The query of a view or of a policy as the rewriter's walk sees it,
    /// from the text that PostgreSQL prints for it. `None` when it cannot be
    /// analysed.
    pub(crate) fn definition_query(&self, sql: &str) -> Option<QueryNode> {
        let analyzer = self.for_definitions();
        let statement = parse_definition(sql)?;
        let mut walker = analyzer.walker(sql, &statement, &crate::session::EMPTY_SESSION);
        walker.statement().ok()?;
        Some(walker.relations.queries.root())
    }

    /// An Analyzer for the text of a definition in the Catalog, which
    /// PostgreSQL prints for the search path the Catalog was loaded under.
    fn for_definitions(&self) -> Self {
        let mut settings = self.settings.clone();
        settings.search_path = pgtk_catalog::SearchPath::new(
            self.catalog,
            self.catalog
                .metadata()
                .search_path
                .iter()
                .map(|n| n.as_str()),
        );
        Self::new(self.catalog, settings)
    }

    /// A Walker over one parsed statement.
    fn walker<'a, 'input: 'a>(
        &'a self,
        source: &'a str,
        statement: &'a ParsedStatement<'input>,
        session: &'a Session,
    ) -> Walker<'a, 'a> {
        let mut coercer = Coercer::new(self.catalog);
        coercer.literals = self.literal_validator.map(|validator| LiteralCheck {
            validator,
            target_version: self.settings.target_version(),
            date_order: self.settings.date_order,
        });
        let resolver = FuncResolver {
            coercer,
            search_path: &self.settings.search_path,
            target: self.settings.target_version(),
        };
        Walker {
            ast: statement.ast(),
            index: statement.node_index(),
            source,
            resolver,
            relations: Relations {
                types: Types::new(self.catalog),
                search_path: &self.settings.search_path,
                nonsystem_views: std::cell::RefCell::default(),
                tables: std::cell::RefCell::default(),
                queries: QueryStack::default(),
            },
            typenames: TypeNames {
                types: Types::new(self.catalog),
                search_path: &self.settings.search_path,
            },
            settings: &self.settings,
            session,
            analysis: StatementAnalysis::default(),
            expr_kind: ExprKind::SelectTarget,
            in_agg_args: 0,
            has_aggs: false,
            agg_locations: Vec::new(),
            outer: Vec::new(),
            outer_kinds: Vec::new(),
            outer_vars: Vec::new(),
            sublinks: NodeSet::new(),
            typed_exprs: NodeSet::new(),
            sublink_names: NodeMap::new(),
            last_srf: None,
            resolve_unknowns: true,
            last_target_exprs: Vec::new(),
            allow_into: false,
            into_consumed: false,
            has_modifying_cte: false,
            rules_answer_nothing: false,
            set_op_member: false,
            pending_ctes: Vec::new(),
            defer_to: None,
            recursive_top: None,
            recursion: None,
            outer_recursions: Vec::new(),
            recursion_context: RecursionContext::Ok,
            subquery_depth: 0,
            windows: Vec::new(),
            has_window_funcs: false,
            has_target_srfs: false,
            grouping_calls: Vec::new(),
            lock_refusal: None,
            statement_function: None,
            agg_level: None,
            outer_agg_levels: Vec::new(),
            agg_refs: Vec::new(),
            outer_grouping_calls: Vec::new(),
            collate_exprs: NodeMap::new(),
            expr_collations: NodeMap::new(),
            sublink_info: NodeMap::new(),
            clause_exprs: Vec::new(),
            expr_depth: 0,
            extra_sortgroup_refs: Vec::new(),
            cte_refs: Vec::new(),
            window_locations: Vec::new(),
            record_fields: NodeMap::new(),
            element_typed: NodeMap::new(),
            whole_rows: NodeMap::new(),
        }
    }

    /// Lex, parse and analyse one statement's text. A text that `pgtk-sql`
    /// rejects is [`AnalyzeError::Rejected`], with the SQLSTATE, message and
    /// cursor position that PostgreSQL's parser reports. A construct newer
    /// than the Target Version is the Diagnostic that version's parser
    /// gives.
    ///
    /// ```
    /// use pgtk_analyze::{AnalyzeError, Analyzer, GRAMMAR_VERSION, Session, Settings};
    ///
    /// let catalog = pgtk_catalog::fixture::pg17();
    /// let settings = Settings::new(&catalog, GRAMMAR_VERSION, ["public"]).unwrap();
    /// let analyzer = Analyzer::new(&catalog, settings);
    /// let session = Session::new();
    ///
    /// // The Result Descriptor: the name, type and source column of each
    /// // result column, and the type of each parameter.
    /// let analysis = analyzer
    ///     .analyze_sql("SELECT relname FROM pg_class WHERE oid = $1", &[], &session)
    ///     .expect("PostgreSQL accepts it");
    /// let column = &analysis.result.columns[0];
    /// assert_eq!(column.name, "relname");
    /// assert_eq!(catalog[column.ty].name.as_str(), "name");
    /// assert!(column.origin.is_some());
    /// assert_eq!(catalog[analysis.result.params[0]].name.as_str(), "oid");
    ///
    /// // The error that PostgreSQL gives, with its SQLSTATE and position.
    /// let Err(AnalyzeError::Diagnostic(error)) =
    ///     analyzer.analyze_sql("SELECT relnmae FROM pg_class", &[], &session)
    /// else {
    ///     panic!("PostgreSQL rejects it");
    /// };
    /// assert_eq!(error.sqlstate, "42703");
    /// assert_eq!(error.message, r#"column "relnmae" does not exist"#);
    /// assert_eq!(error.position, Some(8));
    ///
    /// // A text that PostgreSQL's parser rejects is a Rejection.
    /// let Err(AnalyzeError::Rejected(rejection)) =
    ///     analyzer.analyze_sql("SELECT a, FROM t", &[], &session)
    /// else {
    ///     panic!("PostgreSQL rejects it");
    /// };
    /// assert_eq!(rejection.sqlstate(), "42601");
    /// assert_eq!(rejection.message(), r#"syntax error at or near "FROM""#);
    /// assert_eq!(rejection.position(), Some(11));
    /// ```
    pub fn analyze_sql(
        &self,
        sql: &str,
        declared_params: &[Option<TypeRef>],
        session: &Session,
    ) -> Result<StatementAnalysis> {
        self.parsed(sql, |statement| {
            self.analyze(sql, statement, declared_params, session)
        })
    }

    /// The Utility Check of one parsed Statement: the error that PostgreSQL
    /// raises when the Statement runs because an object it names does not
    /// exist or is of the wrong kind, with the span of the name. `source` is
    /// the text the Statement was parsed from.
    ///
    /// Analysis leaves a Utility Statement unanalysed, as `parse_analyze`
    /// does, so it reports no Diagnostic for `ALTER DOMAIN token DROP
    /// DEFAULT` when `token` does not exist. PostgreSQL raises that error
    /// when the Statement runs, and with no cursor position. The Utility
    /// Check finds it before then: the SQLSTATE and the message are
    /// PostgreSQL's, the `position` is `None` as PostgreSQL's is, and the
    /// `span` is the name's.
    ///
    /// It checks ALTER DOMAIN, DROP DOMAIN and DROP TYPE, and the column
    /// that a single DROP COLUMN, ALTER COLUMN or RENAME COLUMN of an ALTER
    /// TABLE names. It answers `None` for every other Statement, and
    /// whenever it cannot be sure that the error it would report is the
    /// first one PostgreSQL raises. It assumes that the role may run the
    /// Statement: privileges are not in the Catalog.
    pub fn check_utility(
        &self,
        source: &str,
        statement: &ParsedStatement<'_>,
    ) -> Option<Diagnostic> {
        let walker = self.walker(source, statement, &crate::session::EMPTY_SESSION);
        match walker.utility_check() {
            Err(AnalyzeError::Diagnostic(d)) => Some(*d),
            Ok(()) | Err(AnalyzeError::Rejected(_) | AnalyzeError::Unsupported(_)) => None,
        }
    }

    /// Lex, parse and run the Utility Check on one statement's text, as
    /// [`Self::check_utility`] does. `None` also for a text that does not
    /// parse, or that the Target Version cannot parse: Analysis reports
    /// those.
    ///
    /// ```
    /// use pgtk_analyze::{Analyzer, GRAMMAR_VERSION, Session, Settings};
    ///
    /// let catalog = pgtk_catalog::fixture::pg17();
    /// let settings = Settings::new(&catalog, GRAMMAR_VERSION, ["public"]).unwrap();
    /// let analyzer = Analyzer::new(&catalog, settings);
    ///
    /// let sql = "ALTER DOMAIN token DROP DEFAULT";
    /// // Analysis leaves a Utility Statement unanalysed.
    /// let analysis = analyzer.analyze_sql(sql, &[], &Session::new()).unwrap();
    /// assert!(analysis.utility);
    ///
    /// // The Utility Check finds the error PostgreSQL raises when it runs.
    /// let error = analyzer.check_utility_sql(sql).expect("token does not exist");
    /// assert_eq!(error.sqlstate, "42704");
    /// assert_eq!(error.message, r#"type "token" does not exist"#);
    /// assert_eq!(error.position, None); // PostgreSQL gives none
    /// assert_eq!(error.span, Some(13..18)); // `token`
    /// ```
    pub fn check_utility_sql(&self, sql: &str) -> Option<Diagnostic> {
        self.parsed(sql, |statement| Ok(self.check_utility(sql, statement)))
            .ok()
            .flatten()
    }

    /// The Result Descriptor of the query of a PREPARE, from the text of
    /// the PREPARE statement.
    ///
    /// PostgreSQL's plan cache keeps the query's raw parse tree, not its
    /// analysed form, and analyses it again whenever the cache
    /// revalidates. A Describe of an EXECUTE revalidates, so it answers
    /// from the query as the Catalog is now.
    pub(crate) fn prepared_query(&self, source: &str) -> Result<(ResultDescriptor, bool)> {
        self.parsed(source, |statement| {
            let mut walker = self.walker(source, statement, &crate::session::EMPTY_SESSION);
            match walker.prepared_query() {
                Ok(()) => {
                    let reads_tables = !walker.relations.tables.borrow().is_empty();
                    Ok((walker.analysis.result, reads_tables))
                }
                Err(AnalyzeError::Diagnostic(mut d)) => {
                    d.resolve(source);
                    Err(AnalyzeError::Diagnostic(d))
                }
                Err(other) => Err(other),
            }
        })
    }

    /// The first construct, in source order, that the Target Version cannot
    /// lex or parse, with the error that server reports (ADR 0005). `None`
    /// when the Target Version is the Grammar Version.
    /// `statement` is the Grammar Version's parse, when it parses.
    fn too_new_for_target(
        &self,
        sql: &str,
        lexed: &pgtk_sql::LexResult<'_>,
        statement: Option<&ParsedStatement<'_>>,
    ) -> Option<Diagnostic> {
        use pgtk_sql::MinimumVersion;
        use pgtk_sql::minimum_version::lexical_minimum_version_above;
        let target = self.settings.target_version();
        if target >= pgtk_sql::TARGET_VERSION {
            return None;
        }
        let lexical = lexical_minimum_version_above(lexed.tokens(), target);
        // An older server parses `merge_action()` as a call of a function, and
        // Analysis then reports that the function does not exist.
        let syntactic = statement
            .and_then(|parsed| parsed.minimum_version_above(target))
            .filter(|found| found.construct() != "Expr::MergeAction");
        let found = [lexical, syntactic]
            .into_iter()
            .flatten()
            .min_by_key(|found| found.span().map_or(0, |span| span.start()))?;
        let at = found.span().map_or(0, |span| span.start() as usize);
        let mut d = match found.message() {
            Some(message) => Diagnostic::new(found.sqlstate().unwrap_or("42601"), message),
            None => {
                let token = lexed
                    .tokens()
                    .find(|token| token.span().start() as usize >= at)
                    .map_or("", |token| token.text());
                let is_number = token.starts_with(|c: char| c == '.' || c.is_ascii_digit());
                if is_number && target == TargetVersion::Pg15 {
                    let junk = number_with_junk(token);
                    Diagnostic::new(
                        "42601",
                        format!("trailing junk after numeric literal at or near \"{junk}\""),
                    )
                } else {
                    Diagnostic::new("42601", format!("syntax error at or near \"{token}\""))
                }
            }
        };
        if let Some(hint) = found.hint() {
            d = d.hint(hint);
        }
        let needs = found.version().major();
        let mut explanation = crate::Explanation::default().with_note(format!(
            "the target version is PostgreSQL {}, and this needs PostgreSQL {needs} or later",
            target.major()
        ));
        if let Some(span) = found.span() {
            explanation.labels.push(crate::Label::primary(
                span.range(),
                format!("needs PostgreSQL {needs}"),
            ));
        }
        // processCASbits reports a list that has no location before 18.
        let mut d = if d.message.contains(" constraints cannot be marked ") {
            d.explained(explanation)
        } else {
            d.at(at).explained(explanation)
        };
        d.resolve(sql);
        Some(d)
    }

    /// Lex and parse one statement's text, and hand the parse to `f`.
    fn parsed<T>(&self, sql: &str, f: impl FnOnce(&ParsedStatement<'_>) -> Result<T>) -> Result<T> {
        let lexed = pgtk_sql::lex(sql);
        if lexed.errors().next().is_some() {
            if !self.settings.standard_conforming_strings {
                nonstandard_strings(sql, &lexed)?;
            }
            return Err(self.rejected(sql, "statement does not lex"));
        }
        // A trailing semicolon is the document's terminator, not part of
        // the statement.
        let terminator = lexed
            .tokens()
            .last()
            .filter(|token| token.kind() == pgtk_sql::TokenKind::SEMI)
            .map(|token| token.span());
        let lexed = match terminator {
            None => lexed,
            Some(terminator) => {
                let mut builder = pgtk_sql::LexBuilder::new(sql);
                for token in lexed.tokens() {
                    if token.span() != terminator
                        && builder.append(token.kind(), token.span()).is_err()
                    {
                        return Err(unsupported("statement does not lex", None));
                    }
                }
                builder.finish()
            }
        };
        if !self.settings.standard_conforming_strings {
            nonstandard_strings(sql, &lexed)?;
        }
        let mut input = lexed.input();
        let statement = pgtk_sql::ast::Statement::parse(&mut input).ok();
        let complete = input.is_eof();
        if let Some(d) = self.too_new_for_target(sql, &lexed, statement.as_ref()) {
            return Err(d.into());
        }
        let Some(statement) = statement.filter(|_| complete) else {
            return Err(self.rejected(sql, "statement does not parse"));
        };
        f(&statement)
    }

    /// The Rejection of a text that the statement parse refuses: the
    /// `pgtk-sql` Rejection of the text, as the Target Version reports it.
    ///
    /// The strict document parse of `pgtk-sql` parses the text as PostgreSQL
    /// parses a query string. When it accepts the text, the text holds more
    /// than one statement, which Analysis does not take: that is Unsupported,
    /// with `what`.
    fn rejected(&self, sql: &str, what: &str) -> AnalyzeError {
        match pgtk_sql::document::parse_sql(sql) {
            Err(pgtk_sql::document::SqlParseError::Rejected(rejection)) => rejection
                .rejection()
                .for_server(self.settings.target_version())
                .into(),
            Ok(_) | Err(pgtk_sql::document::SqlParseError::Fatal(_)) => unsupported(what, None),
        }
    }
}

/// What PostgreSQL does differently with the string constants of a text when
/// `standard_conforming_strings` is off: it refuses `U&'...'`, and it reads
/// each backslash in `'...'` as an escape.
fn nonstandard_strings(sql: &str, lexed: &pgtk_sql::LexResult<'_>) -> Result<()> {
    for token in lexed.tokens() {
        let text = token.text();
        let at = token.span().start() as usize;
        if text.starts_with('\'') && escapes_a_quote(text) {
            return Err(unsupported(
                "backslash before a quote with standard_conforming_strings off",
                Some(token.span().range()),
            ));
        }
        if text.len() > 2 && text.is_char_boundary(3) && text[..3].eq_ignore_ascii_case("u&'") {
            // The scanner reads no further than the token that the parser
            // refuses, so an error before this one comes first.
            let earlier = match pgtk_sql::document::parse_sql(sql) {
                Err(pgtk_sql::document::SqlParseError::Rejected(rejection)) => rejection
                    .rejection()
                    .location()
                    .is_some_and(|location| location < at),
                _ => false,
            };
            if earlier {
                return Ok(());
            }
            let mut d = Diagnostic::new(
                "0A000",
                "unsafe use of string constant with Unicode escapes",
            )
            .detail(
                "String constants with Unicode escapes cannot be used when \"standard_conforming_strings\" is off.",
            )
            .at(at);
            d.resolve(sql);
            return Err(d.into());
        }
    }
    Ok(())
}

/// `bit_in`'s check of the digits of a `b'...'` or `x'...'` constant, which
/// PostgreSQL makes when it reads the constant. The scanner takes any
/// character.
fn check_bit_digits(text: &str, location: usize) -> Result<()> {
    let (radix, what) = if text.starts_with(['x', 'X']) {
        (16, "hexadecimal")
    } else {
        (2, "binary")
    };
    // A constant can go on after a line break, with comments between its
    // parts.
    let mut rest = &text[1..];
    while let Some(start) = rest.find('\'') {
        if let Some(comment) = rest.find("--").filter(|comment| *comment < start) {
            rest = rest[comment..]
                .find(['\n', '\r'])
                .map_or("", |end| &rest[comment + end..]);
            continue;
        }
        let part = &rest[start + 1..];
        let end = part.find('\'').unwrap_or(part.len());
        if let Some(c) = part[..end].chars().find(|c| !c.is_digit(radix)) {
            return Err(
                Diagnostic::new("22P02", format!("\"{c}\" is not a valid {what} digit"))
                    .at(location)
                    .into(),
            );
        }
        rest = part.get(end + 1..).unwrap_or("");
    }
    Ok(())
}

/// Whether a backslash escapes a quote of the string constant `text`, when
/// backslashes are escapes.
fn escapes_a_quote(text: &str) -> bool {
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'\\' && bytes.next() == Some(b'\'') {
            return true;
        }
    }
    false
}

/// The part of a number of PostgreSQL 16 that the scanner of 15 refuses: the
/// digits and the identifier that follows them (`integer_junk` and the rules
/// after it, REL_15_19 scan.l 401). 14 reads the two as two tokens.
fn number_with_junk(token: &str) -> &str {
    let digits = if token.starts_with('0') && token[1..].starts_with(char::is_alphabetic) {
        1
    } else {
        token.find('_').unwrap_or(token.len())
    };
    let junk = token[digits..]
        .find(|c: char| c != '_' && !c.is_ascii_alphanumeric())
        .unwrap_or(token.len() - digits);
    &token[..digits + junk]
}

/// The savepoint clause of a ROLLBACK TO, or `None` for a ROLLBACK that ends
/// the transaction.
fn rollback_target<'a>(rollback: &'a RollbackStmt<'a>) -> Option<&'a RollbackToClause<'a>> {
    match rollback.body.as_ref()? {
        RollbackBody::To(to) => Some(to),
        RollbackBody::WithWork(work) => match work.after.as_ref()? {
            RollbackAfterWork::To(to) => Some(to),
            RollbackAfterWork::Chain(_) => None,
        },
        RollbackBody::Prepared(_) | RollbackBody::Chain(_) => None,
    }
}

/// `IsTransactionExitStmt`: whether PostgreSQL accepts the Statement in a
/// failed transaction.
fn leaves_failed_transaction(statement: &Statement<'_>) -> bool {
    match statement {
        Statement::Commit(commit) => !matches!(commit.body, Some(CommitBody::Prepared(_))),
        Statement::End(_) | Statement::Abort(_) => true,
        Statement::Rollback(rollback) => !matches!(rollback.body, Some(RollbackBody::Prepared(_))),
        Statement::Prepare(prepare) => matches!(prepare.body, PrepareStmtBody::Transaction(_)),
        _ => false,
    }
}

/// The walk over one Statement.
/// One element of an `ARRAY[...]` constructor or of one of its sub-lists.
#[derive(Clone, Copy)]
enum ArrayItem<'a> {
    Expr(&'a Expr<'a>),
    Nested(&'a pgtk_sql::ast::shared::expr::NestedArrayElements<'a>),
}

struct Walker<'a, 'c> {
    /// The root of the parsed Statement.
    ast: &'a Statement<'a>,
    /// The span of every node of the parse.
    index: recursa::explorer::NodeIndex<'a>,
    source: &'a str,
    resolver: FuncResolver<'c>,
    relations: Relations<'c>,
    typenames: TypeNames<'c>,
    settings: &'a Settings,
    /// The Session snapshot: what EXECUTE, FETCH and SHOW read.
    session: &'a Session,
    analysis: StatementAnalysis,
    /// `p_expr_kind`: which clause is being transformed.
    expr_kind: ExprKind,
    /// Depth of aggregate argument lists being transformed, for the
    /// nesting check.
    in_agg_args: usize,
    /// `p_hasAggs` of the query level being transformed.
    has_aggs: bool,
    /// Locations of the aggregates of the query level, in source order.
    agg_locations: Vec<usize>,
    /// The scopes of the enclosing query levels, outermost first.
    outer: Vec<Scope>,
    /// `p_expr_kind` of each enclosing level when it entered its subquery.
    outer_kinds: Vec<ExprKind>,
    /// Column references from inner levels to enclosing ones, for the
    /// enclosing level's ungrouped-column check.
    outer_vars: Vec<OuterRef>,
    /// Expressions that are `SubLink`s: the expressions of the subquery
    /// inside them belong to another level.
    sublinks: NodeSet<'a, Expr<'a>>,
    /// Every expression with a recorded type, for `child_exprs`.
    typed_exprs: NodeSet<'a, Expr<'a>>,
    /// The name of the first target column of each scalar `SubLink`, for
    /// `FigureColname`.
    sublink_names: NodeMap<'a, Expr<'a>, String>,
    /// `p_last_srf`: the location of the last set-returning call resolved.
    last_srf: Option<usize>,
    /// `p_resolve_unknowns`: unknown-typed target entries become text.
    resolve_unknowns: bool,
    /// The expressions of the target entries of the last SELECT analysed.
    last_target_exprs: Vec<Option<&'a Expr<'a>>>,
    /// `transformOptionalSelectInto`: the next SELECT may carry INTO, which
    /// makes the statement a CREATE TABLE AS.
    allow_into: bool,
    /// A SELECT with INTO was accepted: the statement creates a table.
    into_consumed: bool,
    /// `p_hasModifyingCTE`: a WITH item of the Statement modifies data.
    has_modifying_cte: bool,
    /// The rules replaced the Statement with commands that send no rows.
    rules_answer_nothing: bool,
    /// The SELECT being analysed is a member of a set operation other than
    /// the first.
    set_op_member: bool,
    /// The WITH queries analysed for the query level about to start; its
    /// Scope takes them.
    pending_ctes: Vec<CteEntry>,
    /// A forward reference to a WITH item of a RECURSIVE WITH that is not
    /// analysed yet: the level and index of its entry. `with_item_ordered`
    /// analyses that item first, as `TopologicalSort` orders the items.
    defer_to: Option<(usize, usize)>,
    /// A recursive WITH query's body is about to be analysed: where its
    /// entry lives (outer level, index), for `determineRecursiveColTypes`.
    recursive_top: Option<(usize, usize)>,
    /// The state of the recursive WITH query under analysis.
    recursion: Option<RecursionState>,
    /// The recursive WITH queries enclosing the one being analysed, with
    /// the recursion context each was in when a nested WITH query began:
    /// `checkWellFormedRecursion` walks a nested WITH query as part of
    /// the enclosing term.
    outer_recursions: Vec<(RecursionState, RecursionContext)>,
    /// `checkWellFormedRecursion`'s context for a recursive reference.
    recursion_context: RecursionContext,
    /// Depth of sublinks and FROM subqueries below the statement.
    subquery_depth: usize,
    /// `p_windowdefs`: the WINDOW clause definitions of the query level,
    /// then each `OVER (...)` written in it.
    windows: Vec<WindowDef<'a>>,
    /// `p_hasWindowFuncs`.
    has_window_funcs: bool,
    /// `p_hasTargetSRFs`: a set-returning call in the target list or in
    /// a clause that is effectively part of it.
    has_target_srfs: bool,
    /// The `GROUPING(...)` calls of this level with their arguments, for
    /// `finalize_grouping_exprs`.
    grouping_calls: Vec<(&'a Expr<'a>, Vec<&'a Expr<'a>>)>,
    /// What `CheckSelectLocking` would refuse for the query level last
    /// analysed, were a locking clause pushed down into it.
    lock_refusal: Option<&'static str>,
    /// The procedure a CALL statement resolved to.
    statement_function: Option<FunctionResolution>,
    /// `agglevelsup` of the aggregate being resolved when it belongs to an
    /// outer level: that level's index.
    agg_level: Option<usize>,
    /// The levels an inner query's aggregate was found to belong to.
    outer_agg_levels: Vec<usize>,
    /// Every aggregate call of the statement so far, with the level it
    /// belongs to: what `check_agg_arguments` finds for a nesting check.
    agg_refs: Vec<AggRef>,
    /// GROUPING calls that belong to an outer level, checked against that
    /// level's grouping expressions when it finishes.
    outer_grouping_calls: Vec<OuterGrouping<'a>>,
    /// Every WITH query reference of the statement so far, with the level
    /// the query is defined at.
    cte_refs: Vec<CteRef>,
    /// Each COLLATE expression's collation and the clause's location.
    collate_exprs: NodeMap<'a, Expr<'a>, (pgtk_catalog::Handle<Collation>, usize)>,
    /// `exprCollation` of each expression once assigned.
    expr_collations: NodeMap<'a, Expr<'a>, Option<pgtk_catalog::Handle<Collation>>>,
    /// What each sublink contributes to collation assignment.
    sublink_info: NodeMap<'a, Expr<'a>, SublinkInfo>,
    /// The top-level expressions of the query level's clauses, for
    /// collation assignment.
    clause_exprs: Vec<&'a Expr<'a>>,
    /// Depth of expression transformation, to know a clause's top.
    expr_depth: usize,
    /// Target entries that are sort or group keys of a window or of
    /// DISTINCT ON, besides ORDER BY and GROUP BY.
    extra_sortgroup_refs: Vec<usize>,
    /// Locations of the window function calls of the query level.
    window_locations: Vec<usize>,
    /// The fields of expressions of type `record` whose shape is known: a
    /// row constructor, or a whole-row reference to a non-table entry.
    record_fields: NodeMap<'a, Expr<'a>, Vec<RecordField>>,
    /// The analysed form of each row constructor element, for comparisons.
    element_typed: NodeMap<'a, Expr<'a>, Typed>,
    /// Whole-row references by expression, for field selection on them.
    whole_rows: NodeMap<'a, Expr<'a>, (usize, NamespaceItem)>,
}

/// The lower and upper expressions of one subscript, `[lower:upper]`.
type SubscriptBounds<'a> = (Option<&'a Expr<'a>>, Option<&'a Expr<'a>>);

/// `WindowDef<'a>`: a window specification as written.
#[derive(Clone, Debug)]
struct WindowDef<'a> {
    name: Option<String>,
    refname: Option<String>,
    partition: Vec<&'a Expr<'a>>,
    order_by: Option<&'a OrderByClause<'a>>,
    frame: Option<&'a WindowFrameClause<'a>>,
    /// Byte offset of the specification, or of the name in `OVER name`.
    location: usize,
}

/// A frame bound as written.
#[derive(Clone, Copy, Debug)]
enum FrameBound<'a> {
    UnboundedPreceding,
    OffsetPreceding(&'a Expr<'a>),
    CurrentRow,
    OffsetFollowing(&'a Expr<'a>),
    UnboundedFollowing,
}

impl PartialEq for CallSite<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Expr(a), Self::Expr(b)) => std::ptr::eq(*a, *b),
            (Self::From(a), Self::From(b)) => std::ptr::eq(*a, *b),
            (Self::Statement, Self::Statement) => true,
            _ => false,
        }
    }
}

impl Eq for CallSite<'_> {}

impl PartialEq for FrameBound<'_> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::OffsetPreceding(a), Self::OffsetPreceding(b))
            | (Self::OffsetFollowing(a), Self::OffsetFollowing(b)) => std::ptr::eq(*a, *b),
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

impl Eq for FrameBound<'_> {}

/// `RecursionContext`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecursionContext {
    Ok,
    OuterJoin,
    Intersect,
    Except,
}

/// The recursive WITH query being analysed.
#[derive(Clone, Debug)]
struct RecursionState {
    /// Where its entry lives: outer level index and CTE index.
    level: usize,
    index: usize,
    name: String,
    location: usize,
    /// The top of its body was UNION [ALL].
    form_ok: bool,
    /// Locations of an ORDER BY, OFFSET or LIMIT on the body's top level.
    order_by: Option<usize>,
    offset: Option<usize>,
    limit: Option<usize>,
    /// The recursive query has a locking clause.
    locking: bool,
    /// The columns fixed from the non-recursive term.
    fixed: Option<Vec<CteColumn>>,
    /// Whether the left and the right side of the UNION are plain
    /// SELECTs, which SEARCH and CYCLE require.
    sides_leaf: (bool, bool),
    /// The self-reference is in the FROM clause of the recursive term's own
    /// SELECT, which SEARCH and CYCLE require.
    top_level_reference: bool,
    /// The subquery depth of the recursive term.
    term_depth: usize,
    /// The query's own WITH clause is being analysed, which
    /// `checkWellFormedRecursion` walks as a subquery.
    in_with: bool,
    /// The SEARCH and CYCLE columns, which `addRangeTableEntryForCTE`
    /// adds to the self-reference.
    extra_columns: Vec<CteColumn>,
    /// References to the query inside its recursive term.
    references: usize,
}

/// What a `FROM` item calls. gram.y's `func_table` takes a
/// `func_expr_windowless`, which is a `func_application` or one of the
/// special expressions of `func_expr_common_subexpr`.
#[derive(Clone, Copy)]
enum FromFuncCall<'a> {
    /// A call, whose arguments and name resolve a function.
    Application(&'a FunctionCallApplication<'a>),
    /// A special expression, which the ordinary expression walker
    /// analyses.
    Special(&'a Expr<'a>),
    /// A `json_aggregate_func`.
    #[cfg(feature = "since-pg16")]
    JsonAggregate(&'a JsonAggregateFunc<'a>),
}

/// One column of a column definition list in `FROM`.
#[derive(Clone)]
struct FromColumnDef<'a> {
    name: String,
    location: usize,
    type_name: &'a CastType<'a>,
}

/// One function of a `FROM` item before it is transformed.
struct FromFunc<'a> {
    call: FromFuncCall<'a>,
    /// The name of a `func_application`, or the name `FigureColname`
    /// gives a special expression, which is the name of its form.
    name: ObjectName,
    coldef: Option<Vec<FromColumnDef<'a>>>,
    coldef_location: Option<usize>,
    location: usize,
}

/// One function of a `FROM` item after it is transformed.
struct ResolvedFromFunc<'a> {
    ty: TypeRef,
    typmod: Typmod,
    funcname: String,
    coldef: Option<Vec<FromColumnDef<'a>>>,
    coldef_location: Option<usize>,
    func: Option<pgtk_catalog::Handle<pgtk_catalog::Function>>,
    /// `get_call_expr_argtype` for each input argument: the argument's
    /// type once an unknown literal has taken its declared type.
    actual: Vec<TypeRef>,
    location: usize,
}

/// The `PATH` and `DEFAULT` expressions of an XMLTABLE column.
type XmlColumnExprs<'a> = (Option<&'a Expr<'a>>, Option<&'a Expr<'a>>);

/// The action of one MERGE WHEN clause that assigns values.
#[cfg(feature = "since-pg15")]
#[derive(Clone, Copy, Debug)]
enum MergeAction<'a> {
    None,
    Update(&'a UpdateAction<'a>),
    Insert(&'a InsertAction<'a>),
}

/// What the rewriter needs to know about a view's query.
struct ViewInfo {
    /// Why the view is not automatically updatable, before the check that
    /// it has an updatable column.
    detail: Option<&'static str>,
    /// The single base relation the view selects from.
    base: Option<pgtk_catalog::Handle<pgtk_catalog::Relation>>,
    /// Per view column: the base column it is, or why it is not updatable.
    columns: Vec<std::result::Result<i16, &'static str>>,
}

impl ViewInfo {
    /// `view_query_is_auto_updatable`.
    fn auto_update_detail(&self, check_cols: bool) -> Option<&'static str> {
        if let Some(d) = self.detail {
            return Some(d);
        }
        if check_cols && self.columns.iter().all(|c| c.is_err()) {
            return Some("Views that have no updatable columns are not automatically updatable.");
        }
        None
    }
}

/// The command of one MERGE action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MergeKind {
    Insert,
    Update,
    Delete,
    Nothing,
}

/// One column that a command assigns.
#[derive(Clone, Copy)]
struct AssignedColumn {
    attnum: i16,
    /// Whether every value written for it is `DEFAULT`.
    all_default: bool,
    /// Whether the assignment is to a field or an element of the column.
    partial: bool,
}

/// One `rewriteTargetListIU` check: the columns a command assigns, its
/// OVERRIDING clause, and whether it inserts.
struct AssignedSet<'a> {
    assigned: Vec<AssignedColumn>,
    override_kind: Option<&'a OverridingKind>,
    insert: bool,
}

/// One INSERT target column: name, type, typmod, location, and the
/// indirection written after the name.
type InsertColumn<'a> = (String, TypeRef, Typmod, usize, Vec<&'a IndirectionEl<'a>>);

/// How an assignment reached its target through indirection.
#[derive(Clone, Debug)]
enum AssignKind {
    Plain,
    Subscripted(String),
    Subfield(String),
}

/// One value assigned to a column by INSERT or UPDATE.
#[derive(Clone, Debug)]
enum InsertValue<'a> {
    /// The `DEFAULT` keyword, at its location.
    Default(usize),
    /// An expression of the statement.
    Expr(&'a Expr<'a>, Typed),
    /// A column of the INSERT's SELECT.
    Column(Typed),
}

impl InsertValue<'_> {
    fn location(&self) -> usize {
        match self {
            Self::Default(at) => *at,
            Self::Expr(_, t) | Self::Column(t) => t.location,
        }
    }
}

/// One member of a set operation chain before it is analysed.
#[derive(Clone, Copy, Debug)]
enum SetLeaf<'a> {
    Select(&'a SelectStmt<'a>),
    Values(&'a ValuesBody<'a>),
    Parens(&'a Subquery<'a>),
    Table(&'a TableStmt<'a>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SetOpKind {
    Union,
    Intersect,
    Except,
}

/// A set operation chain grouped by precedence.
#[derive(Debug)]
enum SetTree {
    Leaf(usize),
    Op {
        op: SetOpKind,
        all: bool,
        left: Box<SetTree>,
        right: Box<SetTree>,
    },
}

/// One result column of a set operation node.
#[derive(Clone, Debug)]
struct SetColumn {
    name: String,
    ty: TypeRef,
    typmod: Typmod,
    /// The column's collation state: a leaf's expression as assigned,
    /// a set operation's as `select_common_collation` merges it.
    state: CollContext,
    origin: Option<(pgtk_catalog::Handle<pgtk_catalog::Relation>, i16)>,
    /// `exprLocation` of the node's entry: the leaf's expression, or the
    /// expression that decided the merged type.
    location: usize,
    /// The location of the leftmost leaf's expression.
    leftmost_location: usize,
    /// The text of a leaf's expression that is a literal without a type yet.
    literal: Option<String>,
}

/// `TypeFuncClass`.
enum ResultClass {
    Composite(Vec<(String, TypeRef, Typmod)>),
    Scalar,
    Record,
    Other,
}

/// A `Var` with `varlevelsup > 0`, as seen from the level it refers to.
/// The argument items of a function call body, its ORDER BY, and whether
/// it is `(*)`, `DISTINCT` or `VARIADIC`.
type CallItems<'a> = (
    Vec<&'a FuncArg<'a>>,
    Option<&'a OrderByClause<'a>>,
    (bool, bool, bool),
);

/// The ORDER BY expressions and the FILTER expression of an aggregate call.
type AggregateClauses<'a> = (Vec<&'a Expr<'a>>, Option<&'a Expr<'a>>);

/// The text of a view or rule definition, as `pg_get_viewdef` or
/// `pg_get_ruledef` gives it, parsed as one Statement without its
/// terminator.
fn parse_definition(sql: &str) -> Option<ParsedStatement<'_>> {
    let lexed = pgtk_sql::lex(sql);
    if lexed.errors().next().is_some() {
        return None;
    }
    let terminator = lexed
        .tokens()
        .last()
        .filter(|token| token.kind() == pgtk_sql::TokenKind::SEMI)
        .map(|token| token.span());
    let lexed = match terminator {
        None => lexed,
        Some(terminator) => {
            let mut builder = pgtk_sql::LexBuilder::new(sql);
            for token in lexed.tokens() {
                if token.span() != terminator && builder.append(token.kind(), token.span()).is_err()
                {
                    return None;
                }
            }
            builder.finish()
        }
    };
    let mut input = lexed.input();
    let statement = pgtk_sql::ast::Statement::parse(&mut input).ok()?;
    if !input.is_eof() {
        return None;
    }
    Some(statement)
}

/// What a data-modifying action of a rule is, and whether it has a RETURNING
/// list. `None` for any other action.
fn rule_action_command(action: &RuleActionStmt<'_>) -> Option<(DmlEvent, bool)> {
    let insert = |i: &InsertStmt<'_>| (DmlEvent::Insert, i.returning.is_some());
    let update = |u: &UpdateStmt<'_>| (DmlEvent::Update, u.returning.is_some());
    let delete = |d: &DeleteStmt<'_>| (DmlEvent::Delete, d.returning.is_some());
    match action {
        RuleActionStmt::Insert(i) => Some(insert(i)),
        RuleActionStmt::Update(u) => Some(update(u)),
        RuleActionStmt::Delete(d) => Some(delete(d)),
        RuleActionStmt::With(w) => match &w.body {
            RuleWithBody::Insert(i) => Some(insert(i)),
            RuleWithBody::Update(u) => Some(update(u)),
            RuleWithBody::Delete(d) => Some(delete(d)),
            RuleWithBody::Query(_) => None,
        },
        RuleActionStmt::Query(_) | RuleActionStmt::Notify(_) => None,
    }
}

/// What the rewriter has to know of one action of a rule.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RuleActionKind {
    Notify,
    InsertSelect,
    Other,
}

/// The actions of a CREATE RULE statement: none for `DO NOTHING`.
fn rule_actions<'s, 'input>(statement: &'s Statement<'input>) -> Vec<&'s RuleActionStmt<'input>> {
    let Statement::CreateRule(r) = statement else {
        return Vec::new();
    };
    match &r.do_clause.actions {
        RuleActions::Nothing => Vec::new(),
        RuleActions::Single(a) => vec![a],
        RuleActions::Multi(l) => l.actions().collect(),
    }
}

/// The INSERT that a rule action is, if it is one.
fn rule_insert<'s, 'input>(action: &'s RuleActionStmt<'input>) -> Option<&'s InsertStmt<'input>> {
    match action {
        RuleActionStmt::Insert(i) => Some(i),
        RuleActionStmt::With(w) => match &w.body {
            RuleWithBody::Insert(i) => Some(i),
            RuleWithBody::Query(_) | RuleWithBody::Update(_) | RuleWithBody::Delete(_) => None,
        },
        RuleActionStmt::Notify(_)
        | RuleActionStmt::Query(_)
        | RuleActionStmt::Update(_)
        | RuleActionStmt::Delete(_) => None,
    }
}

fn rule_action_kind(action: &RuleActionStmt<'_>) -> RuleActionKind {
    if matches!(action, RuleActionStmt::Notify(_)) {
        return RuleActionKind::Notify;
    }
    let source = match rule_insert(action).map(|insert| &insert.rest) {
        None | Some(InsertRest::Default) => return RuleActionKind::Other,
        Some(InsertRest::Columns(c)) => &c.source,
        Some(InsertRest::Plain(p)) => &p.source,
    };
    let plain_values = source.with.is_none()
        && source.body.order_by.is_none()
        && source.body.limit_locking.is_none()
        && matches!(&source.body.clause, SelectClause::Values(_));
    if plain_values {
        RuleActionKind::Other
    } else {
        RuleActionKind::InsertSelect
    }
}

/// Whether a rule action is an INSERT with ON CONFLICT DO SELECT.
#[cfg(feature = "since-pg19")]
fn selects_on_conflict(action: &RuleActionStmt<'_>) -> bool {
    rule_insert(action)
        .and_then(|insert| insert.on_conflict.as_ref())
        .is_some_and(|clause| matches!(&clause.action, ConflictAction::DoSelect(_)))
}

/// `RewriteQuery`'s check on what the rules made of a data-modifying WITH
/// query: `products` are the actions of the rules that fired, and `kept` is
/// whether the query itself is still there. One query has to be left.
fn check_rewritten_cte(
    products: &[(&pgtk_catalog::Rule, RuleActionKind)],
    kept: bool,
) -> Result<()> {
    let what = match products {
        [] if kept => return Ok(()),
        [] => "DO INSTEAD NOTHING",
        [(_, kind)] if !kept => {
            if *kind != RuleActionKind::Notify {
                return Ok(());
            }
            "DO INSTEAD NOTIFY"
        }
        _ => products
            .iter()
            .find_map(|(rule, _)| match (rule.instead, rule.unconditional) {
                (true, true) => None,
                (true, false) => Some("conditional DO INSTEAD"),
                (false, _) => Some("DO ALSO"),
            })
            .unwrap_or("multi-statement DO INSTEAD"),
    };
    Err(Diagnostic::new(
        "0A000",
        format!("{what} rules are not supported for data-modifying statements in WITH"),
    )
    .into())
}

/// The items of one WITH clause while they are analysed.
struct WithItems<'a> {
    defs: Vec<&'a CteDefinition<'a>>,
    entries: Vec<CteEntry>,
    /// The column aliases written for each item.
    aliases: Vec<Vec<String>>,
    /// The WITH queries visible: the enclosing ones, then, under
    /// RECURSIVE, every item of this clause.
    known: Vec<CteEntry>,
    /// The index of this clause's first item in `known`.
    base: usize,
    recursive: bool,
    /// The query level the clause belongs to.
    level: usize,
    done: Vec<bool>,
    /// The items being analysed, outermost first.
    in_progress: Vec<usize>,
}

/// A GROUPING call inside a subquery whose arguments name an outer level.
#[derive(Clone, Debug)]
struct OuterGrouping<'a> {
    /// The level the call belongs to.
    level: usize,
    /// How many levels the call is below that one.
    levelsup: usize,
    /// Each argument with, when it is a plain column of that level, its
    /// `Var` there.
    args: Vec<(&'a Expr<'a>, Option<Var>)>,
}

/// An aggregate call and the query level it belongs to.
#[derive(Clone, Copy, Debug)]
struct AggRef {
    /// The level, 0 being the statement.
    level: usize,
    location: usize,
}

/// A WITH query reference and the level the query is defined at.
#[derive(Clone, Debug)]
struct CteRef {
    level: usize,
    name: String,
    location: usize,
}

#[derive(Clone, Copy, Debug)]
struct OuterRef {
    /// The referenced level, 0 being the statement.
    level: usize,
    /// The clause of that level the reference is inside.
    kind: ExprKind,
    /// The `Var` with `levelsup` 0.
    var: Var,
    /// How many levels the reference is below the level it names.
    levelsup: usize,
    location: usize,
}

/// Where a column reference that has to be grouped is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum UngroupedPlace {
    /// In the query that groups.
    Query,
    /// In a direct argument of an ordered-set aggregate of that query.
    DirectArgument,
    /// In a subquery of that query.
    Subquery,
}

/// `ParseExprKind`, with `ParseExprKindName`'s spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExprKind {
    SelectTarget,
    Where,
    Having,
    GroupBy,
    OrderBy,
    DistinctOn,
    Limit,
    Offset,
    Filter,
    JoinOn,
    JoinUsing,
    FromFunction,
    FromSubselect,
    Values,
    ValuesSingle,
    Returning,
    UpdateSource,
    WindowPartition,
    WindowOrder,
    WindowFrameRows,
    WindowFrameRange,
    WindowFrameGroups,
    MergeWhen,
    MergeReturning,
    IndexExpression,
    IndexPredicate,
    CallArgument,
    CycleMark,
}

impl ExprKind {
    fn name(self) -> &'static str {
        match self {
            Self::SelectTarget => "SELECT",
            Self::Where => "WHERE",
            Self::Having => "HAVING",
            Self::GroupBy => "GROUP BY",
            Self::OrderBy => "ORDER BY",
            Self::DistinctOn => "DISTINCT ON",
            Self::Limit => "LIMIT",
            Self::Offset => "OFFSET",
            Self::Filter => "FILTER",
            Self::JoinOn => "JOIN/ON",
            Self::JoinUsing => "JOIN/USING",
            Self::FromFunction => "function in FROM",
            Self::FromSubselect => "sub-SELECT in FROM",
            Self::Values | Self::ValuesSingle => "VALUES",
            Self::Returning | Self::MergeReturning => "RETURNING",
            Self::UpdateSource => "UPDATE",
            Self::WindowPartition => "window PARTITION BY",
            Self::WindowOrder => "window ORDER BY",
            Self::WindowFrameRows => "window ROWS",
            Self::WindowFrameRange => "window RANGE",
            Self::WindowFrameGroups => "window GROUPS",
            Self::MergeWhen => "MERGE WHEN",
            Self::IndexExpression => "index expression",
            Self::IndexPredicate => "index predicate",
            Self::CallArgument => "CALL",
            Self::CycleMark => "CYCLE",
        }
    }

    /// The part of the analysed query that a sublink in this expression is
    /// in.
    fn sublink_place(self, target: TargetVersion) -> SublinkPlace {
        match self {
            // PostgreSQL 18 put the grouping expressions into the range
            // table.
            Self::GroupBy if target >= TargetVersion::Pg18 => SublinkPlace::RangeTable,
            Self::SelectTarget
            | Self::GroupBy
            | Self::OrderBy
            | Self::DistinctOn
            | Self::Filter
            | Self::UpdateSource
            | Self::ValuesSingle
            | Self::WindowPartition
            | Self::WindowOrder
            | Self::CallArgument
            | Self::CycleMark => SublinkPlace::Targets,
            Self::IndexExpression | Self::IndexPredicate => SublinkPlace::OnConflict,
            Self::MergeWhen => SublinkPlace::MergeAction,
            Self::Returning | Self::MergeReturning => SublinkPlace::Returning,
            Self::JoinOn | Self::JoinUsing => SublinkPlace::Join,
            Self::Where => SublinkPlace::Where,
            Self::Having => SublinkPlace::Having,
            Self::Offset => SublinkPlace::Offset,
            Self::Limit => SublinkPlace::Limit,
            Self::WindowFrameRows | Self::WindowFrameRange | Self::WindowFrameGroups => {
                SublinkPlace::WindowFrame
            }
            Self::FromFunction | Self::FromSubselect | Self::Values => SublinkPlace::RangeTable,
        }
    }

    /// `check_srf_call_placement`: where a set-returning call is refused.
    fn refuses_srf(self) -> bool {
        matches!(
            self,
            Self::Where
                | Self::Having
                | Self::Filter
                | Self::Limit
                | Self::Offset
                | Self::JoinOn
                | Self::JoinUsing
                | Self::FromSubselect
                | Self::Values
                | Self::Returning
                | Self::MergeReturning
                | Self::IndexExpression
                | Self::IndexPredicate
                | Self::CallArgument
                | Self::CycleMark
                | Self::UpdateSource
        )
    }

    /// `check_agglevels_and_constraints`: where an aggregate is refused.
    fn refuses_aggregate(self) -> bool {
        matches!(
            self,
            Self::Where
                | Self::Filter
                | Self::GroupBy
                | Self::Limit
                | Self::Offset
                | Self::JoinOn
                | Self::JoinUsing
                | Self::FromFunction
                | Self::FromSubselect
                | Self::Values
                | Self::ValuesSingle
                | Self::Returning
                | Self::MergeReturning
                | Self::IndexExpression
                | Self::IndexPredicate
                | Self::CallArgument
                | Self::CycleMark
                | Self::UpdateSource
                | Self::WindowFrameRows
                | Self::WindowFrameRange
                | Self::WindowFrameGroups
                | Self::MergeWhen
        )
    }

    /// `transformWindowFuncCall`: where a window function is refused, with
    /// its message.
    fn window_refusal(self) -> Option<String> {
        match self {
            Self::JoinOn | Self::JoinUsing => {
                Some("window functions are not allowed in JOIN conditions".to_owned())
            }
            Self::FromFunction => {
                Some("window functions are not allowed in functions in FROM".to_owned())
            }
            Self::WindowPartition
            | Self::WindowOrder
            | Self::WindowFrameRows
            | Self::WindowFrameRange
            | Self::WindowFrameGroups => {
                Some("window functions are not allowed in window definitions".to_owned())
            }
            Self::MergeWhen => {
                Some("window functions are not allowed in MERGE WHEN conditions".to_owned())
            }
            Self::IndexExpression => {
                Some("window functions are not allowed in index expressions".to_owned())
            }
            Self::IndexPredicate => {
                Some("window functions are not allowed in index predicates".to_owned())
            }
            Self::SelectTarget | Self::OrderBy | Self::DistinctOn => None,
            other => Some(format!(
                "window functions are not allowed in {}",
                other.name()
            )),
        }
    }

    /// The message `check_agglevels_and_constraints` raises here.
    fn aggregate_refusal(self) -> String {
        match self {
            Self::FromFunction => {
                "aggregate functions are not allowed in functions in FROM".to_owned()
            }
            Self::JoinOn | Self::JoinUsing => {
                "aggregate functions are not allowed in JOIN conditions".to_owned()
            }
            Self::FromSubselect => {
                "aggregate functions are not allowed in FROM clause of their own query level"
                    .to_owned()
            }
            Self::MergeWhen => {
                "aggregate functions are not allowed in MERGE WHEN conditions".to_owned()
            }
            Self::IndexExpression => {
                "aggregate functions are not allowed in index expressions".to_owned()
            }
            Self::IndexPredicate => {
                "aggregate functions are not allowed in index predicates".to_owned()
            }
            Self::WindowFrameRows => {
                "aggregate functions are not allowed in window ROWS".to_owned()
            }
            Self::WindowFrameRange => {
                "aggregate functions are not allowed in window RANGE".to_owned()
            }
            Self::WindowFrameGroups => {
                "aggregate functions are not allowed in window GROUPS".to_owned()
            }
            other => format!("aggregate functions are not allowed in {}", other.name()),
        }
    }
}

/// `JsonFormatType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg(feature = "since-pg16")]
enum JsonFormatKind {
    Default,
    Json,
    Jsonb,
}

/// `JsonReturning`: the RETURNING clause of a SQL/JSON construct.
#[derive(Clone, Debug)]
#[cfg(feature = "since-pg16")]
struct JsonReturning {
    ty: Option<TypeRef>,
    typmod: Typmod,
    format: JsonFormatKind,
    format_location: Option<usize>,
}

/// Which SQL/JSON query function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg(feature = "since-pg17")]
enum JsonOp {
    Exists,
    Query,
    Value,
}

/// The context item of a SQL/JSON query function.
#[cfg(feature = "since-pg17")]
enum JsonContext<'a> {
    /// An expression with its optional FORMAT clause.
    Expr(&'a Expr<'a>, Option<&'a JsonFormat<'a>>),
    /// A JSON_TABLE column's context: the row of the document, already
    /// json or jsonb.
    Typed,
}

/// The RETURNING part of a SQL/JSON query function.
#[cfg(feature = "since-pg17")]
enum JsonReturningSpec<'a> {
    None,
    Clause(&'a JsonReturningClause<'a>),
    /// A JSON_TABLE column's type and its optional FORMAT clause.
    Column(&'a CastType<'a>, Option<&'a JsonTableFormat<'a>>),
}

/// The parts of a SQL/JSON query function call.
#[cfg(feature = "since-pg17")]
struct JsonFuncParts<'a> {
    context: JsonContext<'a>,
    /// The path expression; `None` for a JSON_TABLE column's constant path.
    path: Option<&'a Expr<'a>>,
    passing: Option<&'a JsonPassing<'a>>,
    returning: JsonReturningSpec<'a>,
    wrapper: Option<&'a JsonWrapper>,
    quotes: Option<&'a JsonQuotes>,
    /// The ON EMPTY behavior and the start of its clause.
    on_empty: Option<(&'a JsonBehavior<'a>, usize)>,
    /// The ON ERROR behavior and the start of its clause.
    on_error: Option<(&'a JsonBehavior<'a>, usize)>,
    /// The JSON_TABLE column the call stands for, which changes the
    /// behavior diagnostics.
    column: Option<String>,
}

/// The GROUP BY clause of one level: its grouping expressions and, with
/// grouping sets, the expanded sets as lists of target indexes.
#[derive(Default)]
struct Grouping<'a> {
    entries: Vec<GroupEntry<'a>>,
    /// The target list index of each entry.
    refs: Vec<usize>,
    /// The expanded grouping sets, when the clause has any.
    sets: Option<Vec<Vec<usize>>>,
}

impl<'a> Grouping<'a> {
    /// `groupClauseCommonVars`: the entries in every grouping set.
    fn common(&self) -> Vec<GroupEntry<'a>> {
        let Some(sets) = &self.sets else {
            return self.entries.clone();
        };
        self.entries
            .iter()
            .zip(&self.refs)
            .filter(|(_, r)| sets.iter().all(|set| set.contains(r)))
            .map(|(e, _)| *e)
            .collect()
    }
}

/// The cross product of two lists of grouping sets, each pair united.
fn cross_union(left: &[Vec<usize>], right: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut out = Vec::with_capacity(left.len() * right.len());
    for l in left {
        for r in right {
            let mut u = l.clone();
            for x in r {
                if !u.contains(x) {
                    u.push(*x);
                }
            }
            out.push(u);
        }
    }
    out
}

/// One GROUP BY entry, for the ungrouped-column check.
#[derive(Clone, Copy, Debug)]
enum GroupEntry<'a> {
    /// A plain column reference.
    Var(crate::relation::Var),
    /// Any other expression, compared structurally.
    Expr(&'a Expr<'a>),
}

/// How PostgreSQL's `FigureColname` names an expression: the name and its
/// strength.
struct Colname {
    name: Option<String>,
    strength: u8,
}

impl<'a, 'c> Walker<'a, 'c> {
    fn types(&self) -> &Types<'c> {
        &self.resolver.coercer.types
    }

    fn catalog(&self) -> &'c Catalog {
        self.resolver.coercer.types.catalog
    }

    fn coercer(&self) -> &Coercer<'c> {
        &self.resolver.coercer
    }

    /// A node's span as a byte range, or an empty range at 0 when spans are
    /// off.
    /// A boxed node has the span of the node it holds.
    fn span<N>(&self, node: &'a N) -> std::ops::Range<usize>
    where
        N: ExplorerNode + ?Sized,
    {
        self.index.span(node).map_or(0..0, span_range)
    }

    /// The span of the node a [`NodeHandle`] names, as [`Self::span`] gives it.
    fn key_span(&self, key: NodeHandle) -> std::ops::Range<usize> {
        let (address, type_name) = key.parts();
        self.index
            .span_at(address, type_name)
            .map_or(0..0, span_range)
    }

    /// The text of a content token.
    fn text<T: recursa::TokenText + ?Sized>(&self, token: &'a T) -> &'a str {
        token.token_text()
    }

    /// A content token's span as a byte range, or an empty range at 0 when
    /// spans are off.
    fn text_span<N>(&self, token: &'a N) -> std::ops::Range<usize>
    where
        N: ExplorerNode + ?Sized,
    {
        self.index.span(token).map_or(0..0, span_range)
    }

    /// The value and the span of a gram.y `Sconst`.
    fn sconst(&self, handle: &'a Sconst<'a>) -> (String, std::ops::Range<usize>) {
        let (text, span) = match self.get(handle) {
            Sconst::Plain(t) => (self.text(t), self.text_span(t)),
            Sconst::Sequence(t) => (self.text(t), self.text_span(t)),
            Sconst::Escape(t) => (self.text(t), self.text_span(t)),
            Sconst::Dollar(t) => (self.text(t), self.text_span(t)),
            Sconst::Unicode(u) => {
                let u = self.get(u);
                return (self.unicode_string_value(u), self.text_span(&u.lit));
            }
        };
        (self.string_value(text), span)
    }

    /// The value of a string constant that is not a `U&'...'` one.
    fn string_value(&self, text: &str) -> String {
        let value = if text.starts_with('\'') && !self.settings.standard_conforming_strings {
            string_value(&format!("E{text}"), DEFAULT_UESCAPE)
        } else {
            string_value(text, DEFAULT_UESCAPE)
        };
        value.unwrap_or_else(|| text.to_owned())
    }

    /// The value of a `U&'...'` string constant, with its `UESCAPE` clause.
    fn unicode_string_value(&self, literal: &'a UnicodeStringLitWithEscape<'a>) -> String {
        let text = self.text(&literal.lit);
        let escape = literal.uescape.as_ref().map_or_else(
            || DEFAULT_UESCAPE.to_owned(),
            |suffix| self.uescape_value(suffix),
        );
        string_value(text, &escape).unwrap_or_else(|| text.to_owned())
    }

    /// The value of the string after `UESCAPE`, in each of its spellings.
    fn uescape_value(&self, handle: &'a UescapeSuffix<'a>) -> String {
        let raw = match self.get(&self.get(handle).escape_char) {
            UescapeString::Escape(t) => self.text(t),
            UescapeString::Dollar(t) => self.text(t),
            UescapeString::Sequence(t) => self.text(t),
            UescapeString::Plain(t) => self.text(t),
        };
        pgtk_sql::ident::sconst_bytes(raw)
            .map(|value| String::from_utf8_lossy(&value).into_owned())
            .unwrap_or_default()
    }

    /// A node, as the walk reads it: the node itself, through any
    /// `ArenaBox` that holds it.
    fn get<N: recursa::AsNode + ?Sized>(&self, node: &'a N) -> &'a N::Node {
        node.as_node()
    }

    /// The items of a list field.
    fn list<N>(&self, list: &'a [N]) -> &'a [N] {
        list
    }

    /// An optional field's node, through any `ArenaBox` that holds it.
    fn opt<N: recursa::AsNode>(&self, field: &'a Option<N>) -> Option<&'a N::Node> {
        field.as_ref().map(N::as_node)
    }

    /// References to the items of an AST list, in order, through any
    /// `ArenaBox` that holds them.
    fn refs<N: recursa::AsNode>(&self, list: &'a [N]) -> Vec<&'a N::Node> {
        list.iter().map(N::as_node).collect()
    }

    /// Fold an identifier's spelling.
    fn fold(&self, raw: &str, location: usize) -> Result<String> {
        match pgtk_sql::ident::fold_identifier(raw) {
            Ok(folded) => Ok(folded.name.into_owned()),
            Err(error) => Err(unsupported(
                format!("identifier {raw:?}: {error}"),
                Some(location..location),
            )),
        }
    }

    /// The word of an identifier token.
    fn plain_word<T>(&self, token: &'a T) -> Word<'a>
    where
        T: recursa::TokenText + ExplorerNode + ?Sized,
    {
        Word {
            raw: self.text(token),
            start: self.text_span(token).start,
            uescape: None,
        }
    }

    /// The word of a `U&"..."` identifier, with its `UESCAPE` clause.
    fn unicode_word(&self, handle: &'a pgtk_sql::tokens::UnicodeIdent<'a>) -> Word<'a> {
        let ident = self.get(handle);
        let pgtk_sql::tokens::UidentName::Text(t) = self.get(&ident.name);
        Word {
            uescape: ident.uescape.as_ref(),
            ..self.plain_word(t)
        }
    }

    /// The name PostgreSQL's scanner gives a word.
    fn fold_word_name(&self, word: Word<'a>) -> std::result::Result<String, String> {
        let folded = match word.uescape {
            None => pgtk_sql::ident::fold_identifier(word.raw),
            Some(uescape) => pgtk_sql::ident::fold_identifier_with_uescape(
                word.raw,
                &self.uescape_value(uescape),
            ),
        };
        folded
            .map(|folded| folded.name.into_owned())
            .map_err(|error| format!("identifier {:?}: {error}", word.raw))
    }

    /// Fold a word, as [`Self::fold`] folds an identifier's spelling.
    fn fold_word(&self, word: Word<'a>, location: usize) -> Result<String> {
        self.fold_word_name(word)
            .map_err(|message| unsupported(message, Some(location..location)))
    }

    fn col_id_word(&self, handle: &'a ColId<'a>) -> Word<'a> {
        match self.get(handle) {
            ColId::Text(t) => self.plain_word(t),
            ColId::Unicode(u) => self.unicode_word(u),
        }
    }

    fn col_id(&self, handle: &'a ColId<'a>) -> Result<(String, usize)> {
        let word = self.col_id_word(handle);
        Ok((self.fold_word(word, word.start)?, word.start))
    }

    /// A `NonReservedWord`, folded.
    fn non_reserved_word(&self, handle: &'a NonReservedWord<'a>) -> Result<String> {
        let word = match self.get(handle) {
            NonReservedWord::Text(t) => self.plain_word(t),
            NonReservedWord::Unicode(u) => self.unicode_word(u),
        };
        self.fold_word(word, word.start)
    }

    /// The bare alias of a DELETE, UPDATE or MERGE target.
    fn relation_alias_name(&self, handle: &'a RelationAliasName<'a>) -> Result<String> {
        let word = match self.get(handle) {
            RelationAliasName::Text(t) => self.plain_word(t),
            RelationAliasName::Unicode(u) => self.unicode_word(u),
        };
        self.fold_word(word, word.start)
    }

    fn alias_name_word(&self, handle: &'a AliasName<'a>) -> Word<'a> {
        match self.get(handle) {
            AliasName::Text(t) => self.plain_word(t),
            AliasName::Unicode(u) => self.unicode_word(u),
        }
    }

    fn alias_name(&self, handle: &'a AliasName<'a>) -> Result<(String, usize)> {
        let word = self.alias_name_word(handle);
        Ok((self.fold_word(word, word.start)?, word.start))
    }

    /// The word of a `type_function_name`.
    fn type_function_word(&self, handle: &'a type_function_name<'a>) -> Word<'a> {
        match self.get(handle) {
            type_function_name::Text(t) => self.plain_word(t),
            type_function_name::Unicode(u) => self.unicode_word(u),
        }
    }

    fn record_type(&mut self, handle: &'a Expr<'a>, typed: &Typed) {
        self.typed_exprs.insert(handle);
        self.analysis.expr_types.insert(
            handle,
            ExprType {
                ty: typed.ty,
                typmod: typed.typmod,
            },
        );
    }

    /// Record coercions applied to a node's result, after any earlier ones.
    fn record_coercions(&mut self, handle: &'a Expr<'a>, steps: Vec<Coercion>) {
        if steps.is_empty() {
            return;
        }
        let mut all = self
            .analysis
            .coercions
            .get(handle)
            .cloned()
            .unwrap_or_default();
        all.extend(steps);
        self.analysis.coercions.insert(handle, all);
    }

    // ----- statements -----

    fn statement(&mut self) -> Result<()> {
        let root = self.ast;
        match self.get(root) {
            Statement::Query(body) => {
                self.allow_into = true;
                let target_list = self.query_body(body, None, None, Vec::new())?;
                self.allow_into = false;
                if self.into_consumed {
                    // SELECT ... INTO is a CREATE TABLE AS.
                    self.set_result(&[])
                } else {
                    self.set_result(&target_list)
                }
            }
            Statement::Declare(d) => self.declare(d),
            Statement::CreateMaterializedView(m) => self.create_matview(m),
            Statement::Insert(i) => {
                let returning = self.insert(i)?;
                self.set_result(&returning)
            }
            Statement::Update(u) => {
                let returning = self.update(u)?;
                self.set_result(&returning)
            }
            Statement::Delete(d) => {
                let returning = self.delete(d)?;
                self.set_result(&returning)
            }
            Statement::Explain(e) => self.explain(e),
            Statement::With(w) => self.with_statement(w),
            #[cfg(feature = "since-pg15")]
            Statement::Merge(m) => {
                let returning = self.merge(m)?;
                self.set_result(&returning)
            }
            // transformStmt rewrites these at parse analysis.
            Statement::Call(c) => self.call_statement(c),
            Statement::CreateTable(t) => match self.get(&self.get(t).body) {
                CreateTableBody::AsQuery(a) => self.create_table_as(&self.get(a).source),
                _ => self.utility(),
            },
            // Describe answers these from the Session.
            Statement::Execute(e) => self.execute_statement(e),
            Statement::Fetch(f) => self.fetch_statement(f),
            Statement::Move(m) => self.move_statement(m),
            Statement::Show(s) => self.show_statement(s),
            // Utility Statements that change the Session. Each answers with
            // an empty Result Descriptor and reports its Session Effect.
            Statement::Prepare(p) => {
                self.utility()?;
                self.prepare_effect(p);
                Ok(())
            }
            Statement::Deallocate(d) => {
                self.utility()?;
                self.deallocate_effect(d)
            }
            Statement::Close(c) => {
                self.utility()?;
                self.close_effect(c)
            }
            Statement::Set(v) => {
                self.utility()?;
                self.set_effect(v)
            }
            Statement::Commit(_) | Statement::End(_) | Statement::Abort(_) => {
                self.utility()?;
                self.analysis.session_effect = Some(SessionEffect::TransactionEnd);
                Ok(())
            }
            Statement::Rollback(r) => {
                self.utility()?;
                self.analysis.session_effect = Some(match rollback_target(self.get(r)) {
                    None => SessionEffect::TransactionEnd,
                    Some(to) => SessionEffect::RollbackToSavepoint(self.col_id(&to.name)?.0),
                });
                Ok(())
            }
            Statement::Savepoint(s) => {
                self.utility()?;
                let name = self.col_id(&self.get(s).name)?.0;
                self.analysis.session_effect = Some(SessionEffect::Savepoint(name));
                Ok(())
            }
            Statement::Release(r) => {
                self.utility()?;
                let name = self.col_id(&self.get(r).name)?.0;
                self.analysis.session_effect = Some(SessionEffect::ReleaseSavepoint(name));
                Ok(())
            }
            // Utility Statements with a query inside them, which parse
            // analysis leaves for execution: CREATE VIEW, CREATE RULE,
            // PREPARE and COPY (query) among them.
            _ => self.utility(),
        }
    }

    /// One query, at any level: the SELECT with its ORDER BY and LIMIT,
    /// looking through parentheses. `extra_order_by` and `extra_limit` are
    /// clauses written outside the parentheses, which `insertSelectOptions`
    /// pushes into the SELECT.
    fn query_body(
        &mut self,
        body: &'a QueryBody<'a>,
        extra_order_by: Option<&'a OrderByClause<'a>>,
        extra_limit: Option<&'a LimitOffsetClause<'a>>,
        extra_locking: Vec<&'a ForUpdateClause<'a>>,
    ) -> Result<Vec<TargetEntry>> {
        let body = self.get(body);
        // The LIMIT and locking clauses, in either written order; FOR READ
        // ONLY is no locking at all.
        let (own_limit, own_locking) = self.limit_locking(body.limit_locking.as_deref());
        // insertSelectOptions appends the outer locking clauses to the
        // inner ones.
        let mut locking = own_locking;
        locking.extend(extra_locking);
        let order_by = match (self.opt(&body.order_by), extra_order_by) {
            (Some(_), Some(extra)) => {
                return Err(
                    Diagnostic::new("42601", "multiple ORDER BY clauses not allowed")
                        .at(self.span(extra).start)
                        .into(),
                );
            }
            (inner, extra) => inner.or(extra),
        };
        let limit_offset = match (own_limit, extra_limit) {
            (Some(_), Some(extra)) => {
                return Err(
                    Diagnostic::new("42601", "multiple LIMIT clauses not allowed")
                        .at(self.span(extra).start)
                        .into(),
                );
            }
            (inner, extra) => inner.or(extra),
        };
        // insertSelectOptions: WITH TIES needs an ORDER BY and no SKIP LOCKED.
        if let Some(lo) = limit_offset
            && let Some(limit) = match self.get(lo) {
                LimitOffsetClause::LimitOffset(x) => Some(self.get(&self.get(x).limit)),
                LimitOffsetClause::OffsetLimit(x) => self.opt(&self.get(x).limit),
            }
            && let LimitingClause::FetchFirst(f) = self.get(limit)
            && self.fetch_with_ties(f)
        {
            if order_by.is_none() {
                return Err(Diagnostic::new(
                    "42601",
                    "WITH TIES cannot be specified without ORDER BY clause",
                )
                .into());
            }
            for &l in &locking {
                if self
                    .get(l)
                    .wait
                    .as_ref()
                    .is_some_and(|w| matches!(self.get(w), ForUpdateWait::SkipLocked))
                {
                    return Err(Diagnostic::new(
                        "42601",
                        "SKIP LOCKED and WITH TIES options cannot be used together",
                    )
                    .into());
                }
            }
        }
        match self.get(&body.clause) {
            SelectClause::Parens(p) => {
                let inner = self.get(&self.get(p).inner);
                if let Some(with) = &inner.with {
                    self.with_clause(with)?;
                }
                self.query_body(&inner.body, order_by, limit_offset, locking)
            }
            SelectClause::Select(select) => {
                let select = self.get(select);
                let target_list = self.select(select, order_by, limit_offset, &locking)?;
                self.analysis
                    .target_lists
                    .insert(select, target_list.clone());
                Ok(target_list)
            }
            SelectClause::Values(v) => self.values_query(v, order_by, limit_offset, &locking),
            SelectClause::Table(t) => self.table_query(t, order_by, limit_offset, &locking),
            SelectClause::Union(..) | SelectClause::Except(..) | SelectClause::Intersect(..) => {
                self.set_operation(&body.clause, order_by, limit_offset, &locking)
            }
        }
    }

    /// `parse_sub_analyze`: one query level below the current one, which
    /// sees the current level's names as outer references.
    fn subquery(
        &mut self,
        scope: &Scope,
        sub: &'a Subquery<'a>,
        lateral: bool,
    ) -> Result<Vec<TargetEntry>> {
        self.subquery_with(scope, sub, lateral, true)
    }

    /// `parse_sub_analyze` with `p_resolve_unknowns` chosen by the caller.
    fn subquery_with(
        &mut self,
        scope: &Scope,
        sub: &'a Subquery<'a>,
        lateral: bool,
        resolve_unknowns: bool,
    ) -> Result<Vec<TargetEntry>> {
        let sub = self.get(sub);
        self.sub_level(scope, lateral, resolve_unknowns, |w| {
            if let Some(ref with) = sub.with {
                w.with_clause(with)?;
            }
            w.query_body(&sub.body, None, None, Vec::new())
        })
    }

    /// One query level below the current one: `scope` becomes an outer
    /// level, the per-level state is fresh, and `f` analyses the query.
    fn sub_level<F>(
        &mut self,
        scope: &Scope,
        lateral: bool,
        resolve_unknowns: bool,
        f: F,
    ) -> Result<Vec<TargetEntry>>
    where
        F: FnOnce(&mut Self) -> Result<Vec<TargetEntry>>,
    {
        let mut snapshot = scope.clone();
        snapshot.lateral_active = lateral;
        self.outer.push(snapshot);
        self.outer_kinds.push(self.expr_kind);
        let saved = (
            self.expr_kind,
            (self.has_aggs, self.has_target_srfs),
            (
                std::mem::take(&mut self.agg_locations),
                std::mem::take(&mut self.grouping_calls),
            ),
            self.in_agg_args,
            self.resolve_unknowns,
            self.allow_into,
            self.set_op_member,
        );
        let saved_windows = (
            std::mem::take(&mut self.windows),
            self.has_window_funcs,
            std::mem::take(&mut self.window_locations),
        );
        let saved_srf = self.last_srf.take();
        let saved_collate = (
            std::mem::take(&mut self.clause_exprs),
            std::mem::replace(&mut self.expr_depth, 0),
            std::mem::take(&mut self.extra_sortgroup_refs),
        );
        self.has_aggs = false;
        self.has_target_srfs = false;
        self.in_agg_args = 0;
        self.resolve_unknowns = resolve_unknowns;
        self.allow_into = false;
        self.set_op_member = false;
        self.has_window_funcs = false;
        self.relations.queries.enter();
        let result = f(self);
        self.outer.pop();
        self.outer_kinds.pop();
        (
            self.expr_kind,
            (self.has_aggs, self.has_target_srfs),
            (self.agg_locations, self.grouping_calls),
            self.in_agg_args,
            self.resolve_unknowns,
            self.allow_into,
            self.set_op_member,
        ) = saved;
        (self.windows, self.has_window_funcs, self.window_locations) = saved_windows;
        self.last_srf = saved_srf;
        (
            self.clause_exprs,
            self.expr_depth,
            self.extra_sortgroup_refs,
        ) = saved_collate;
        let here = self.level();
        if self.outer_agg_levels.contains(&here) {
            self.has_aggs = true;
        }
        self.outer_agg_levels.retain(|&l| l < here);
        let place = self.expr_kind.sublink_place(self.settings.target_version());
        self.relations.queries.leave(place, result.is_ok());
        result
    }

    /// `transformSetOperationStmt` over a set operation tree.
    fn set_operation(
        &mut self,
        clause: &'a SelectClause<'a>,
        order_by: Option<&'a OrderByClause<'a>>,
        limit_offset: Option<&'a LimitOffsetClause<'a>>,
        locking: &[&'a ForUpdateClause<'a>],
    ) -> Result<Vec<TargetEntry>> {
        let mut leaves: Vec<SetLeaf<'a>> = Vec::new();
        let tree = self.set_tree(clause, &mut leaves);
        // The set operation's own level: its WITH queries, and nothing else.
        let level_scope = self.level_scope();
        // determineRecursiveColTypes: a recursive WITH query's body ends
        // here, and its columns come from the non-recursive term.
        let recursive = self.recursive_top.take();
        if recursive.is_some() && self.recursion.is_some() {
            let form_ok = matches!(
                tree,
                SetTree::Op {
                    op: SetOpKind::Union,
                    ..
                }
            );
            let plain = |t: &SetTree| match t {
                SetTree::Leaf(i) => self.leaf_is_plain(&leaves[*i]),
                SetTree::Op { .. } => false,
            };
            let sides_leaf = match &tree {
                SetTree::Op { left, right, .. } => (plain(left), plain(right)),
                SetTree::Leaf(_) => (false, false),
            };
            let order_by_at = order_by.map(|o| {
                let clause = self.get(o);
                self.list(&clause.items)
                    .first()
                    .map_or(NO_LOCATION, |i| self.span(&self.get(i).expr).start)
            });
            let mut limit_at = None;
            let mut offset_at = None;
            if let Some(lo) = limit_offset {
                let (limit, offset) = match self.get(lo) {
                    LimitOffsetClause::LimitOffset(x) => {
                        let x = self.get(x);
                        (Some(self.get(&x.limit)), self.opt(&x.offset))
                    }
                    LimitOffsetClause::OffsetLimit(x) => {
                        let x = self.get(x);
                        (self.opt(&x.limit), Some(self.get(&x.offset)))
                    }
                };
                limit_at = limit.map(|l| match self.get(l) {
                    LimitingClause::Limit(x) => self.span(&self.get(x).count).start,
                    LimitingClause::FetchFirst(_) => self.span(l).start,
                });
                offset_at = offset.map(|o| match self.get(o) {
                    OffsetClause::Count(c) => self.span(&self.get(c).count).start,
                    OffsetClause::Rows(r) => self.span(&self.get(r).count).start,
                });
            }
            if let Some(state) = self.recursion.as_mut() {
                state.form_ok = form_ok;
                state.order_by = order_by_at;
                state.limit = limit_at;
                state.offset = offset_at;
                state.locking = !locking.is_empty();
                state.sides_leaf = sides_leaf;
            }
        }
        let columns = self.set_node(&tree, &leaves, &level_scope, recursive.is_some())?;
        self.allow_into = false;
        // The result: the leftmost query's names with the merged types.
        // transformSetOperationStmt marks no origins.
        let mut target_list: Vec<TargetEntry> = columns
            .iter()
            .map(|c| TargetEntry {
                collation_state: c.state,
                collation: c.state.resolved(),
                name: c.name.clone(),
                ty: c.ty,
                typmod: c.typmod,
                origin: None,
                junk: false,
                location: c.leftmost_location,
                fields: None,
                literal: None,
            })
            .collect();
        let count = target_list.len();
        // ORDER BY sees the result columns only, through a join-like entry.
        let mut scope = level_scope;
        scope.rtable.push(crate::relation::RangeTableEntry {
            kind: RteKind::SetOperation {
                columns: columns.iter().map(|c| (c.ty, c.typmod)).collect(),
                collations: columns.iter().map(|c| c.state.resolved()).collect(),
            },
            alias: None,
            eref_name: "unnamed_join".to_owned(),
            colnames: columns.iter().map(|c| c.name.clone()).collect(),
            location: NO_LOCATION,
            composite_only: false,
        });
        scope.namespace.push(NamespaceItem {
            rel_visible: false,
            ..NamespaceItem::plain(1)
        });
        let mut target_exprs: Vec<Option<&'a Expr<'a>>> = vec![None; count];
        self.sort_clause(&scope, order_by, &mut target_list, &mut target_exprs)?;
        if target_list.len() != count {
            return Err(Diagnostic::new(
                "0A000",
                "invalid UNION/INTERSECT/EXCEPT ORDER BY clause",
            )
            .detail("Only result column names can be used, not expressions or functions.")
            .hint("Add the expression/function to every SELECT, or move the UNION into a FROM clause.")
            .at(target_list[count].location)
            .into());
        }
        self.limit_clause(&scope, limit_offset)?;
        for &l in locking {
            self.locking_clause(&scope, l, Some("UNION/INTERSECT/EXCEPT"))?;
        }
        self.lock_refusal = Some("UNION/INTERSECT/EXCEPT");
        Ok(target_list)
    }

    /// Whether a set operation member is one query rather than a
    /// parenthesised set operation of its own.
    fn leaf_is_plain(&self, leaf: &SetLeaf<'a>) -> bool {
        let SetLeaf::Parens(sub) = leaf else {
            return true;
        };
        let mut body = &self.get(*sub).body;
        loop {
            match self.get(&self.get(body).clause) {
                SelectClause::Parens(p) => body = &self.get(&self.get(p).inner).body,
                SelectClause::Select(_) | SelectClause::Values(_) | SelectClause::Table(_) => {
                    return true;
                }
                SelectClause::Union(..)
                | SelectClause::Except(..)
                | SelectClause::Intersect(..) => return false,
            }
        }
    }

    /// The tree of a set operation clause, with its member queries
    /// collected in order.
    fn set_tree(&self, clause: &'a SelectClause<'a>, leaves: &mut Vec<SetLeaf<'a>>) -> SetTree {
        let leaf = |leaves: &mut Vec<SetLeaf<'a>>, l: SetLeaf<'a>| {
            leaves.push(l);
            SetTree::Leaf(leaves.len() - 1)
        };
        let all = |q: Option<&'a SetQuantifier>| {
            matches!(q.map(|q| self.get(q)), Some(SetQuantifier::All))
        };
        match self.get(clause) {
            SelectClause::Union(l, op, r) => {
                let left = self.set_tree(l, leaves);
                let right = self.set_tree(r, leaves);
                SetTree::Op {
                    op: SetOpKind::Union,
                    all: all(self.get(op).quantifier.as_ref()),
                    left: Box::new(left),
                    right: Box::new(right),
                }
            }
            SelectClause::Except(l, op, r) => {
                let left = self.set_tree(l, leaves);
                let right = self.set_tree(r, leaves);
                SetTree::Op {
                    op: SetOpKind::Except,
                    all: all(self.get(op).quantifier.as_ref()),
                    left: Box::new(left),
                    right: Box::new(right),
                }
            }
            SelectClause::Intersect(l, op, r) => {
                let left = self.set_tree(l, leaves);
                let right = self.set_tree(r, leaves);
                SetTree::Op {
                    op: SetOpKind::Intersect,
                    all: all(self.get(op).quantifier.as_ref()),
                    left: Box::new(left),
                    right: Box::new(right),
                }
            }
            SelectClause::Select(h) => leaf(leaves, SetLeaf::Select(h)),
            SelectClause::Values(v) => leaf(leaves, SetLeaf::Values(v)),
            SelectClause::Table(t) => leaf(leaves, SetLeaf::Table(t)),
            SelectClause::Parens(p) => leaf(leaves, SetLeaf::Parens(&self.get(p).inner)),
        }
    }

    /// `transformSetOperationTree` over one node of the grouped chain.
    /// `top` is the top node of a recursive WITH query's body.
    fn set_node(
        &mut self,
        tree: &SetTree,
        leaves: &[SetLeaf<'a>],
        level_scope: &Scope,
        top: bool,
    ) -> Result<Vec<SetColumn>> {
        match tree {
            SetTree::Leaf(i) => self.set_leaf(leaves[*i], *i == 0, level_scope),
            SetTree::Op {
                op,
                all,
                left,
                right,
            } => {
                // checkWellFormedRecursion: where a recursive reference may
                // not appear.
                let saved_context = self.recursion_context;
                if *op == SetOpKind::Intersect && *all {
                    self.recursion_context = RecursionContext::Intersect;
                } else if *op == SetOpKind::Except && *all {
                    self.recursion_context = RecursionContext::Except;
                }
                let l = self.set_node(left, leaves, level_scope, false);
                self.recursion_context = saved_context;
                let l = l?;
                if top {
                    self.fix_recursive_columns(&l)?;
                }
                if *op == SetOpKind::Except {
                    self.recursion_context = RecursionContext::Except;
                } else if *op == SetOpKind::Intersect && *all {
                    self.recursion_context = RecursionContext::Intersect;
                }
                let r = self.set_node(right, leaves, level_scope, false);
                self.recursion_context = saved_context;
                let r = r?;
                let context = match op {
                    SetOpKind::Union => "UNION",
                    SetOpKind::Intersect => "INTERSECT",
                    SetOpKind::Except => "EXCEPT",
                };
                if l.len() != r.len() {
                    let at = r
                        .iter()
                        .map(|c| c.location)
                        .filter(|l| *l != NO_LOCATION)
                        .min()
                        .unwrap_or(NO_LOCATION);
                    return Err(Diagnostic::new(
                        "42601",
                        format!("each {context} query must have the same number of columns"),
                    )
                    .at(at)
                    .into());
                }
                let mut out = Vec::with_capacity(l.len());
                for (lc, rc) in l.iter().zip(&r) {
                    let types = self.types();
                    let rescoltype = match self.coercer().common_type(&[lc.ty, rc.ty]) {
                        Ok(t) => t,
                        Err((p, n)) => {
                            let at = if n == rc.ty { rc.location } else { lc.location };
                            let d = Diagnostic::new(
                                "42804",
                                format!(
                                    "{context} types {} and {} cannot be matched",
                                    types.format(p),
                                    types.format(n)
                                ),
                            )
                            .at(at);
                            return Err(self
                                .explain_mismatch(
                                    d,
                                    (None, lc.location, lc.ty),
                                    (None, rc.location, rc.ty),
                                )
                                .into());
                        }
                    };
                    for c in [lc, rc] {
                        let known = !types.is_unknown(c.ty);
                        if (known && c.ty != rescoltype) || c.literal.is_some() {
                            let form = match c.literal {
                                None => Form::Other,
                                Some(ref text) => Form::Const {
                                    is_null: false,
                                    text: Some(text.clone()),
                                },
                            };
                            let typed = Typed {
                                ty: c.ty,
                                typmod: c.typmod,
                                form,
                                location: c.location,
                                returns_set: false,
                            };
                            self.coercer()
                                .coerce_to_common_type(&typed, rescoltype, context)?;
                        }
                    }
                    let typmod =
                        if lc.ty == rescoltype && rc.ty == rescoltype && lc.typmod == rc.typmod {
                            lc.typmod
                        } else {
                            -1
                        };
                    let best = if (types.is_unknown(lc.ty) && !types.is_unknown(rc.ty))
                        || (lc.ty != rescoltype && rc.ty == rescoltype)
                    {
                        rc.location
                    } else {
                        lc.location
                    };
                    if !(*op == SetOpKind::Union && *all)
                        && types.equality_operator(rescoltype).is_none()
                    {
                        return Err(Diagnostic::new(
                            "42883",
                            format!(
                                "could not identify an equality operator for type {}",
                                types.format(rescoltype)
                            ),
                        )
                        .at(best)
                        .into());
                    }
                    // select_common_collation over the two columns, each
                    // with its strength; a UNION ALL takes a conflict.
                    let mut ctx = CollContext::new();
                    for side in [lc, rc] {
                        self.merge_collation_state(
                            side.state.collation,
                            side.state.strength,
                            side.state.location,
                            side.state.collation2,
                            side.state.location2,
                            &mut ctx,
                        )?;
                    }
                    let collation = if ctx.strength == Strength::Conflict {
                        if *op == SetOpKind::Union && *all {
                            None
                        } else {
                            return Err(self.implicit_mismatch(&ctx).into());
                        }
                    } else {
                        ctx.collation
                    };
                    let state = CollContext {
                        collation,
                        strength: if collation.is_some() {
                            Strength::Implicit
                        } else {
                            Strength::None
                        },
                        location: best,
                        collation2: None,
                        location2: NO_LOCATION,
                    };
                    out.push(SetColumn {
                        name: lc.name.clone(),
                        ty: rescoltype,
                        typmod,
                        state,
                        origin: lc.origin,
                        location: best,
                        leftmost_location: lc.leftmost_location,
                        literal: None,
                    });
                }
                Ok(out)
            }
        }
    }

    /// `determineRecursiveColTypes`: the non-recursive term's columns
    /// become the recursive WITH query's columns, so its recursive term
    /// can refer to it.
    fn fix_recursive_columns(&mut self, left: &[SetColumn]) -> Result<()> {
        let Some(state) = self.recursion.clone() else {
            return Ok(());
        };
        let text = self.types().builtin(Builtin::Text);
        let entry = &self.outer[state.level].ctes[state.index];
        let aliases: Vec<String> = entry.columns.iter().map(|c| c.name.clone()).collect();
        let mut columns = Vec::with_capacity(left.len());
        for (i, c) in left.iter().enumerate() {
            // An unknown column reads as text with the default collation.
            let (ty, typmod, collation) = if self.types().is_unknown(c.ty) {
                (text, -1, self.type_collation(text))
            } else {
                (c.ty, c.typmod, c.state.resolved())
            };
            columns.push(CteColumn {
                collation,
                name: aliases.get(i).cloned().unwrap_or_else(|| c.name.clone()),
                ty,
                typmod,
                origin: c.origin,
                fields: None,
            });
        }
        if columns.len() < aliases.len() {
            return Err(Diagnostic::new(
                "42P10",
                format!(
                    "WITH query \"{}\" has {} columns available but {} columns specified",
                    state.name,
                    columns.len(),
                    aliases.len()
                ),
            )
            .at(state.location)
            .into());
        }
        let entry = &mut self.outer[state.level].ctes[state.index];
        entry.columns = columns.clone();
        entry.columns_known = true;
        if let Some(state) = self.recursion.as_mut() {
            state.fixed = Some(columns);
            state.term_depth = self.subquery_depth;
        }
        Ok(())
    }

    /// One member query of a set operation, analysed one level down with
    /// its unknown literals kept.
    fn set_leaf(
        &mut self,
        leaf: SetLeaf<'a>,
        first: bool,
        level_scope: &Scope,
    ) -> Result<Vec<SetColumn>> {
        let allow_into = first && self.allow_into;
        let scope = level_scope.clone();
        let entries = self.sub_level(&scope, false, false, |w| {
            w.allow_into = allow_into;
            w.set_op_member = !first;
            match leaf {
                SetLeaf::Select(h) => w.select(h, None, None, &[]),
                SetLeaf::Values(v) => w.values_query(v, None, None, &[]),
                SetLeaf::Table(t) => w.table_query(t, None, None, &[]),
                SetLeaf::Parens(sub) => {
                    let sub = w.get(sub);
                    if let Some(ref with) = sub.with {
                        w.with_clause(with)?;
                    }
                    w.query_body(&sub.body, None, None, Vec::new())
                }
            }
        })?;
        // No locking clause gets to a member of a set operation.
        self.relations.queries.sublink_is_entry(0);
        Ok(entries
            .into_iter()
            .filter(|t| !t.junk)
            .map(|t| SetColumn {
                name: t.name,
                ty: t.ty,
                typmod: t.typmod,
                state: t.collation_state,
                origin: t.origin,
                location: t.location,
                leftmost_location: t.location,
                literal: t.literal,
            })
            .collect())
    }

    /// `transformValuesClause`.
    fn values_query(
        &mut self,
        v: &'a ValuesBody<'a>,
        order_by: Option<&'a OrderByClause<'a>>,
        limit_offset: Option<&'a LimitOffsetClause<'a>>,
        locking: &[&'a ForUpdateClause<'a>],
    ) -> Result<Vec<TargetEntry>> {
        let mut scope = self.level_scope();
        let saved_kind = self.expr_kind;
        self.expr_kind = ExprKind::Values;
        let mut columns: Vec<Vec<(&'a Expr<'a>, Typed)>> = Vec::new();
        for row in self.list(&self.get(v).rows) {
            let written = self.refs(&self.get(row).values);
            // transformExpressionList: `t.*` expands to the columns.
            let mut exprs: Vec<(&'a Expr<'a>, Option<TargetEntry>)> = Vec::new();
            for e in written {
                if let Expr::QualRef(q_handle) = self.get(e)
                    && self.qref_star(q_handle)
                {
                    for entry in self.expand_qualified_star(&scope, q_handle)? {
                        exprs.push((e, Some(entry)));
                    }
                    continue;
                }
                exprs.push((e, None));
            }
            if !columns.is_empty() && columns.len() != exprs.len() {
                let at = exprs
                    .first()
                    .map_or(self.span(row).start, |(e, _)| self.span(e).start);
                return Err(
                    Diagnostic::new("42601", "VALUES lists must all be the same length")
                        .at(at)
                        .into(),
                );
            }
            if columns.is_empty() {
                columns.resize_with(exprs.len(), Vec::new);
            }
            for (i, (e, expanded)) in exprs.iter().enumerate() {
                let t = match expanded {
                    Some(entry) => Typed {
                        ty: entry.ty,
                        typmod: entry.typmod,
                        form: Form::Var,
                        location: entry.location,
                        returns_set: false,
                    },
                    None => self.expr(&scope, e)?,
                };
                columns[i].push((*e, t));
            }
        }
        self.expr_kind = saved_kind;
        let mut coltypes: Vec<(TypeRef, Typmod)> = Vec::with_capacity(columns.len());
        let mut colcollations: Vec<Option<pgtk_catalog::Handle<Collation>>> =
            Vec::with_capacity(columns.len());
        for col in &columns {
            let types_of: Vec<TypeRef> = col.iter().map(|(_, t)| t.ty).collect();
            let coltype = match self.coercer().common_type(&types_of) {
                Ok(t) => t,
                Err((p, n)) => {
                    let at = col
                        .iter()
                        .find(|(_, t)| t.ty == n)
                        .map_or(NO_LOCATION, |(_, t)| t.location);
                    let d = Diagnostic::new(
                        "42804",
                        format!(
                            "VALUES types {} and {} cannot be matched",
                            self.types().format(p),
                            self.types().format(n)
                        ),
                    )
                    .at(at);
                    let side = |ty: TypeRef| {
                        col.iter()
                            .find(|(_, t)| self.types().base_type(t.ty) == ty)
                            .map(|(e, t)| (Some(self.span(e)), t.location, t.ty))
                    };
                    let d = match (side(p), side(n)) {
                        (Some(first), Some(offender)) => self.explain_mismatch(d, first, offender),
                        _ => d,
                    };
                    return Err(d.into());
                }
            };
            for (e, t) in col {
                if t.ty != coltype {
                    let steps = self.coercer().coerce_to_common_type(t, coltype, "VALUES")?;
                    self.record_coercions(e, steps);
                }
            }
            let typmod = if col.iter().all(|(_, t)| t.ty == coltype)
                && col.windows(2).all(|w| w[0].1.typmod == w[1].1.typmod)
            {
                col.first().map_or(-1, |(_, t)| t.typmod)
            } else {
                -1
            };
            coltypes.push((coltype, typmod));
            let exprs: Vec<&'a Expr<'a>> = col.iter().map(|(e, _)| *e).collect();
            colcollations.push(self.select_common_collation(&scope, &exprs, true)?);
        }
        let count = coltypes.len();
        scope.rtable.push(crate::relation::RangeTableEntry {
            kind: RteKind::Values {
                columns: coltypes.clone(),
                collations: colcollations.clone(),
            },
            alias: None,
            eref_name: "*VALUES*".to_owned(),
            colnames: (1..=count).map(|i| format!("column{i}")).collect(),
            location: self.span(v).start,
            composite_only: false,
        });
        scope.namespace.push(NamespaceItem::plain(1));
        let mut target_list: Vec<TargetEntry> = coltypes
            .iter()
            .enumerate()
            .map(|(i, (ty, typmod))| TargetEntry {
                collation_state: CollContext::implicit(
                    colcollations.get(i).copied().flatten(),
                    NO_LOCATION,
                ),
                collation: colcollations.get(i).copied().flatten(),
                name: format!("column{}", i + 1),
                ty: *ty,
                typmod: *typmod,
                origin: None,
                junk: false,
                location: NO_LOCATION,
                fields: None,
                literal: None,
            })
            .collect();
        let mut target_exprs: Vec<Option<&'a Expr<'a>>> = vec![None; count];
        self.sort_clause(&scope, order_by, &mut target_list, &mut target_exprs)?;
        self.limit_clause(&scope, limit_offset)?;
        for &l in locking {
            self.locking_clause(&scope, l, None)?;
        }
        self.lock_refusal = None;
        Ok(target_list)
    }

    /// `TABLE name`: `SELECT * FROM name`.
    fn table_query(
        &mut self,
        t: &'a TableStmt<'a>,
        order_by: Option<&'a OrderByClause<'a>>,
        limit_offset: Option<&'a LimitOffsetClause<'a>>,
        locking: &[&'a ForUpdateClause<'a>],
    ) -> Result<Vec<TargetEntry>> {
        let mut scope = self.level_scope();
        let (name, _) = self.relation_expr(&self.get(t).relation);
        let location = self.span(name).start;
        let (schema, relname) = self.qualified_name(name, location)?;
        let rt_index = self.relations.add_range_table_entry(
            &mut scope,
            schema.as_deref(),
            &relname,
            None,
            &[],
            true,
            location,
        )?;
        scope.namespace.push(NamespaceItem::plain(rt_index));
        self.expr_kind = ExprKind::SelectTarget;
        let mut target_list = self.expand_all_tables(&scope, location)?;
        for e in &mut target_list {
            e.location = location;
        }
        let mut target_exprs: Vec<Option<&'a Expr<'a>>> = vec![None; target_list.len()];
        self.sort_clause(&scope, order_by, &mut target_list, &mut target_exprs)?;
        self.limit_clause(&scope, limit_offset)?;
        for &l in locking {
            self.locking_clause(&scope, l, None)?;
        }
        self.lock_refusal = None;
        Ok(target_list)
    }

    /// The name a SHOW or a SET writes, folded and joined with dots.
    fn parameter_name(&self, name: &'a ParameterName<'a>) -> Result<String> {
        let name = self.get(name);
        let (first, _) = self.col_id(&name.first)?;
        let mut parts = vec![first];
        for part in self.list(&name.rest) {
            let (part, _) = self.col_id(&self.get(part).0)?;
            parts.push(part);
        }
        Ok(parts.join("."))
    }

    /// The folded parts of a `qualified_name`, the first one first.
    fn qualified_name_parts(&self, qn: &'a QualifiedName<'a>) -> Result<Vec<String>> {
        let qn = self.get(qn);
        let (first, _) = self.col_id(&qn.first)?;
        let mut parts = vec![first];
        if let Some(ref rest) = qn.rest {
            let rest = self.get(rest);
            parts.push(self.col_label(&self.get(&rest.second).name)?);
            if let Some(ref third) = rest.third {
                parts.push(self.col_label(&self.get(third).name)?);
            }
        }
        Ok(parts)
    }

    /// The folded parts of an `any_name`, the first one first.
    fn any_name_parts(&self, name: &'a AnyName<'a>) -> Result<Vec<String>> {
        match self.get(name) {
            AnyName::Short(qn) => self.qualified_name_parts(qn),
            AnyName::Long(long) => {
                let long = self.get(long);
                let (first, _) = self.col_id(&long.first)?;
                let mut parts = vec![
                    first,
                    self.col_label(&self.get(&long.second).name)?,
                    self.col_label(&self.get(&long.third).name)?,
                ];
                for part in self.list(&long.more) {
                    parts.push(self.col_label(&self.get(part).name)?);
                }
                Ok(parts)
            }
        }
    }

    /// `UtilityTupleDescriptor` for an EXECUTE: the Result Descriptor of
    /// the prepared statement the Session holds. The argument expressions
    /// are not analysed and their count is not checked, because PostgreSQL
    /// does both only when the Statement runs.
    ///
    /// A name the Session does not hold answers with no columns, as
    /// `UtilityTupleDescriptor` does: raising `26000` there is "not our
    /// business", and PostgreSQL raises it when the Statement runs.
    fn execute_statement(&mut self, e: &'a ExecuteStmt<'a>) -> Result<()> {
        let stmt = self.get(e);
        let (name, _) = self.col_id(&stmt.name)?;
        let session = self.session;
        let Some(prepared) = session.prepared(&name) else {
            return self.utility();
        };
        let columns = self.revalidate(prepared)?;
        self.analysis.result = ResultDescriptor {
            columns,
            params: self.finish_params()?,
        };
        Ok(())
    }

    /// `RevalidateCachedQuery`: the prepared query is analysed again
    /// against the Catalog as it is now, so an EXECUTE answers with the
    /// Diagnostic the query raises now, and with the tables the columns
    /// come from now. The plan cache refuses a prepared statement whose
    /// result columns changed, because a client is not ready for that.
    ///
    /// A prepared statement the caller built without the text of its
    /// PREPARE answers from the Result Descriptor it holds.
    fn revalidate(&self, prepared: &PreparedStatement) -> Result<Vec<ResultColumn>> {
        if prepared.source.is_empty() {
            return Ok(prepared.result.columns.clone());
        }
        let analyzer = Analyzer::new(self.catalog(), self.settings.clone());
        let (result, reads_tables) = match analyzer.prepared_query(&prepared.source) {
            Ok(result) => result,
            // The Diagnostic is about the text of the PREPARE, so it keeps
            // the position it has there and loses the spans.
            Err(AnalyzeError::Diagnostic(mut d)) => {
                d.location = None;
                d.span = None;
                d.explanation = crate::Explanation::default();
                return Err(AnalyzeError::Diagnostic(d));
            }
            Err(other) => return Err(other),
        };
        let same = result.columns.len() == prepared.result.columns.len()
            && result
                .columns
                .iter()
                .zip(&prepared.result.columns)
                .all(|(a, b)| a.name == b.name && a.ty == b.ty && a.typmod == b.typmod);
        // A change to a table invalidates the plans that read the table. A
        // change to a composite type that a plan only holds values of does
        // not, so such a plan still answers as it did.
        if !same && !reads_tables {
            return Ok(prepared.result.columns.clone());
        }
        if !same {
            return Err(Diagnostic::new("0A000", "cached plan must not change result type").into());
        }
        Ok(result.columns)
    }

    /// `UtilityTupleDescriptor` for a FETCH: the Result Descriptor of the
    /// cursor the Session holds. The direction is not checked, because
    /// PostgreSQL checks it only when the Statement runs.
    fn fetch_statement(&mut self, f: &'a FetchStmt<'a>) -> Result<()> {
        let cursor = &self.get(f).cursor;
        let columns = self.cursor_columns(cursor)?;
        self.analysis.result = ResultDescriptor {
            columns,
            params: self.finish_params()?,
        };
        Ok(())
    }

    /// A MOVE reads the same cursor as a FETCH and answers with no columns.
    fn move_statement(&mut self, m: &'a MoveStmt<'a>) -> Result<()> {
        let cursor = &self.get(m).cursor;
        self.cursor_columns(cursor)?;
        self.utility()
    }

    /// The result columns of the cursor a FETCH or a MOVE names.
    ///
    /// A name the Session does not hold answers with no columns, as
    /// `UtilityTupleDescriptor` does: raising `34000` there is "not our
    /// business", and PostgreSQL raises it when the Statement runs.
    fn cursor_columns(&mut self, cursor: &'a ColId<'a>) -> Result<Vec<ResultColumn>> {
        let (name, _) = self.col_id(cursor)?;
        let session = self.session;
        Ok(session
            .cursor(&name)
            .map_or_else(Vec::new, |c| c.result.columns.clone()))
    }

    /// The query of a PREPARE, analysed with the parameter types the
    /// PREPARE declares. `transformStmt` does this when the Statement
    /// runs, and the plan cache does it again whenever it revalidates.
    fn prepared_query(&mut self) -> Result<()> {
        let Statement::Prepare(p) = self.get(self.ast) else {
            return Err(unsupported("not a PREPARE statement", None));
        };
        let PrepareStmtBody::Standard(body) = self.get(&self.get(p).body) else {
            return Err(unsupported("PREPARE TRANSACTION has no query", None));
        };
        let body = self.get(body);
        let mut declared: Vec<Option<TypeRef>> = Vec::new();
        if let Some(ref types) = body.types {
            for cast_type in self.list(&self.get(&self.get(types).types).types) {
                let type_name = self.type_name(cast_type)?;
                let (ty, _) = self.typenames.resolve(&type_name)?;
                declared.push(Some(ty));
            }
        }
        *self.coercer().params.borrow_mut() = declared;
        match self.get(&body.body) {
            PreparableStmt::Query(b) => {
                let target_list = self.query_body(b, None, None, Vec::new())?;
                self.set_result(&target_list)
            }
            PreparableStmt::With(w) => self.with_statement(w),
            PreparableStmt::Insert(i) => {
                let returning = self.insert(i)?;
                self.set_result(&returning)
            }
            PreparableStmt::Update(u) => {
                let returning = self.update(u)?;
                self.set_result(&returning)
            }
            PreparableStmt::Delete(d) => {
                let returning = self.delete(d)?;
                self.set_result(&returning)
            }
            #[cfg(feature = "since-pg15")]
            PreparableStmt::Merge(m) => {
                let returning = self.merge(m)?;
                self.set_result(&returning)
            }
        }
    }

    /// The Session Effect of a PREPARE: the prepared statement it adds.
    ///
    /// PREPARE is a Utility Statement, so its own Analysis leaves the query
    /// unanalysed. The Effect needs the query's Result Descriptor, so the
    /// query is analysed here on the side, with the declared parameter
    /// types. A side analysis that fails reports no Effect at all, because
    /// PostgreSQL would fail when the Statement runs and the prepared
    /// statement would not exist.
    fn prepare_effect(&mut self, handle: &'a PrepareStmt<'a>) {
        let PrepareStmtBody::Standard(body) = self.get(&self.get(handle).body) else {
            // PREPARE TRANSACTION.
            self.analysis.session_effect = Some(SessionEffect::TransactionEnd);
            return;
        };
        let Ok((name, _)) = self.col_id(&self.get(body).name) else {
            return;
        };
        // The Session keeps the text of the PREPARE, because a Describe of
        // an EXECUTE analyses the query again.
        let span = self.span(self.ast);
        let source = match self.source.get(span) {
            Some(text) if !text.is_empty() => text,
            _ => self.source,
        };
        let analyzer = Analyzer::new(self.catalog(), self.settings.clone());
        let Ok((result, _)) = analyzer.prepared_query(source) else {
            return;
        };
        self.analysis.session_effect = Some(SessionEffect::Prepare(PreparedStatement {
            name,
            param_types: result.params.clone(),
            result,
            source: source.to_owned(),
        }));
    }

    /// The Session Effect of a DEALLOCATE.
    fn deallocate_effect(&mut self, handle: &'a DeallocateStmt<'a>) -> Result<()> {
        let effect = match self.get(&self.get(handle).target) {
            DeallocateTarget::All => SessionEffect::DeallocateAll,
            DeallocateTarget::Name(n) => SessionEffect::Deallocate(self.col_id(n)?.0),
        };
        self.analysis.session_effect = Some(effect);
        Ok(())
    }

    /// The Session Effect of a CLOSE.
    fn close_effect(&mut self, handle: &'a CloseStmt<'a>) -> Result<()> {
        let effect = match self.get(&self.get(handle).target) {
            CloseTarget::All => SessionEffect::CloseAll,
            CloseTarget::Cursor(c) => SessionEffect::Close(self.col_id(c)?.0),
        };
        self.analysis.session_effect = Some(effect);
        Ok(())
    }

    /// The Session Effect of a SET: a placeholder, when the parameter name
    /// has a dot. SET LOCAL counts too, because SHOW answers from the
    /// placeholder it makes until the transaction ends.
    fn set_effect(&mut self, handle: &'a VariableSetStmt<'a>) -> Result<()> {
        let rest = match self.get(handle) {
            VariableSetStmt::Unscoped(x) => &self.get(x).rest,
            VariableSetStmt::Local(x) => &self.get(x).rest,
            VariableSetStmt::Session(x) => &self.get(x).rest,
        };
        let VariableSetRest::Generic(g) = self.get(rest) else {
            return Ok(());
        };
        let g: &GenericSetRest = self.get(g);
        let name = self.parameter_name(&g.param)?;
        if !name.contains('.') {
            return Ok(());
        }
        let value = match self.get(&g.value) {
            // A placeholder's default is the empty string.
            GenericSetValue::Default => String::new(),
            GenericSetValue::List(list) => {
                let values = self.list(&self.get(list).0);
                let from = self.span(&values[0]).start;
                let to = self.span(&values[values.len() - 1]).end;
                self.source.get(from..to).unwrap_or_default().to_owned()
            }
        };
        self.analysis.session_effect = Some(SessionEffect::Set(Placeholder { name, value }));
        Ok(())
    }

    /// `GetPGVariableResultDesc`: SHOW ALL is three text columns, SHOW
    /// name one text column named with the parameter's canonical
    /// spelling.
    fn show_statement(&mut self, s: &'a ShowStmt<'a>) -> Result<()> {
        let text = self.types().builtin(Builtin::Text);
        let column = |name: String| TargetEntry {
            collation_state: CollContext::new(),
            collation: None,
            name,
            ty: text,
            typmod: -1,
            origin: None,
            junk: false,
            location: 0,
            fields: None,
            literal: None,
        };
        let name = match self.get(&self.get(s).target) {
            ShowTarget::All => {
                let columns: Vec<TargetEntry> = ["name", "setting", "description"]
                    .into_iter()
                    .map(|n| column(n.to_owned()))
                    .collect();
                return self.set_result(&columns);
            }
            ShowTarget::TransactionIsolationLevel => "transaction_isolation".to_owned(),
            ShowTarget::SessionAuthorization => "session_authorization".to_owned(),
            ShowTarget::TimeZone => "timezone".to_owned(),
            ShowTarget::Param(q) => self.parameter_name(q)?,
        };
        // A placeholder (`custom.x`) exists only when the Session set it.
        if name.contains('.') {
            let session = self.session;
            let Some(placeholder) = session.placeholder(&name) else {
                return Err(Diagnostic::new(
                    "42704",
                    format!("unrecognized configuration parameter \"{name}\""),
                )
                .into());
            };
            let columns = vec![column(placeholder.name.clone())];
            return self.set_result(&columns);
        }
        // GUC_NO_SHOW_ALL parameters are absent from pg_settings, so
        // from the Catalog, but SHOW answers them.
        const HIDDEN: [&str; 6] = [
            "default_with_oids",
            "is_superuser",
            "role",
            "seed",
            "session_authorization",
            "ssl_renegotiation_limit",
        ];
        let lower = name.to_ascii_lowercase();
        let canonical = match self.catalog().parameter(&name) {
            Some(parameter) => parameter.name.clone(),
            None if HIDDEN.contains(&lower.as_str()) => lower,
            None => {
                return Err(Diagnostic::new(
                    "42704",
                    format!("unrecognized configuration parameter \"{name}\""),
                )
                .into());
            }
        };
        let columns = vec![column(canonical)];
        self.set_result(&columns)
    }

    /// `transformCallStmt`: the procedure and its arguments; the result
    /// columns are its OUT arguments, as `CallStmtResultDesc` describes.
    fn call_statement(&mut self, c: &'a CallStmt<'a>) -> Result<()> {
        let c = self.get(c);
        let app = self.get(&c.call);
        let location = self.span(&app.name).start;
        let name = self.func_call_name(&app.name, location)?;
        let application = self.get(&app.application);
        let scope = self.level_scope();
        self.expr_kind = ExprKind::CallArgument;
        self.call(
            &scope,
            CallSite::Statement,
            name,
            application,
            None,
            None,
            None,
            false,
            location,
        )?;
        // The argument count and names, for the parameter order.
        let mut argnames: Vec<String> = Vec::new();
        let mut arg_handles: Vec<&'a Expr<'a>> = Vec::new();
        let (items, _, _) = self.call_items(application);
        let nargs = items.len();
        for item in items {
            match self.get(item) {
                FuncArg::Plain(e) => arg_handles.push(e),
                FuncArg::Named(n) => {
                    let n = self.get(n);
                    let word = self.type_function_word(&n.name);
                    argnames.push(self.fold_word(word, word.start)?);
                    arg_handles.push(&n.value);
                }
            }
        }
        let Some(resolution) = self.statement_function.clone() else {
            return Err(unsupported("CALL without a procedure", None));
        };
        let proc = &self.catalog()[resolution.function];
        // CallStmtResultDesc: a polymorphic output column takes the type
        // of its argument, which expand_function_arguments put in
        // parameter order.
        let params: Vec<&pgtk_catalog::Argument> = proc
            .arguments
            .iter()
            .filter(|a| a.mode != ArgMode::Table)
            .collect();
        let argnumbers = if argnames.is_empty() {
            None
        } else {
            FuncResolver::match_named_call(proc, nargs, &argnames, params.len(), true)
        };
        let mut columns = Vec::new();
        for (i, (j, a)) in params
            .iter()
            .enumerate()
            .filter(|(_, a)| matches!(a.mode, ArgMode::Out | ArgMode::InOut))
            .enumerate()
        {
            let position = argnumbers
                .as_ref()
                .map_or(Some(j), |numbers| numbers.iter().position(|&n| n == j));
            // A polymorphic parameter's argument keeps its own type when
            // that is known; an unknown one took the resolved type.
            let ty = position
                .and_then(|p| {
                    let declared = *resolution.declared.get(p)?;
                    if self.types().is_polymorphic(declared)
                        && let Some(t) = arg_handles
                            .get(p)
                            .and_then(|h| self.analysis.expr_types.get(*h))
                    {
                        Some(t.ty)
                    } else {
                        Some(declared)
                    }
                })
                .unwrap_or(a.ty);
            columns.push(TargetEntry {
                collation_state: CollContext::new(),
                collation: None,
                name: a
                    .name
                    .as_ref()
                    .map_or_else(|| format!("column{}", i + 1), ToString::to_string),
                ty,
                typmod: -1,
                origin: None,
                junk: false,
                location,
                fields: None,
                literal: None,
            });
        }
        self.set_result(&columns)
    }

    /// Whether the query of a WITH item is a MERGE.
    fn is_merge(&self, query: &'a PreparableStmt<'a>) -> bool {
        match self.get(query) {
            #[cfg(feature = "since-pg15")]
            PreparableStmt::Merge(_) => true,
            #[cfg(feature = "since-pg15")]
            PreparableStmt::With(ws) => matches!(self.get(&self.get(ws).body), WithBody::Merge(_)),
            _ => false,
        }
    }

    /// `transformWithClause`: each WITH query is analysed one level down
    /// and becomes visible to the queries after it, or to all of them
    /// under RECURSIVE.
    fn with_clause(&mut self, w: &'a WithClause<'a>) -> Result<()> {
        let clause = self.get(w);
        let recursive = clause.recursive;
        let defs: Vec<&'a CteDefinition<'a>> = self.refs(&clause.ctes);
        let mut entries: Vec<CteEntry> = Vec::new();
        let mut aliases: Vec<Vec<String>> = Vec::new();
        for (i, d) in defs.iter().enumerate() {
            let def = self.get(*d);
            let (name, location) = self.col_id(&def.name)?;
            // Before 17, transformWithClause takes no MERGE.
            if self.settings.target_version() < TargetVersion::Pg17 && self.is_merge(&def.query) {
                return Err(
                    Diagnostic::new("0A000", "MERGE not supported in WITH query")
                        .at(location)
                        .into(),
                );
            }
            for later in &defs[i + 1..] {
                let later = self.get(*later);
                let (other, at) = self.col_id(&later.name)?;
                if other == name {
                    return Err(Diagnostic::new(
                        "42712",
                        format!("WITH query name \"{other}\" specified more than once"),
                    )
                    .at(at)
                    .into());
                }
            }
            let mut cols = Vec::new();
            if let Some(c) = &def.columns {
                for a in self.list(&self.get(c).0) {
                    cols.push(self.col_id(a)?.0);
                }
            }
            let modifying = match self.get(&def.query) {
                PreparableStmt::Query(_) => false,
                PreparableStmt::With(ws) => {
                    !matches!(self.get(&self.get(ws).body), WithBody::Query(_))
                }
                _ => true,
            };
            entries.push(CteEntry {
                name,
                columns: cols
                    .iter()
                    .map(|n| CteColumn {
                        collation: None,
                        name: n.clone(),
                        ty: self.types().builtin(Builtin::Text),
                        typmod: -1,
                        origin: None,
                        fields: None,
                    })
                    .collect(),
                columns_known: false,
                analysing: false,
                modifying,
                has_returning: false,
                location,
                hidden: 0,
            });
            aliases.push(cols);
        }
        // Under RECURSIVE every query sees every other; otherwise only the
        // earlier ones.
        let mut known: Vec<CteEntry> = std::mem::take(&mut self.pending_ctes);
        let base = known.len();
        if recursive {
            known.extend(entries.iter().cloned());
        }
        let mut items = WithItems {
            done: vec![false; defs.len()],
            in_progress: Vec::new(),
            level: self.level(),
            defs,
            entries,
            aliases,
            known,
            base,
            recursive,
        };
        for i in 0..items.defs.len() {
            self.with_item_ordered(&mut items, i)?;
        }
        self.pending_ctes = items.known;
        Ok(())
    }

    /// `TopologicalSort`: a RECURSIVE WITH item that refers to a later
    /// item is analysed after it; a cycle of such references is refused.
    fn with_item_ordered(&mut self, items: &mut WithItems<'a>, i: usize) -> Result<()> {
        if items.done[i] {
            return Ok(());
        }
        if items.in_progress.contains(&i) {
            let first = items.in_progress[0];
            return Err(Diagnostic::new(
                "0A000",
                "mutual recursion between WITH items is not implemented",
            )
            .at(items.entries[first].location)
            .into());
        }
        items.in_progress.push(i);
        loop {
            self.defer_to = None;
            self.pending_ctes = Vec::new();
            let result = self.with_item(items, i);
            let Err(error) = result else {
                break;
            };
            match self.defer_to {
                Some((level, index))
                    if items.recursive
                        && level == items.level
                        && index >= items.base
                        && !items.done[index - items.base] =>
                {
                    self.defer_to = None;
                    self.with_item_ordered(items, index - items.base)?;
                }
                _ => return Err(error),
            }
        }
        items.in_progress.pop();
        items.done[i] = true;
        Ok(())
    }

    /// `analyzeCTE` for one WITH item.
    fn with_item(&mut self, items: &mut WithItems<'a>, i: usize) -> Result<()> {
        let d = items.defs[i];
        let def = self.get(d);
        let entry = items.entries[i].clone();
        let entry = &entry;
        let mut with_scope = Scope::new();
        with_scope.ctes = items.known.clone();
        if items.recursive {
            with_scope.ctes[items.base + i].analysing = true;
        }
        let level = self.level();
        let saved_top = self.recursive_top.take();
        let saved_context = self.recursion_context;
        let enclosing = self.recursion.take();
        let pushed = enclosing.is_some();
        if let Some(state) = enclosing {
            self.outer_recursions.push((state, saved_context));
        }
        self.recursion_context = RecursionContext::Ok;
        if items.recursive {
            self.recursion = Some(RecursionState {
                level,
                index: items.base + i,
                name: entry.name.clone(),
                location: entry.location,
                form_ok: false,
                order_by: None,
                offset: None,
                limit: None,
                locking: false,
                fixed: None,
                sides_leaf: (false, false),
                top_level_reference: false,
                term_depth: 0,
                in_with: false,
                extra_columns: Vec::new(),
                references: 0,
            });
            self.recursive_top = Some((level, items.base + i));
        }
        // analyzeCTE: the CYCLE mark values first, at this level.
        let cycle_mark = match def.cycle {
            Some(ref c) => Some(self.cycle_mark(&with_scope, c)?),
            None => None,
        };
        // addRangeTableEntryForCTE adds the SEARCH and CYCLE columns to
        // every reference, the self-reference included.
        let mut extra_columns: Vec<CteColumn> = Vec::new();
        if let Some(ref sc) = def.search {
            let sc = self.get(sc);
            let (seq, _) = self.col_id(&sc.set_column)?;
            let depth = matches!(self.get(&sc.direction), SearchDirection::Depth);
            extra_columns.push(CteColumn {
                collation: None,
                name: seq,
                ty: self.types().builtin(if depth {
                    Builtin::RecordArray
                } else {
                    Builtin::Record
                }),
                typmod: -1,
                origin: None,
                fields: None,
            });
        }
        if let (Some(cc), Some((mark_ty, mark_typmod))) = (def.cycle.as_ref(), cycle_mark) {
            let cc = self.get(cc);
            let (mark, _) = self.col_id(&self.get(&cc.set_column).name)?;
            let (path, _) = self.col_id(&cc.using_column)?;
            extra_columns.push(CteColumn {
                collation: None,
                name: mark,
                ty: mark_ty,
                typmod: mark_typmod,
                origin: None,
                fields: None,
            });
            extra_columns.push(CteColumn {
                collation: None,
                name: path,
                ty: self.types().builtin(Builtin::RecordArray),
                typmod: -1,
                origin: None,
                fields: None,
            });
        }
        let hidden = extra_columns.len();
        if let Some(state) = self.recursion.as_mut() {
            state.extra_columns = extra_columns;
        }
        let query = &def.query;
        let result = self.sub_level(&with_scope, false, true, move |w| match w.get(query) {
            PreparableStmt::Query(b) => w.query_body(b, None, None, Vec::new()),
            PreparableStmt::With(ws) => {
                let ws = w.get(ws);
                if let Some(state) = w.recursion.as_mut() {
                    state.in_with = true;
                }
                let with = w.with_clause(&ws.with_clause);
                if let Some(state) = w.recursion.as_mut() {
                    state.in_with = false;
                }
                with?;
                match w.get(&ws.body) {
                    WithBody::Query(b) => w.query_body(b, None, None, Vec::new()),
                    WithBody::Insert(i) => w.insert(i),
                    WithBody::Update(u) => w.update(u),
                    WithBody::Delete(d) => w.delete(d),
                    #[cfg(feature = "since-pg15")]
                    WithBody::Merge(m) => w.merge(m),
                }
            }
            PreparableStmt::Insert(i) => w.insert(i),
            PreparableStmt::Update(u) => w.update(u),
            PreparableStmt::Delete(d) => w.delete(d),
            #[cfg(feature = "since-pg15")]
            PreparableStmt::Merge(m) => w.merge(m),
        });
        self.recursive_top = saved_top;
        let state = self.recursion.take();
        let sides_leaf = state.as_ref().map_or((false, false), |s| s.sides_leaf);
        let top_level_reference = state.as_ref().is_some_and(|s| s.top_level_reference);
        self.recursion = if pushed {
            self.outer_recursions.pop().map(|(s, _)| s)
        } else {
            None
        };
        self.recursion_context = saved_context;
        let target_list = result?;
        self.relations.queries.sublink_is_cte();
        self.has_modifying_cte |= entry.modifying;
        if entry.modifying && self.level() > 0 {
            return Err(Diagnostic::new(
                "0A000",
                "WITH clause containing a data-modifying statement must be at the top level",
            )
            .at(entry.location)
            .into());
        }
        // analyzeCTETargetList
        let outputs: Vec<&TargetEntry> = target_list.iter().filter(|t| !t.junk).collect();
        let mut columns = Vec::with_capacity(outputs.len());
        for (j, t) in outputs.iter().enumerate() {
            columns.push(CteColumn {
                collation: t.collation,
                name: items.aliases[i]
                    .get(j)
                    .cloned()
                    .unwrap_or_else(|| t.name.clone()),
                ty: t.ty,
                typmod: t.typmod,
                origin: t.origin,
                fields: t.fields.clone(),
            });
        }
        if columns.len() < items.aliases[i].len() {
            return Err(Diagnostic::new(
                "42P10",
                format!(
                    "WITH query \"{}\" has {} columns available but {} columns specified",
                    entry.name,
                    columns.len(),
                    items.aliases[i].len()
                ),
            )
            .at(entry.location)
            .into());
        }
        // A recursive query's columns were fixed from its
        // non-recursive term; the whole must agree.
        if let Some(state) = state
            && state.references > 0
            && let Some(fixed) = state.fixed
        {
            for (j, (c, f)) in columns.iter().zip(&fixed).enumerate() {
                if c.ty == f.ty && c.typmod == f.typmod && c.collation != f.collation {
                    let name = |w: &Self, c: Option<pgtk_catalog::Handle<Collation>>| {
                        c.map_or_else(String::new, |c| w.collation_name(c))
                    };
                    return Err(Diagnostic::new(
                            "42P21",
                            format!(
                                "recursive query \"{}\" column {} has collation \"{}\" in non-recursive term but collation \"{}\" overall",
                                entry.name,
                                j + 1,
                                name(self, f.collation),
                                name(self, c.collation)
                            ),
                        )
                        .hint("Use the COLLATE clause to set the collation of the non-recursive term.")
                        .at(outputs[j].location)
                        .into());
                }
                if c.ty != f.ty || c.typmod != f.typmod {
                    return Err(Diagnostic::new(
                            "42804",
                            format!(
                                "recursive query \"{}\" column {} has type {} in non-recursive term but type {} overall",
                                entry.name,
                                j + 1,
                                self.types().format_with_typmod(f.ty, Some(f.typmod)),
                                self.types().format_with_typmod(c.ty, Some(c.typmod))
                            ),
                        )
                        .hint("Cast the output of the non-recursive term to the correct type.")
                        .at(outputs[j].location)
                        .into());
                }
            }
        }
        // SEARCH and CYCLE: their checks, then their columns.
        if def.search.is_some() || def.cycle.is_some() {
            let sides = sides_leaf;
            if !sides.0 {
                return Err(Diagnostic::new(
                    "0A000",
                    "with a SEARCH or CYCLE clause, the left side of the UNION must be a SELECT",
                )
                .into());
            }
            if !sides.1 {
                return Err(Diagnostic::new(
                    "42601",
                    "with a SEARCH or CYCLE clause, the right side of the UNION must be a SELECT",
                )
                .into());
            }
            let colnames: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
            let mut search_seq: Option<String> = None;
            if let Some(ref sc) = def.search {
                let at = self.span(&sc).start;
                let sc = self.get(sc);
                let mut seen: Vec<String> = Vec::new();
                for c in self.list(&self.get(&sc.columns).0) {
                    let (colname, _) = self.col_id(c)?;
                    if !colnames.contains(&colname) {
                        return Err(Diagnostic::new(
                            "42601",
                            format!("search column \"{colname}\" not in WITH query column list"),
                        )
                        .at(at)
                        .into());
                    }
                    if seen.contains(&colname) {
                        return Err(Diagnostic::new(
                            "42701",
                            format!("search column \"{colname}\" specified more than once"),
                        )
                        .at(at)
                        .into());
                    }
                    seen.push(colname);
                }
                let (seq, _) = self.col_id(&sc.set_column)?;
                if colnames.contains(&seq) {
                    return Err(Diagnostic::new(
                            "42601",
                            format!("search sequence column name \"{seq}\" already used in WITH query column list"),
                        )
                        .at(at)
                        .into());
                }
                search_seq = Some(seq);
            }
            let mut cycle_names: Option<(String, String)> = None;
            if let Some(ref cc) = def.cycle {
                let at = self.span(&cc).start;
                let cc = self.get(cc);
                let mut seen: Vec<String> = Vec::new();
                for c in self.list(&cc.columns) {
                    let (colname, _) = self.col_id(c)?;
                    if !colnames.contains(&colname) {
                        return Err(Diagnostic::new(
                            "42601",
                            format!("cycle column \"{colname}\" not in WITH query column list"),
                        )
                        .at(at)
                        .into());
                    }
                    if seen.contains(&colname) {
                        return Err(Diagnostic::new(
                            "42701",
                            format!("cycle column \"{colname}\" specified more than once"),
                        )
                        .at(at)
                        .into());
                    }
                    seen.push(colname);
                }
                let (mark, _) = self.col_id(&self.get(&cc.set_column).name)?;
                let (path, _) = self.col_id(&cc.using_column)?;
                if colnames.contains(&mark) {
                    return Err(Diagnostic::new(
                            "42601",
                            format!("cycle mark column name \"{mark}\" already used in WITH query column list"),
                        )
                        .at(at)
                        .into());
                }
                if colnames.contains(&path) {
                    return Err(Diagnostic::new(
                            "42601",
                            format!("cycle path column name \"{path}\" already used in WITH query column list"),
                        )
                        .at(at)
                        .into());
                }
                if mark == path {
                    return Err(Diagnostic::new(
                        "42601",
                        "cycle mark column name and cycle path column name are the same",
                    )
                    .at(at)
                    .into());
                }
                if let Some(seq) = &search_seq {
                    let search_at = def.search.as_ref().map_or(at, |sc| self.span(&sc).start);
                    if seq == &mark {
                        return Err(Diagnostic::new(
                            "42601",
                            "search sequence column name and cycle mark column name are the same",
                        )
                        .at(search_at)
                        .into());
                    }
                    if seq == &path {
                        return Err(Diagnostic::new(
                            "42601",
                            "search sequence column name and cycle path column name are the same",
                        )
                        .at(search_at)
                        .into());
                    }
                }
                cycle_names = Some((mark, path));
            }
            if !top_level_reference {
                return Err(Diagnostic::new(
                    "0A000",
                    format!(
                        "with a SEARCH or CYCLE clause, the recursive reference to WITH query \"{}\" must be at the top level of its right-hand SELECT",
                        entry.name
                    ),
                )
                .into());
            }
            // rewriteSearchAndCycle adds the columns in this order.
            let record = self.types().builtin(Builtin::Record);
            let record_array = self.types().builtin(Builtin::RecordArray);
            if let (Some(seq), Some(sc)) = (search_seq, def.search.as_ref()) {
                let depth = matches!(self.get(&self.get(sc).direction), SearchDirection::Depth);
                columns.push(CteColumn {
                    collation: None,
                    name: seq,
                    ty: if depth { record_array } else { record },
                    typmod: -1,
                    origin: None,
                    fields: None,
                });
            }
            if let (Some((mark, path)), Some((mark_ty, mark_typmod))) = (cycle_names, cycle_mark) {
                columns.push(CteColumn {
                    collation: None,
                    name: mark,
                    ty: mark_ty,
                    typmod: mark_typmod,
                    origin: None,
                    fields: None,
                });
                columns.push(CteColumn {
                    collation: None,
                    name: path,
                    ty: record_array,
                    typmod: -1,
                    origin: None,
                    fields: None,
                });
            }
        }
        let finished = CteEntry {
            columns,
            columns_known: true,
            analysing: false,
            has_returning: entry.modifying && !target_list.is_empty(),
            hidden,
            ..entry.clone()
        };
        if items.recursive {
            items.known[items.base + i] = finished;
        } else {
            items.known.push(finished);
        }
        Ok(())
    }

    /// The expression of a CYCLE mark value. A typed literal with a
    /// function name (`pg_catalog.int4 '1'`, `t(3) 'x'`) has no expression
    /// node.
    fn cycle_mark_value(
        &self,
        v: &'a pgtk_sql::ast::shared::with_clause::CycleMarkValue<'a>,
    ) -> Result<&'a Expr<'a>> {
        use pgtk_sql::ast::shared::with_clause::CycleMarkValue;
        match self.get(v) {
            CycleMarkValue::Const(e) => Ok(e),
            CycleMarkValue::Qualified(_) | CycleMarkValue::Call(_) => {
                let at = self.span(v).start;
                Err(unsupported(
                    "typed literal with a function name in CYCLE",
                    Some(at..at),
                ))
            }
        }
    }

    /// analyzeCTE for a CYCLE clause: the mark's type from its TO and
    /// DEFAULT values, which must have an equality operator.
    fn cycle_mark(&mut self, scope: &Scope, cc: &'a CycleClause<'a>) -> Result<(TypeRef, Typmod)> {
        let set = self.get(&self.get(cc).set_column);
        let Some(ref td) = set.to_default else {
            return Ok((self.types().builtin(Builtin::Bool), -1));
        };
        let td = self.get(td);
        let to_handle = self.cycle_mark_value(&td.to_value)?;
        let default_handle = self.cycle_mark_value(&td.default_value)?;
        let saved = self.expr_kind;
        self.expr_kind = ExprKind::CycleMark;
        let to_value = self.expr(scope, to_handle)?;
        let default_value = self.expr(scope, default_handle)?;
        self.expr_kind = saved;
        let ty = match self.coercer().common_type(&[to_value.ty, default_value.ty]) {
            Ok(t) => t,
            Err((p, n)) => {
                return Err(Diagnostic::new(
                    "42804",
                    format!(
                        "CYCLE types {} and {} cannot be matched",
                        self.types().format(p),
                        self.types().format(n)
                    ),
                )
                .at(if default_value.ty == n {
                    default_value.location
                } else {
                    to_value.location
                })
                .into());
            }
        };
        for (h, t) in [(to_handle, &to_value), (default_handle, &default_value)] {
            if t.ty != ty
                && let Some((_, steps)) =
                    self.coercer()
                        .coerce_to_target_type(t, ty, -1, CoercionContext::Implicit)?
            {
                self.record_coercions(h, steps);
            }
        }
        let typmod = if to_value.ty == ty
            && default_value.ty == ty
            && to_value.typmod == default_value.typmod
        {
            to_value.typmod
        } else {
            -1
        };
        if self.types().equality_operator(ty).is_none() {
            return Err(Diagnostic::new(
                "42883",
                format!(
                    "could not identify an equality operator for type {}",
                    self.types().format(ty)
                ),
            )
            .into());
        }
        Ok((ty, typmod))
    }

    /// A `WITH ... <statement>` at the top level.
    fn with_statement(&mut self, w: &'a WithStatement<'a>) -> Result<()> {
        let ws = self.get(w);
        #[cfg(feature = "since-pg15")]
        if matches!(self.get(&ws.body), WithBody::Merge(_)) && self.get(&ws.with_clause).recursive {
            return Err(Diagnostic::new(
                "42601",
                "WITH RECURSIVE is not supported for MERGE statement",
            )
            .into());
        }
        self.with_clause(&ws.with_clause)?;
        match self.get(&ws.body) {
            WithBody::Query(b) => {
                self.allow_into = true;
                let target_list = self.query_body(b, None, None, Vec::new())?;
                self.allow_into = false;
                if self.into_consumed {
                    self.set_result(&[])
                } else {
                    self.set_result(&target_list)
                }
            }
            WithBody::Insert(i) => {
                let returning = self.insert(i)?;
                self.set_result(&returning)
            }
            WithBody::Update(u) => {
                let returning = self.update(u)?;
                self.set_result(&returning)
            }
            WithBody::Delete(d) => {
                let returning = self.delete(d)?;
                self.set_result(&returning)
            }
            #[cfg(feature = "since-pg15")]
            WithBody::Merge(m) => {
                let returning = self.merge(m)?;
                self.set_result(&returning)
            }
        }
    }

    /// `scanNameSpaceForCTE`: the WITH query a name means, with how many
    /// levels up it lives and its index there.
    fn scan_cte(&self, scope: &Scope, name: &str) -> Option<(usize, usize)> {
        for (levelsup, level) in std::iter::once(scope)
            .chain(self.outer.iter().rev())
            .enumerate()
        {
            if let Some(index) = level.ctes.iter().position(|c| c.name == name) {
                return Some((levelsup, index));
            }
        }
        None
    }

    /// `addRangeTableEntryForCTE`, with the recursion checks of
    /// `checkWellFormedRecursion` for a reference to the query being
    /// analysed.
    fn cte_ref(
        &mut self,
        scope: &mut Scope,
        levelsup: usize,
        index: usize,
        alias_name: Option<String>,
        column_aliases: Vec<String>,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let entry = self.scope_at(scope, levelsup).ctes[index].clone();
        let entry_level = self.level() - levelsup;
        self.cte_refs.push(CteRef {
            level: entry_level,
            name: entry.name.clone(),
            location,
        });
        let mut self_reference = false;
        if entry.analysing && entry.modifying {
            return Err(Diagnostic::new(
                "42P19",
                format!(
                    "recursive query \"{}\" must not contain data-modifying statements",
                    entry.name
                ),
            )
            .at(entry.location)
            .into());
        }
        if !entry.columns_known {
            if !entry.analysing {
                // A later item of a RECURSIVE WITH, analysed first.
                self.defer_to = Some((entry_level, index));
                return Err(unsupported(
                    "forward reference to a WITH query",
                    Some(location..location),
                ));
            }
            let subquery = || {
                Diagnostic::new(
                    "42P19",
                    format!(
                        "recursive reference to query \"{}\" must not appear within a subquery",
                        entry.name
                    ),
                )
                .at(location)
            };
            let Some((state, _)) = self.recursion_state(entry_level, index) else {
                return Err(subquery().into());
            };
            let state = state.clone();
            if state.in_with {
                return Err(subquery().into());
            }
            if !state.form_ok {
                return Err(Diagnostic::new(
                    "42P19",
                    format!(
                        "recursive query \"{}\" does not have the form non-recursive-term UNION [ALL] recursive-term",
                        entry.name
                    ),
                )
                .at(state.location)
                .into());
            }
            return Err(Diagnostic::new(
                "42P19",
                format!(
                    "recursive reference to query \"{}\" must not appear within its non-recursive term",
                    entry.name
                ),
            )
            .at(location)
            .into());
        }
        if entry.analysing {
            // The recursive reference inside the recursive term.
            self_reference = true;
            let subquery_depth = self.subquery_depth;
            let level = self.level();
            let Some((state, context)) = self.recursion_state(entry_level, index) else {
                return Err(Diagnostic::new(
                    "42P19",
                    format!(
                        "recursive reference to query \"{}\" must not appear within a subquery",
                        entry.name
                    ),
                )
                .at(location)
                .into());
            };
            if !state.form_ok {
                return Err(Diagnostic::new(
                    "42P19",
                    format!(
                        "recursive query \"{}\" does not have the form non-recursive-term UNION [ALL] recursive-term",
                        entry.name
                    ),
                )
                .at(state.location)
                .into());
            }
            if let Some(at) = state.order_by {
                return Err(Diagnostic::new(
                    "0A000",
                    "ORDER BY in a recursive query is not implemented",
                )
                .at(at)
                .into());
            }
            if let Some(at) = state.offset {
                return Err(Diagnostic::new(
                    "0A000",
                    "OFFSET in a recursive query is not implemented",
                )
                .at(at)
                .into());
            }
            if let Some(at) = state.limit {
                return Err(Diagnostic::new(
                    "0A000",
                    "LIMIT in a recursive query is not implemented",
                )
                .at(at)
                .into());
            }
            if state.locking {
                return Err(Diagnostic::new(
                    "0A000",
                    "FOR UPDATE/SHARE in a recursive query is not implemented",
                )
                .into());
            }
            let context_error = match context {
                _ if state.in_with || subquery_depth > state.term_depth => {
                    Some("must not appear within a subquery")
                }
                RecursionContext::Ok => None,
                RecursionContext::OuterJoin => Some("must not appear within an outer join"),
                RecursionContext::Intersect => Some("must not appear within INTERSECT"),
                RecursionContext::Except => Some("must not appear within EXCEPT"),
            };
            if let Some(what) = context_error {
                return Err(Diagnostic::new(
                    "42P19",
                    format!("recursive reference to query \"{}\" {what}", entry.name),
                )
                .at(location)
                .into());
            }
            state.references += 1;
            // The WITH query is one level below its clause, and the recursive
            // term one below that.
            state.top_level_reference |= level == state.level + 2;
            if state.references > 1 {
                return Err(Diagnostic::new(
                    "42P19",
                    format!(
                        "recursive reference to query \"{}\" must not appear more than once",
                        entry.name
                    ),
                )
                .at(location)
                .into());
            }
        } else if entry.modifying && !entry.has_returning {
            return Err(Diagnostic::new(
                "0A000",
                format!(
                    "WITH query \"{}\" does not have a RETURNING clause",
                    entry.name
                ),
            )
            .at(location)
            .into());
        }
        let eref_name = alias_name.clone().unwrap_or_else(|| entry.name.clone());
        if column_aliases.len() > entry.columns.len() {
            return Err(Diagnostic::new(
                "42P10",
                format!(
                    "table \"{eref_name}\" has {} columns available but {} columns specified",
                    entry.columns.len(),
                    column_aliases.len()
                ),
            )
            .into());
        }
        // The SEARCH and CYCLE columns follow; `*` inside the query does
        // not expand them.
        let mut columns = entry.columns.clone();
        let hidden = if self_reference {
            let extra = self
                .recursion_state(entry_level, index)
                .map(|(s, _)| s.extra_columns.clone())
                .unwrap_or_default();
            let n = extra.len();
            columns.extend(extra);
            n
        } else if levelsup > 0 {
            entry.hidden
        } else {
            0
        };
        let mut colnames: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
        for (i, a) in column_aliases.into_iter().enumerate() {
            colnames[i] = a;
        }
        scope.rtable.push(crate::relation::RangeTableEntry {
            kind: RteKind::Cte {
                columns,
                self_reference,
                hidden,
            },
            alias: alias_name,
            eref_name,
            colnames,
            location,
            composite_only: false,
        });
        let item = NamespaceItem::plain(scope.rtable.len());
        Ok((item.clone(), vec![item]))
    }

    /// The recursion state of the recursive WITH query at `level` and
    /// `index`, the one being analysed or an enclosing one, with the
    /// recursion context a reference to it is in.
    fn recursion_state(
        &mut self,
        level: usize,
        index: usize,
    ) -> Option<(&mut RecursionState, RecursionContext)> {
        let own = self
            .recursion
            .as_ref()
            .is_some_and(|s| s.level == level && s.index == index);
        if own {
            let context = self.recursion_context;
            return self.recursion.as_mut().map(|s| (s, context));
        }
        let at = self
            .outer_recursions
            .iter()
            .rposition(|(s, _)| s.level == level && s.index == index)?;
        let (state, context) = &mut self.outer_recursions[at];
        Some((state, *context))
    }

    /// A SELECT's INTO clause: accepted once for the statement's own
    /// SELECT, an error anywhere else.
    fn select_into(&mut self, into: &'a SelectIntoClause<'a>) -> Result<()> {
        if self.allow_into {
            self.allow_into = false;
            self.into_consumed = true;
            return Ok(());
        }
        let at = self.span(&self.get(into).target).start;
        let message = if self.set_op_member {
            "INTO is only allowed on first SELECT of UNION/INTERSECT/EXCEPT"
        } else {
            "SELECT ... INTO is not allowed here"
        };
        Err(Diagnostic::new("42601", message).at(at).into())
    }

    /// `transformDeclareCursorStmt`.
    fn declare(&mut self, handle: &'a DeclareStmt<'a>) -> Result<()> {
        let stmt = self.get(handle);
        let options: Vec<&CursorOption> = self
            .list(&stmt.options)
            .iter()
            .map(|o| self.get(o))
            .collect();
        let has = |o: CursorOption| {
            options
                .iter()
                .any(|x| std::mem::discriminant(*x) == std::mem::discriminant(&o))
        };
        if has(CursorOption::Scroll) && has(CursorOption::NoScroll) {
            return Err(
                Diagnostic::new("42P11", "cannot specify both SCROLL and NO SCROLL").into(),
            );
        }
        if has(CursorOption::Asensitive) && has(CursorOption::Insensitive) {
            return Err(
                Diagnostic::new("42P11", "cannot specify both ASENSITIVE and INSENSITIVE").into(),
            );
        }
        let sub = self.get(&stmt.query);
        if let Some(ref with) = sub.with {
            self.with_clause(with)?;
        }
        let target_list = self.query_body(&sub.body, None, None, Vec::new())?;
        let (name, _) = self.col_id(&stmt.name)?;
        let result = ResultDescriptor {
            columns: result_columns(&target_list),
            params: self.finish_params()?,
        };
        self.set_result(&[])?;
        self.analysis.session_effect = Some(SessionEffect::Declare(Cursor {
            name,
            result,
            scroll: has(CursorOption::Scroll),
            hold: matches!(
                stmt.hold.as_ref().map(|h| self.get(h)),
                Some(CursorHold::With)
            ),
        }));
        Ok(())
    }

    /// `transformCreateTableAsStmt` for a table.
    fn create_table_as(&mut self, source: &'a CtasSource<'a>) -> Result<()> {
        match self.get(source) {
            // The prepared statement is looked up when the Statement runs.
            CtasSource::Execute(_) => self.set_result(&[]),
            CtasSource::Query(sub) => {
                let sub = self.get(sub);
                if let Some(ref with) = sub.with {
                    self.with_clause(with)?;
                }
                self.query_body(&sub.body, None, None, Vec::new())?;
                self.set_result(&[])
            }
        }
    }

    /// `transformCreateTableAsStmt` for a materialized view.
    fn create_matview(&mut self, handle: &'a CreateMaterializedViewStmt<'a>) -> Result<()> {
        let stmt = self.get(handle);
        let sub = self.get(&stmt.query);
        if let Some(ref with) = sub.with {
            self.with_clause(with)?;
        }
        self.query_body(&sub.body, None, None, Vec::new())?;
        self.matview_temporary_check()?;
        let params = self.finish_params()?;
        if !params.is_empty() {
            return Err(Diagnostic::new(
                "0A000",
                "materialized views may not be defined using bound parameters",
            )
            .into());
        }
        if stmt.unlogged {
            return Err(Diagnostic::new("0A000", "materialized views cannot be unlogged").into());
        }
        self.analysis.result = ResultDescriptor {
            columns: Vec::new(),
            params,
        };
        Ok(())
    }

    /// `query_uses_temp_object`: PostgreSQL 19 refuses a materialized view
    /// over temporary objects when it analyses the query, and older versions
    /// refuse it when the statement runs. This looks at the relations of the
    /// query only, not at its functions and its types, and the detail names
    /// the first one in the order of the text.
    fn matview_temporary_check(&self) -> Result<()> {
        if self.settings.target_version() < TargetVersion::Pg19 {
            return Ok(());
        }
        let tables = self.relations.tables.borrow();
        let temporary = tables
            .iter()
            .map(|&relation| &self.catalog()[relation])
            .find(|relation| self.catalog()[relation.schema].is_temporary);
        let Some(relation) = temporary else {
            return Ok(());
        };
        let kind = match relation.kind {
            RelationKind::Table | RelationKind::PartitionedTable => "table",
            RelationKind::View => "view",
            RelationKind::MaterializedView => "materialized view",
            RelationKind::ForeignTable => "foreign table",
            RelationKind::Sequence => "sequence",
            _ => "relation",
        };
        Err(
            Diagnostic::new("0A000", "materialized views must not use temporary objects")
                .detail(format!(
                    "This view depends on temporary {kind} {}.",
                    relation.name
                ))
                .into(),
        )
    }

    /// `transformSortClause` with the SQL92 rules; returns the index of
    /// each sort item's target entry.
    fn sort_clause(
        &mut self,
        scope: &Scope,
        order_by: Option<&'a OrderByClause<'a>>,
        target_list: &mut Vec<TargetEntry>,
        target_exprs: &mut Vec<Option<&'a Expr<'a>>>,
    ) -> Result<Vec<usize>> {
        let mut sort_refs: Vec<usize> = Vec::new();
        self.expr_kind = ExprKind::OrderBy;
        if let Some(order_by) = order_by {
            let clause = self.get(order_by);
            for item in self.list(&clause.items) {
                let item = self.get(item);
                let index = self.find_targetlist_entry_sql92(
                    scope,
                    &item.expr,
                    target_list,
                    target_exprs,
                    ExprKind::OrderBy,
                )?;
                sort_refs.push(index);
                let entry = &mut target_list[index];
                // addTargetToSortList: unknown becomes text, then the type
                // must have an ordering operator.
                if self.types().is_unknown(entry.ty) {
                    entry.ty = self.types().builtin(Builtin::Text);
                    entry.typmod = -1;
                }
                let location = self.span(&item.expr).start;
                if let Some(SortOrder::Using(using)) = item.order.as_ref().map(|o| self.get(o)) {
                    let ty = entry.ty;
                    self.using_operator(using, ty, location)?;
                    continue;
                }
                if self.types().btree_ordering(entry.ty).is_none() {
                    return Err(Diagnostic::new(
                        "42883",
                        format!(
                            "could not identify an ordering operator for type {}",
                            self.types().format(entry.ty)
                        ),
                    )
                    .hint("Use an explicit ordering operator or modify the query.")
                    .at(location)
                    .into());
                }
            }
        }
        Ok(sort_refs)
    }

    /// `transformLimitClause` for LIMIT and OFFSET.
    fn limit_clause(
        &mut self,
        scope: &Scope,
        limit_offset: Option<&'a LimitOffsetClause<'a>>,
    ) -> Result<()> {
        let Some(lo) = limit_offset else {
            return Ok(());
        };
        let (limit, offset) = match self.get(lo) {
            LimitOffsetClause::LimitOffset(x) => {
                let x = self.get(x);
                (Some(self.get(&x.limit)), self.opt(&x.offset))
            }
            LimitOffsetClause::OffsetLimit(x) => {
                let x = self.get(x);
                (self.opt(&x.limit), Some(self.get(&x.offset)))
            }
        };
        if let Some(limit) = limit {
            match self.get(limit) {
                LimitingClause::Limit(l) => {
                    // `LIMIT ALL` is a null constant, which needs no check.
                    if let LimitCount::Value(count) = self.get(&self.get(l).count) {
                        self.expr_kind = ExprKind::Limit;
                        self.limit_expr(scope, count, "LIMIT")?;
                    }
                }
                LimitingClause::FetchFirst(f) => {
                    // A count of 1 when none is written.
                    if let FetchFirstBody::WithCount(c) = self.get(&self.get(f).body) {
                        let count = &self.get(c).count;
                        self.expr_kind = ExprKind::Limit;
                        self.fetch_first_value(scope, count, "LIMIT")?;
                    }
                }
            }
        }
        if let Some(offset) = offset {
            self.expr_kind = ExprKind::Offset;
            match self.get(offset) {
                OffsetClause::Count(c) => {
                    let count = &self.get(c).count;
                    self.limit_expr(scope, count, "OFFSET")?;
                }
                OffsetClause::Rows(r) => {
                    let count = &self.get(r).count;
                    self.fetch_first_value(scope, count, "OFFSET")?;
                }
            }
        }
        Ok(())
    }

    /// gram.y `select_fetch_first_value`: a `c_expr` is a count like any
    /// other. A signed constant is an `int4` or a `numeric` constant, which
    /// both coerce to `int8` by assignment, so it needs no check.
    fn fetch_first_value(
        &mut self,
        scope: &Scope,
        value: &'a FetchFirstValue<'a>,
        construct: &str,
    ) -> Result<()> {
        match self.get(value) {
            FetchFirstValue::Value(e) => self.limit_expr(scope, e, construct),
            FetchFirstValue::Signed(_) => Ok(()),
        }
    }

    /// The number of levels above the current one.
    fn level(&self) -> usize {
        self.outer.len()
    }

    /// A new Scope for the query level about to start, holding the WITH
    /// queries analysed for it.
    fn level_scope(&mut self) -> Scope {
        let mut scope = Scope::new();
        scope.ctes = std::mem::take(&mut self.pending_ctes);
        scope
    }

    /// The scope `levelsup` levels above `scope`.
    fn scope_at<'s>(&'s self, scope: &'s Scope, levelsup: usize) -> &'s Scope {
        if levelsup == 0 {
            scope
        } else {
            &self.outer[self.outer.len() - levelsup]
        }
    }

    /// `markTargetListOrigin` for one `Var`: the table column it comes
    /// from, through subqueries.
    fn origin_of(
        &self,
        scope: &Scope,
        var: &Var,
    ) -> Option<(pgtk_catalog::Handle<pgtk_catalog::Relation>, i16)> {
        let level = self.scope_at(scope, var.levelsup);
        let rte = &level.rtable[var.varno - 1];
        match &rte.kind {
            RteKind::Relation { relation, .. } => Some((*relation, var.varattno)),
            RteKind::Subquery { columns, .. } => {
                columns[usize::try_from(var.varattno - 1).ok()?].origin
            }
            RteKind::Cte {
                columns,
                self_reference,
                ..
            } => {
                if *self_reference {
                    None
                } else {
                    columns[usize::try_from(var.varattno - 1).ok()?].origin
                }
            }
            RteKind::Join { .. }
            | RteKind::Function { .. }
            | RteKind::Values { .. }
            | RteKind::SetOperation { .. } => None,
        }
    }

    /// The Result Descriptor of a query: its non-junk target entries and the
    /// parameter types.
    fn set_result(&mut self, target_list: &[TargetEntry]) -> Result<()> {
        self.analysis.result = ResultDescriptor {
            columns: if self.rules_answer_nothing {
                Vec::new()
            } else {
                result_columns(target_list)
            },
            params: self.finish_params()?,
        };
        Ok(())
    }

    /// Whether a FETCH FIRST clause says WITH TIES.
    fn fetch_with_ties(&self, f: &'a FetchFirstClause<'a>) -> bool {
        let mode = match self.get(&self.get(f).body) {
            FetchFirstBody::NoCount(n) => &self.get(n).mode,
            FetchFirstBody::WithCount(c) => &self.get(c).mode,
        };
        matches!(self.get(mode), FetchMode::WithTies)
    }

    /// The LIMIT/OFFSET clause and the locking clauses a query body
    /// wrote, in their order.
    fn limit_locking(
        &self,
        clause: Option<&'a LimitLockingClause<'a>>,
    ) -> (
        Option<&'a LimitOffsetClause<'a>>,
        Vec<&'a ForUpdateClause<'a>>,
    ) {
        let Some(c) = clause else {
            return (None, Vec::new());
        };
        let (limit, locking) = match self.get(c) {
            LimitLockingClause::LockingFirst(x) => {
                let x = self.get(x);
                (self.opt(&x.limit_offset), Some(&x.locking))
            }
            LimitLockingClause::LimitFirst(x) => {
                let x = self.get(x);
                (Some(self.get(&x.limit_offset)), x.locking.as_ref())
            }
        };
        let items = match locking.as_ref().map(|l| self.get(*l)) {
            Some(ForLockingClause::Items(items)) => self.refs(items),
            Some(ForLockingClause::ReadOnly) | None => Vec::new(),
        };
        (limit, items)
    }

    /// `transformLockingClause` for one clause. `own` is what
    /// `CheckSelectLocking` refuses at this level, if anything.
    fn locking_clause(
        &self,
        scope: &Scope,
        clause: &'a ForUpdateClause<'a>,
        own: Option<&'static str>,
    ) -> Result<()> {
        let c = self.get(clause);
        let strength = match self.get(&c.mode) {
            LockingMode::Update => "FOR UPDATE",
            LockingMode::NoKeyUpdate => "FOR NO KEY UPDATE",
            LockingMode::Share => "FOR SHARE",
            LockingMode::KeyShare => "FOR KEY SHARE",
        };
        let refused = |what: &str| -> Diagnostic {
            Diagnostic::new("0A000", format!("{strength} is not allowed with {what}"))
        };
        if let Some(what) = own {
            return Err(refused(what).into());
        }
        let Some(ref of) = c.of else {
            // Every relation and subquery in the query, and the subqueries'
            // relations in turn.
            for rte in &scope.rtable {
                if let RteKind::Subquery {
                    lock_refusal: Some(what),
                    ..
                } = &rte.kind
                {
                    return Err(refused(what).into());
                }
            }
            self.relations.queries.lock(None);
            return Ok(());
        };
        for n in self.list(&self.get(of).names) {
            let at = self.span(n).start;
            let (schema, name) = self.qualified_name(n, at)?;
            // For simplicity PostgreSQL insists on unqualified alias names.
            if schema.is_some() {
                return Err(Diagnostic::new(
                    "42601",
                    format!("{strength} must specify unqualified relation names"),
                )
                .at(at)
                .into());
            }
            let mut found = false;
            for (i, rte) in scope.rtable.iter().enumerate() {
                let rtename: &str = match (&rte.alias, &rte.kind) {
                    // A join without an alias is visible through its USING
                    // alias only; a subquery or VALUES without one never.
                    (None, RteKind::Join { .. }) => {
                        match scope
                            .namespace
                            .iter()
                            .find(|item| item.rt_index == i + 1)
                            .and_then(|item| item.using_alias.as_ref())
                        {
                            Some((using, _)) => using.as_str(),
                            None => continue,
                        }
                    }
                    (None, RteKind::Subquery { .. } | RteKind::Values { .. }) => continue,
                    _ => rte.eref_name.as_str(),
                };
                if rtename != name {
                    continue;
                }
                found = true;
                let applied_to = match &rte.kind {
                    RteKind::Relation { .. } => {
                        self.relations.queries.lock(Some(i + 1));
                        break;
                    }
                    RteKind::Subquery { lock_refusal, .. } => {
                        if let Some(what) = lock_refusal {
                            return Err(refused(what).into());
                        }
                        self.relations.queries.lock(Some(i + 1));
                        break;
                    }
                    RteKind::Join { .. } => "a join",
                    RteKind::Function { .. } => "a function",
                    RteKind::Values { .. } => "VALUES",
                    RteKind::Cte { .. } => "a WITH query",
                    RteKind::SetOperation { .. } => break,
                };
                return Err(Diagnostic::new(
                    "0A000",
                    format!("{strength} cannot be applied to {applied_to}"),
                )
                .at(at)
                .into());
            }
            if !found {
                return Err(Diagnostic::new(
                    "42P01",
                    format!("relation \"{name}\" in {strength} clause not found in FROM clause"),
                )
                .at(at)
                .into());
            }
        }
        Ok(())
    }

    /// What a locking clause pushed down into this level's subqueries
    /// would be refused with, if anything.
    fn pushed_down_refusal(scope: &Scope) -> Option<&'static str> {
        scope.rtable.iter().find_map(|rte| match &rte.kind {
            RteKind::Subquery { lock_refusal, .. } => *lock_refusal,
            _ => None,
        })
    }

    /// `transformRangeTableSample`, after the relation is in the range
    /// table at `rt_index`.
    fn tablesample(
        &mut self,
        scope: &Scope,
        rt_index: usize,
        ts: &'a TableSampleClause<'a>,
    ) -> Result<()> {
        let rte = &scope.rtable[rt_index - 1];
        let sampleable = match &rte.kind {
            RteKind::Relation { relation, .. } => matches!(
                self.catalog()[*relation].kind,
                RelationKind::Table
                    | RelationKind::MaterializedView
                    | RelationKind::PartitionedTable
            ),
            _ => false,
        };
        if !sampleable {
            return Err(Diagnostic::new(
                "0A000",
                "TABLESAMPLE clause can only be applied to tables and materialized views",
            )
            .at(rte.location)
            .into());
        }
        let clause = self.get(ts);
        let at = self.span(&clause.method).start;
        let name = self.func_call_name(&clause.method, at)?;
        let method = match &name.schema {
            Some(schema) => format!("{schema}.{}", name.name),
            None => name.name.clone(),
        };
        // LookupFuncName: the handler has the method's name and one
        // `internal` argument.
        let catalog = self.catalog();
        let handler = self
            .resolver
            .functions_named(&name, at)?
            .into_iter()
            .map(|(f, _)| f)
            .find(|f| {
                let f = &catalog[*f];
                f.arguments.len() == 1 && catalog[f.arguments[0].ty].name == "internal"
            });
        let Some(handler) = handler else {
            return Err(Diagnostic::new(
                "42704",
                format!("tablesample method {method} does not exist"),
            )
            .at(at)
            .into());
        };
        if !matches!(
            self.types().pseudo(catalog[handler].returns),
            Some(PseudoType::TsmHandler)
        ) {
            return Err(Diagnostic::new(
                "42809",
                format!("function {method} must return type tsm_handler"),
            )
            .at(at)
            .into());
        }
        // The handler's TsmRoutine, for the methods this slice knows.
        let (params, repeatable): (Vec<Builtin>, bool) = match name.name.as_str() {
            "bernoulli" | "system" => (vec![Builtin::Float4], true),
            "system_rows" => (vec![Builtin::Int4], false),
            "system_time" => (vec![Builtin::Float8], false),
            _ => return Err(unsupported("tablesample method", Some(at..at))),
        };
        let args = self.refs(&self.get(&clause.args).0);
        if args.len() != params.len() {
            let plural = if params.len() == 1 {
                "argument"
            } else {
                "arguments"
            };
            return Err(Diagnostic::new(
                "2202H",
                format!(
                    "tablesample method {method} requires {} {plural}, not {}",
                    params.len(),
                    args.len()
                ),
            )
            .at(at)
            .into());
        }
        let saved = self.expr_kind;
        self.expr_kind = ExprKind::FromFunction;
        for (arg, param) in args.into_iter().zip(params) {
            let typed = self.expr(scope, arg)?;
            let target = self.types().builtin(param);
            self.coerce_to_specific_type(arg, &typed, target, "TABLESAMPLE")?;
        }
        if let Some(ref r) = clause.repeatable {
            if !repeatable {
                return Err(Diagnostic::new(
                    "0A000",
                    format!("tablesample method {method} does not support REPEATABLE"),
                )
                .at(at)
                .into());
            }
            let seed = &self.get(r).seed;
            let typed = self.expr(scope, seed)?;
            let target = self.types().builtin(Builtin::Float8);
            self.coerce_to_specific_type(seed, &typed, target, "REPEATABLE")?;
        }
        self.expr_kind = saved;
        Ok(())
    }

    /// `coerce_to_specific_type`: assignment coercion to `target`, which
    /// must succeed, of a value that must not be a set.
    fn coerce_to_specific_type(
        &mut self,
        expr: &'a Expr<'a>,
        typed: &Typed,
        target: TypeRef,
        construct: &str,
    ) -> Result<()> {
        if typed.ty != target {
            match self.coercer().coerce_to_target_type(
                typed,
                target,
                -1,
                CoercionContext::Assignment,
            )? {
                Some((_, steps)) => self.record_coercions(expr, steps),
                None => {
                    return Err(Diagnostic::new(
                        "42804",
                        format!(
                            "argument of {construct} must be type {}, not type {}",
                            self.types().format(target),
                            self.types().format(typed.ty)
                        ),
                    )
                    .at(typed.location)
                    .label_span(self.span(expr), self.has_type(typed.ty), true)
                    .explained(crate::Explanation::default().with_note(format!(
                        "{construct} needs a `{}` value",
                        self.types().format(target)
                    )))
                    .into());
                }
            }
        }
        if typed.returns_set {
            return Err(Diagnostic::new(
                "42804",
                format!("argument of {construct} must not return a set"),
            )
            .at(typed.location)
            .into());
        }
        Ok(())
    }

    /// `transformWhereClause` for a `WHERE`.
    fn where_clause(&mut self, scope: &Scope, clause: Option<&'a WhereClause<'a>>) -> Result<()> {
        self.where_clause_kind(scope, clause, ExprKind::Where)
    }

    /// `transformWhereClause` with the kind the clause is analysed as.
    fn where_clause_kind(
        &mut self,
        scope: &Scope,
        clause: Option<&'a WhereClause<'a>>,
        kind: ExprKind,
    ) -> Result<()> {
        let Some(where_clause) = clause else {
            return Ok(());
        };
        let expr = &self.get(where_clause).condition;
        self.where_expr(scope, expr, kind)
    }

    /// `transformWhereClause` for the `WHERE` of UPDATE and DELETE, which
    /// can be `CURRENT OF`.
    fn where_or_current_clause(
        &mut self,
        scope: &Scope,
        target: pgtk_catalog::Handle<pgtk_catalog::Relation>,
        clause: Option<&'a WhereOrCurrentClause<'a>>,
    ) -> Result<()> {
        let Some(where_clause) = clause else {
            return Ok(());
        };
        let clause = self.get(where_clause);
        let WhereCondition::Expr(expr) = self.get(&clause.condition) else {
            // transformCurrentOfExpr: the cursor is looked up at execution.
            // Before 18, a view is refused then too.
            if self.settings.target_version() >= TargetVersion::Pg18
                && self.catalog()[target].kind == RelationKind::View
            {
                return Err(Diagnostic::new(
                    "0A000",
                    "WHERE CURRENT OF on a view is not implemented",
                )
                .into());
            }
            return Ok(());
        };
        self.where_expr(scope, expr, ExprKind::Where)
    }

    /// The condition of a `WHERE`, coerced to boolean.
    fn where_expr(&mut self, scope: &Scope, expr: &'a Expr<'a>, kind: ExprKind) -> Result<()> {
        self.expr_kind = kind;
        let typed = self.expr(scope, expr)?;
        let (_, steps) = self.coercer().coerce_to_boolean(&typed, "WHERE")?;
        self.record_coercions(expr, steps);
        Ok(())
    }

    /// A `qualified_name`: schema and relation name.
    fn qualified_name(
        &self,
        qn: &'a QualifiedName<'a>,
        location: usize,
    ) -> Result<(Option<String>, String)> {
        let mut parts = self.qualified_name_parts(qn)?;
        if parts.len() > 2 {
            return Err(unsupported(
                "catalog-qualified table name",
                Some(location..location),
            ));
        }
        let name = parts.pop().expect("at least one part");
        Ok((parts.pop(), name))
    }

    /// A `relation_expr`: the name, and whether inheritance children are
    /// included (`ONLY` excludes them; a trailing `*` is the default).
    fn relation_expr(&self, r: &'a RelationExpr<'a>) -> (&'a QualifiedName<'a>, bool) {
        match self.get(r) {
            RelationExpr::Only(o) => match self.get(o) {
                OnlyRelation::Parens(p) => (&self.get(p).name, false),
                OnlyRelation::Plain(q) => (q, false),
            },
            RelationExpr::Named(n) => (&self.get(n).name, true),
        }
    }

    /// `setTargetTable`: the target relation of a DML statement, added to
    /// the namespace when it is also a source of values.
    fn dml_target(
        &mut self,
        scope: &mut Scope,
        table: &'a QualifiedName<'a>,
        alias: Option<String>,
        inh: bool,
        also_source: bool,
        event: DmlEvent,
    ) -> Result<usize> {
        let location = self.span(table).start;
        let (schema, name) = self.qualified_name(table, location)?;
        let rt_index = self.relations.add_range_table_entry(
            scope,
            schema.as_deref(),
            &name,
            alias.as_deref(),
            &[],
            inh,
            location,
        )?;
        self.relations.queries.relation_is_target(event);
        if also_source {
            scope.namespace.push(NamespaceItem::plain(rt_index));
        }
        Ok(rt_index)
    }

    /// `rewriteTargetListIU`'s checks on generated and identity columns,
    /// which the rewriter raises at parse time. `assigned` holds each column
    /// of the relation that is written.
    fn generated_column_checks(
        &self,
        relation: pgtk_catalog::Handle<pgtk_catalog::Relation>,
        assigned: &[AssignedColumn],
        override_kind: Option<&'a OverridingKind>,
        insert: bool,
    ) -> Result<()> {
        let rel = &self.catalog()[relation];
        // process_matched_tle merges assignments to the fields and the
        // elements of one column, and refuses each other repeat.
        for (i, set) in assigned.iter().enumerate() {
            if assigned[..i]
                .iter()
                .any(|prior| prior.attnum == set.attnum && !(prior.partial && set.partial))
            {
                let name = rel
                    .column_at(set.attnum)
                    .map_or_else(String::new, |c| c.name.to_string());
                return Err(Diagnostic::new(
                    "42601",
                    format!("multiple assignments to same column \"{name}\""),
                )
                .into());
            }
        }
        for column in &rel.columns {
            let entry = assigned.iter().find(|set| set.attnum == column.position);
            let mut apply_default = match entry {
                None => insert,
                Some(set) => set.all_default,
            };
            let name = column.name.to_string();
            if insert {
                if column.identity == Some(pgtk_catalog::Identity::Always) && !apply_default {
                    match override_kind {
                        Some(OverridingKind::User) => apply_default = true,
                        Some(OverridingKind::System) => {}
                        None => {
                            return Err(Diagnostic::new(
                                "428C9",
                                format!("cannot insert a non-DEFAULT value into column \"{name}\""),
                            )
                            .detail(format!(
                                "Column \"{name}\" is an identity column defined as GENERATED ALWAYS."
                            ))
                            .hint("Use OVERRIDING SYSTEM VALUE to override.")
                            .into());
                        }
                    }
                }
                if column.identity == Some(pgtk_catalog::Identity::ByDefault)
                    && matches!(override_kind, Some(OverridingKind::User))
                {
                    apply_default = true;
                }
                if column.is_generated() && !apply_default {
                    return Err(Diagnostic::new(
                        "428C9",
                        format!("cannot insert a non-DEFAULT value into column \"{name}\""),
                    )
                    .detail(format!("Column \"{name}\" is a generated column."))
                    .into());
                }
            } else if entry.is_some() && !apply_default {
                if column.identity == Some(pgtk_catalog::Identity::Always) {
                    return Err(Diagnostic::new(
                        "428C9",
                        format!("column \"{name}\" can only be updated to DEFAULT"),
                    )
                    .detail(format!(
                        "Column \"{name}\" is an identity column defined as GENERATED ALWAYS."
                    ))
                    .into());
                }
                if column.is_generated() {
                    return Err(Diagnostic::new(
                        "428C9",
                        format!("column \"{name}\" can only be updated to DEFAULT"),
                    )
                    .detail(format!("Column \"{name}\" is a generated column."))
                    .into());
                }
            }
        }
        Ok(())
    }

    /// `attnameAttNum`: a column of the target relation by name, with the
    /// system columns when `sys_ok`.
    fn target_attnum(
        &self,
        relation: pgtk_catalog::Handle<pgtk_catalog::Relation>,
        name: &str,
        sys_ok: bool,
    ) -> Option<(i16, TypeRef, Typmod)> {
        let rel = &self.catalog()[relation];
        if let Some(c) = rel.columns.iter().find(|c| c.name == name) {
            return Some((c.position, c.ty, c.typmod.0));
        }
        if sys_ok && let Some((attnum, ty)) = crate::relation::system_attribute(self.types(), name)
        {
            return Some((attnum, ty, -1));
        }
        None
    }

    /// `transformAssignedExpr` without indirection: the value is coerced
    /// to the column in assignment context.
    #[allow(clippy::too_many_arguments)]
    fn assign(
        &mut self,
        scope: &Scope,
        value: &InsertValue<'a>,
        colname: &str,
        ty: TypeRef,
        typmod: Typmod,
        parts: &[&'a IndirectionEl<'a>],
        location: usize,
    ) -> Result<()> {
        let (handle, typed) = match value {
            InsertValue::Default(_) => {
                if let Some(first) = parts.first() {
                    let message = match self.get(*first) {
                        IndirectionEl::Subscript(_) => "cannot set an array element to DEFAULT",
                        IndirectionEl::Field(_) => "cannot set a subfield to DEFAULT",
                    };
                    return Err(Diagnostic::new("0A000", message).at(location).into());
                }
                return Ok(());
            }
            InsertValue::Expr(h, t) => (Some(*h), t.clone()),
            InsertValue::Column(t) => (None, t.clone()),
        };
        // transformAssignmentIndirection: the target is the element, the
        // slice or the field the indirection names.
        let (ty, typmod, kind) =
            self.assignment_target(scope, colname, ty, typmod, parts, location)?;
        let coerced = self.coercer().coerce_to_target_type(
            &typed,
            ty,
            typmod,
            CoercionContext::Assignment,
        )?;
        match coerced {
            Some((_, steps)) => {
                if let Some(h) = handle {
                    self.record_coercions(h, steps);
                }
                Ok(())
            }
            None => {
                let (message, at) = match kind {
                    AssignKind::Plain => (
                        format!(
                            "column \"{colname}\" is of type {} but expression is of type {}",
                            self.types().format(ty),
                            self.types().format(typed.ty)
                        ),
                        typed.location,
                    ),
                    AssignKind::Subscripted(name) => (
                        format!(
                            "subscripted assignment to \"{name}\" requires type {} but expression is of type {}",
                            self.types().format(ty),
                            self.types().format(typed.ty)
                        ),
                        location,
                    ),
                    AssignKind::Subfield(name) => (
                        format!(
                            "subfield \"{name}\" is of type {} but expression is of type {}",
                            self.types().format(ty),
                            self.types().format(typed.ty)
                        ),
                        location,
                    ),
                };
                let target = self.types().format(ty);
                let mut d = Diagnostic::new("42804", message)
                    .hint("You will need to rewrite or cast the expression.")
                    .at(at);
                let text = self.has_type(typed.ty);
                d = match handle.map(|h| self.span(h)).filter(|span| *span != (0..0)) {
                    Some(span) => d.label_span(span, text, true),
                    None => d.label_token_at(typed.location, text, true),
                };
                if location != typed.location {
                    d = d.label_token_at(location, format!("is of type `{target}`"), false);
                }
                Err(d
                    .explained(
                        crate::Explanation::default()
                            .with_help(format!("cast the expression to `{target}`")),
                    )
                    .into())
            }
        }
    }

    /// `transformAssignmentIndirection` down to the value's own target:
    /// its type and typmod, and how the target was reached.
    #[allow(clippy::too_many_arguments)]
    fn assignment_target(
        &mut self,
        scope: &Scope,
        colname: &str,
        ty: TypeRef,
        typmod: Typmod,
        parts: &[&'a IndirectionEl<'a>],
        location: usize,
    ) -> Result<(TypeRef, Typmod, AssignKind)> {
        let mut ty = ty;
        let mut typmod = typmod;
        let mut name = colname.to_owned();
        let mut kind = AssignKind::Plain;
        let mut subs: Vec<&'a BracketSubscript<'a>> = Vec::new();
        for part in parts {
            match self.get(*part) {
                IndirectionEl::Subscript(b) => subs.push(b),
                IndirectionEl::Field(f) => {
                    if !subs.is_empty() {
                        (ty, typmod) = self.subscript_target(scope, ty, typmod, &subs, location)?;
                        subs.clear();
                    }
                    let (fname, _) = self.alias_name(&self.get(f).name)?;
                    let (base, base_typmod) = self.types().base_type_and_typmod(ty, typmod);
                    let _ = base_typmod;
                    let TypeKind::Composite(detail) = &self.catalog()[base].kind else {
                        return Err(Diagnostic::new(
                            "42804",
                            format!(
                                "cannot assign to field \"{fname}\" of column \"{name}\" because its type {} is not a composite type",
                                self.types().format(ty)
                            ),
                        )
                        .at(location)
                        .into());
                    };
                    let Some(field) = detail.fields.iter().find(|fl| fl.name.as_str() == fname)
                    else {
                        if detail.relation.is_some()
                            && crate::relation::system_attribute(self.types(), &fname).is_some()
                        {
                            return Err(Diagnostic::new(
                                "42703",
                                format!("cannot assign to system column \"{fname}\""),
                            )
                            .at(location)
                            .into());
                        }
                        return Err(Diagnostic::new(
                            "42703",
                            format!(
                                "cannot assign to field \"{fname}\" of column \"{name}\" because there is no such column in data type {}",
                                self.types().format(ty)
                            ),
                        )
                        .at(location)
                        .into());
                    };
                    ty = field.ty;
                    typmod = field.typmod.0;
                    name = fname;
                    kind = AssignKind::Subfield(name.clone());
                }
            }
        }
        if !subs.is_empty() {
            (ty, typmod) = self.subscript_target(scope, ty, typmod, &subs, location)?;
            kind = AssignKind::Subscripted(name);
        }
        Ok((ty, typmod, kind))
    }

    /// `transformAssignmentSubscripts`: the type a subscripted assignment
    /// needs, the element for an index and the container for a slice.
    fn subscript_target(
        &mut self,
        scope: &Scope,
        ty: TypeRef,
        typmod: Typmod,
        subs: &[&'a BracketSubscript<'a>],
        location: usize,
    ) -> Result<(TypeRef, Typmod)> {
        let base = Typed {
            ty,
            typmod,
            form: Form::Other,
            location,
            returns_set: false,
        };
        let t = self.subscripts(scope, &base, subs, location)?;
        Ok((t.ty, t.typmod))
    }

    /// The scope of a RETURNING list from 18 on, where `OLD` and `NEW` name
    /// the row of the target relation before and after the command, unless
    /// `RETURNING WITH` gives them other names. `target` is the target's
    /// range table index.
    fn returning_scope(
        &self,
        scope: &Scope,
        target: usize,
        clause: &'a ReturningClause<'a>,
    ) -> Result<Scope> {
        /// `addNSItemForReturning`: the name takes a relation name and gives
        /// no unqualified column. The entry is one more of the target
        /// relation, where PostgreSQL has one entry with two namespace items.
        fn add(relations: &Relations<'_>, scope: &mut Scope, target: usize, name: String) {
            let mut entry = scope.rtable[target - 1].clone();
            entry.alias = Some(name.clone());
            entry.eref_name = name;
            scope.rtable.push(entry);
            scope.namespace.push(NamespaceItem {
                cols_visible: false,
                ..NamespaceItem::plain(scope.rtable.len())
            });
            relations.queries.target_alias(scope.rtable.len());
        }
        let taken = |scope: &Scope, name: &str| -> Result<bool> {
            Ok(self
                .relations
                .refname_namespace_item(scope, &[], None, name, NO_LOCATION)?
                .is_some())
        };
        let mut scope = scope.clone();
        #[cfg(feature = "since-pg18")]
        let (mut old_named, mut new_named) = (false, false);
        #[cfg(not(feature = "since-pg18"))]
        let (old_named, new_named) = (false, false);
        #[cfg(feature = "since-pg18")]
        if let Some(ref with) = clause.with {
            for option in self.list(&self.get(with).0) {
                let at = self.span(option).start;
                let option = self.get(option);
                let (what, named) = match self.get(&option.kind) {
                    ReturningOptionKind::Old => ("OLD", &mut old_named),
                    ReturningOptionKind::New => ("NEW", &mut new_named),
                };
                if std::mem::replace(named, true) {
                    return Err(Diagnostic::new(
                        "42601",
                        format!("{what} cannot be specified multiple times"),
                    )
                    .at(at)
                    .into());
                }
                let name = self.col_id(&option.alias)?.0;
                if taken(&scope, &name)? {
                    return Err(Diagnostic::new(
                        "42712",
                        format!("table name \"{name}\" specified more than once"),
                    )
                    .at(at)
                    .into());
                }
                add(&self.relations, &mut scope, target, name);
            }
        }
        #[cfg(not(feature = "since-pg18"))]
        let _ = clause;
        for (named, name) in [(old_named, "old"), (new_named, "new")] {
            if !named && !taken(&scope, name)? {
                add(&self.relations, &mut scope, target, name.to_owned());
            }
        }
        Ok(scope)
    }

    /// `transformReturningList`.
    fn returning(
        &mut self,
        scope: &Scope,
        target: usize,
        clause: Option<&'a ReturningClause<'a>>,
        kind: ExprKind,
    ) -> Result<Vec<TargetEntry>> {
        let Some(r) = clause else {
            return Ok(Vec::new());
        };
        self.relations.queries.has_returning();
        let with_old_and_new;
        let scope = if self.settings.target_version() >= TargetVersion::Pg18 {
            with_old_and_new = self.returning_scope(scope, target, self.get(r))?;
            &with_old_and_new
        } else {
            scope
        };
        let saved = self.expr_kind;
        self.expr_kind = kind;
        let mut list = Vec::new();
        for item in self.list(&self.get(r).items) {
            self.target_item(scope, item, &mut list)?;
        }
        self.expr_kind = saved;
        if list.is_empty() {
            let first = self.list(&self.get(r).items).first();
            let at = first.map_or(self.span(r).start, |item| self.span(item).start);
            return Err(
                Diagnostic::new("42601", "RETURNING must have at least one column")
                    .at(at)
                    .into(),
            );
        }
        let text = self.types().builtin(Builtin::Text);
        for entry in &mut list {
            if self.types().is_unknown(entry.ty) {
                entry.ty = text;
                entry.typmod = -1;
            }
        }
        let exprs: Vec<Option<&'a Expr<'a>>> = vec![None; list.len()];
        self.assign_query_collations(scope, &mut list, &exprs, &[])?;
        Ok(list)
    }

    /// `transformInsertStmt`, returning the RETURNING list.
    fn insert(&mut self, handle: &'a InsertStmt<'a>) -> Result<Vec<TargetEntry>> {
        let stmt = self.get(handle);
        let mut scope = self.level_scope();
        let alias = match &stmt.alias {
            Some(a) => Some(self.col_id(&self.get(a).name)?.0),
            None => None,
        };
        let rt_index = self.dml_target(
            &mut scope,
            &stmt.table_name,
            alias,
            false,
            false,
            DmlEvent::Insert,
        )?;
        let relation = scope.rtable[rt_index - 1]
            .relation()
            .expect("the target is a relation");
        let relname = self.catalog()[relation].name.to_string();
        // checkInsertTargets
        let mut icolumns: Vec<InsertColumn<'a>> = Vec::new();
        let mut attnums: Vec<i16> = Vec::new();
        let override_kind: Option<&'a OverridingKind>;
        let (cols_given, source) = match self.get(&stmt.rest) {
            InsertRest::Columns(c) => {
                let c = self.get(c);
                override_kind = c.overriding.as_ref().map(|o| self.get(&self.get(o).which));
                // checkInsertTargets: a column written whole once, or in
                // parts any number of times.
                let mut wholecols = std::collections::HashSet::new();
                let mut partialcols = std::collections::HashSet::new();
                for item in self.list(&self.get(&c.columns).items) {
                    let it = self.get(item);
                    let (name, loc) = self.col_id(&it.name)?;
                    let parts = self.assignment_indirection(it.indirection.as_ref())?;
                    let Some((attnum, ty, typmod)) = self.target_attnum(relation, &name, false)
                    else {
                        return Err(Diagnostic::new(
                            "42703",
                            format!("column \"{name}\" of relation \"{relname}\" does not exist"),
                        )
                        .at(loc)
                        .into());
                    };
                    let duplicate = if parts.is_empty() {
                        !wholecols.insert(attnum) || partialcols.contains(&attnum)
                    } else {
                        partialcols.insert(attnum);
                        wholecols.contains(&attnum)
                    };
                    if duplicate {
                        return Err(Diagnostic::new(
                            "42701",
                            format!("column \"{name}\" specified more than once"),
                        )
                        .at(loc)
                        .into());
                    }
                    icolumns.push((name, ty, typmod, loc, parts));
                    attnums.push(attnum);
                }
                (true, Some(&c.source))
            }
            InsertRest::Plain(_) | InsertRest::Default => {
                let source = match self.get(&stmt.rest) {
                    InsertRest::Plain(p) => {
                        let p = self.get(p);
                        override_kind = p.overriding.as_ref().map(|o| self.get(&self.get(o).which));
                        Some(&p.source)
                    }
                    _ => {
                        override_kind = None;
                        None
                    }
                };
                let rel = &self.catalog()[relation];
                let mut cols: Vec<_> = rel.columns.iter().collect();
                cols.sort_by_key(|c| c.position);
                for c in cols {
                    icolumns.push((
                        c.name.to_string(),
                        c.ty,
                        c.typmod.0,
                        NO_LOCATION,
                        Vec::new(),
                    ));
                    attnums.push(c.position);
                }
                (false, source)
            }
        };
        let mut rows: Vec<Vec<InsertValue<'a>>> = Vec::new();
        match source {
            None => {}
            Some(sub_handle) => {
                let sub = self.get(sub_handle);
                let body = self.get(&sub.body);
                let mut value_rows: Option<Vec<&'a ValuesRow<'a>>> = None;
                if sub.with.is_none()
                    && body.order_by.is_none()
                    && body.limit_locking.is_none()
                    && let SelectClause::Values(v) = self.get(&body.clause)
                {
                    value_rows = Some(self.refs(&self.get(v).rows));
                }
                match value_rows {
                    Some(value_rows) => {
                        let saved = self.expr_kind;
                        self.expr_kind = if value_rows.len() > 1 {
                            ExprKind::Values
                        } else {
                            ExprKind::ValuesSingle
                        };
                        let mut width: Option<usize> = None;
                        for row in value_rows {
                            let exprs = self.refs(&self.get(row).values);
                            let mut vals = Vec::with_capacity(exprs.len());
                            for e in &exprs {
                                if let Expr::Default = self.get(*e) {
                                    vals.push(InsertValue::Default(self.span(e).start));
                                } else {
                                    let t = self.expr(&scope, e)?;
                                    vals.push(InsertValue::Expr(e, t));
                                }
                            }
                            if let Some(w) = width
                                && w != vals.len()
                            {
                                let at = exprs
                                    .first()
                                    .map_or(self.span(row).start, |e| self.span(e).start);
                                return Err(Diagnostic::new(
                                    "42601",
                                    "VALUES lists must all be the same length",
                                )
                                .at(at)
                                .into());
                            }
                            width = Some(vals.len());
                            rows.push(vals);
                        }
                        self.expr_kind = saved;
                    }
                    None => {
                        // INSERT ... SELECT: the query keeps its unknown
                        // literals, which are coerced to the columns.
                        let target_list = self.subquery_with(&scope, sub_handle, false, false)?;
                        self.relations.queries.sublink_is_entry(0);
                        let exprs = std::mem::take(&mut self.last_target_exprs);
                        let mut vals = Vec::new();
                        for (i, t) in target_list.iter().enumerate() {
                            if t.junk {
                                continue;
                            }
                            let form = if self.types().is_unknown(t.ty) {
                                match exprs.get(i).copied().flatten().map(|e| self.get(e)) {
                                    Some(Expr::PositionalParam(p)) => {
                                        let text = self.text(&self.get(p).param);
                                        let number: usize =
                                            text.trim_start_matches('$').parse().unwrap_or(0);
                                        Form::Param { number }
                                    }
                                    _ => Form::Const {
                                        is_null: false,
                                        text: t.literal.clone(),
                                    },
                                }
                            } else {
                                Form::Var
                            };
                            vals.push(InsertValue::Column(Typed {
                                ty: t.ty,
                                typmod: t.typmod,
                                form,
                                location: t.location,
                                returns_set: false,
                            }));
                        }
                        rows.push(vals);
                    }
                }
            }
        }
        // transformInsertRow
        for vals in &rows {
            if vals.len() > icolumns.len() {
                return Err(Diagnostic::new(
                    "42601",
                    "INSERT has more expressions than target columns",
                )
                .at(vals[icolumns.len()].location())
                .into());
            }
            if cols_given && vals.len() < icolumns.len() {
                return Err(Diagnostic::new(
                    "42601",
                    "INSERT has more target columns than expressions",
                )
                .at(icolumns[vals.len()].3)
                .into());
            }
            for (v, col) in vals.iter().zip(&icolumns) {
                self.assign(&scope, v, &col.0, col.1, col.2, &col.4, col.3)?;
            }
        }
        scope.namespace = vec![NamespaceItem::plain(rt_index)];
        let conflict_assigned = match &stmt.on_conflict {
            Some(oc) => {
                self.on_conflict(&mut scope, oc, relation, &relname, stmt.returning.is_some())?
            }
            None => None,
        };
        let returning = self.returning(
            &scope,
            rt_index,
            stmt.returning.as_deref(),
            ExprKind::Returning,
        )?;
        // The rewriter's generated and identity column checks.
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        let assigned: Vec<AssignedColumn> = attnums
            .iter()
            .take(width)
            .enumerate()
            .map(|(j, &attnum)| {
                let all_default = rows
                    .iter()
                    .all(|vals| matches!(vals.get(j), Some(InsertValue::Default(_))));
                AssignedColumn {
                    attnum,
                    all_default,
                    partial: !icolumns[j].4.is_empty(),
                }
            })
            .collect();
        let mut sets = vec![AssignedSet {
            assigned,
            override_kind,
            insert: true,
        }];
        if let Some(assigned) = conflict_assigned {
            sets.push(AssignedSet {
                assigned,
                override_kind: None,
                insert: false,
            });
        }
        self.rewrite_target(
            relation,
            DmlEvent::Insert,
            sets,
            stmt.returning.is_some(),
            stmt.on_conflict.is_some(),
            &[],
        )?;
        Ok(returning)
    }

    /// `transformOnConflictClause`: the arbiter, then for DO UPDATE and DO
    /// SELECT the SET list and WHERE with `excluded` in the namespace. Returns the
    /// columns DO UPDATE assigns, for the rewriter's checks.
    fn on_conflict(
        &mut self,
        scope: &mut Scope,
        oc: &'a OnConflictClause<'a>,
        relation: pgtk_catalog::Handle<pgtk_catalog::Relation>,
        relname: &str,
        has_returning: bool,
    ) -> Result<Option<Vec<AssignedColumn>>> {
        #[cfg(not(feature = "since-pg19"))]
        let _ = has_returning;
        let clause = self.get(oc);
        let location = self.span(oc).start;
        // What DO UPDATE sets, and what the WHERE of DO UPDATE or DO SELECT
        // reads. DO NOTHING has neither.
        let (what, assignments, where_clause) = match self.get(&clause.action) {
            ConflictAction::DoUpdate(u) => {
                let u = self.get(u);
                self.relations.queries.on_conflict(Conflict::Update);
                (
                    Some("UPDATE"),
                    self.refs(&u.assignments),
                    u.where_clause.as_ref(),
                )
            }
            ConflictAction::DoNothing => (None, Vec::new(), None),
            #[cfg(feature = "since-pg19")]
            ConflictAction::DoSelect(d) => {
                if !has_returning {
                    return Err(Diagnostic::new(
                        "42601",
                        "ON CONFLICT DO SELECT requires a RETURNING clause",
                    )
                    .at(location)
                    .into());
                }
                self.relations.queries.on_conflict(Conflict::Select {
                    locks: self.get(d).strength.is_some(),
                });
                (
                    Some("SELECT"),
                    Vec::new(),
                    self.get(d).where_clause.as_ref(),
                )
            }
        };
        let schema_name = {
            let rel = &self.catalog()[relation];
            self.catalog()[rel.schema].name.to_string()
        };
        // The `excluded` pseudo-relation joins the range table first.
        let excluded = match what {
            Some(_) => Some(self.relations.add_range_table_entry(
                scope,
                Some(&schema_name),
                relname,
                Some("excluded"),
                &[],
                false,
                location,
            )?),
            None => None,
        };
        if let Some(i) = excluded {
            // The pseudo-relation has the relkind of a composite type: no
            // system columns.
            scope.rtable[i - 1].composite_only = true;
            self.relations.queries.relation_is_excluded();
        }
        // transformOnConflictArbiter
        if let (Some(what), None) = (what, &clause.target) {
            return Err(Diagnostic::new(
                "42601",
                format!(
                    "ON CONFLICT DO {what} requires inference specification or constraint name"
                ),
            )
            .hint("For example, ON CONFLICT (column_name).")
            .at(location)
            .into());
        }
        if schema_name == "pg_catalog" || schema_name == "pg_toast" {
            return Err(Diagnostic::new(
                "0A000",
                "ON CONFLICT is not supported with system catalog tables",
            )
            .at(location)
            .into());
        }
        if let Some(target) = &clause.target {
            match self.get(target) {
                ConflictTarget::Constraint(c) => {
                    // get_relation_constraint_attnos: the constraint must be
                    // one of the target table's.
                    let (name, _) = self.col_id(&self.get(c).name)?;
                    if self.catalog()[relation].constraint(&name).is_none() {
                        return Err(Diagnostic::new(
                            "42704",
                            format!("constraint \"{name}\" for table \"{relname}\" does not exist"),
                        )
                        .into());
                    }
                    self.relations.queries.reads_target();
                }
                ConflictTarget::Index(index) => {
                    let index = self.get(index);
                    let list = &index.columns;
                    // gram.y locates the inference clause at its parenthesis.
                    let start = self.span(&list).start;
                    let infer_location = if self.source[start..].starts_with('(') {
                        start
                    } else {
                        self.source[..start].rfind('(').unwrap_or(start)
                    };
                    let items = self.refs(&self.get(list).0);
                    let saved = self.expr_kind;
                    self.expr_kind = ExprKind::IndexExpression;
                    for item in items {
                        let it = self.get(item);
                        self.plain_inference_element(item, infer_location)?;
                        // resolve_unique_index_expr: the element, then its
                        // collation, then its btree operator class.
                        let expr_location = match self.get(&it.target) {
                            IndexTarget::Col(c) => {
                                let (name, _) = self.col_id(c)?;
                                if self
                                    .relations
                                    .col_name_to_var(scope, &self.outer, &name, infer_location)?
                                    .is_none()
                                {
                                    return Err(self
                                        .relations
                                        .error_missing_column(
                                            scope,
                                            &self.outer,
                                            &name,
                                            infer_location,
                                        )
                                        .into());
                                }
                                infer_location
                            }
                            // A parenthesized expression and a special
                            // expression are both an `a_expr` here.
                            IndexTarget::Expr(e) | IndexTarget::Special(e) => {
                                self.expr(scope, e)?;
                                self.span(e).start
                            }
                            #[cfg(feature = "since-pg16")]
                            IndexTarget::JsonAggregate(f) => {
                                let start = self.span(f).start;
                                self.json_aggregate_func(scope, f, start)?;
                                start
                            }
                            IndexTarget::Func(f) => {
                                let application = &self.get(f).application;
                                let func = self.function_item(f, None)?;
                                let app = self.get(application);
                                self.call(
                                    scope,
                                    CallSite::From(application),
                                    func.name.clone(),
                                    app,
                                    None,
                                    None,
                                    None,
                                    false,
                                    func.location,
                                )?;
                                func.location
                            }
                        };
                        if let Some(cl) = &it.collate {
                            // PostgreSQL 19 keeps where each element is.
                            let at = if self.settings.target_version() >= TargetVersion::Pg19 {
                                self.span(item).start
                            } else {
                                expr_location
                            };
                            self.lookup_collation(&self.get(cl).name, at)?;
                        }
                        if let Some(oc) = &it.opclass {
                            let name = &self.get(oc).name;
                            let (schema, name) =
                                self.schema_and_name(name, self.span(name).start)?;
                            self.lookup_operator_class_parts(schema, name, "btree")?;
                        }
                    }
                    self.expr_kind = saved;
                    self.where_clause_kind(
                        scope,
                        index.where_clause.as_ref(),
                        ExprKind::IndexPredicate,
                    )?;
                }
            }
        }
        let Some(excl_index) = excluded else {
            return Ok(None);
        };
        scope.namespace.push(NamespaceItem::plain(excl_index));
        let assigned = if assignments.is_empty() {
            None
        } else {
            Some(self.set_assignments(scope, relation, relname, &assignments)?)
        };
        self.where_clause(scope, where_clause)?;
        scope.namespace.pop();
        Ok(assigned)
    }

    /// `transformUpdateStmt`, returning the RETURNING list.
    fn update(&mut self, handle: &'a UpdateStmt<'a>) -> Result<Vec<TargetEntry>> {
        let stmt = self.get(handle);
        let mut scope = self.level_scope();
        let alias = match stmt.alias.as_ref().map(|a| self.get(a)) {
            None => None,
            Some(UpdateTableAlias::WithAs(w)) => Some(self.col_id(&self.get(w).name)?.0),
            Some(UpdateTableAlias::Bare(b)) => Some(self.relation_alias_name(b)?),
        };
        let (table_name, inh) = self.relation_expr(&stmt.relation);
        let rt_index =
            self.dml_target(&mut scope, table_name, alias, inh, true, DmlEvent::Update)?;
        let relation = scope.rtable[rt_index - 1]
            .relation()
            .expect("the target is a relation");
        let relname = self.catalog()[relation].name.to_string();
        scope.namespace[0].lateral_only = true;
        scope.namespace[0].lateral_ok = false;
        if let Some(ref from) = stmt.from_clause {
            self.transform_from_clause(&mut scope, from)?;
        }
        scope.namespace[0].lateral_only = false;
        scope.namespace[0].lateral_ok = true;
        self.where_or_current_clause(&scope, relation, stmt.where_clause.as_deref())?;
        let returning = self.returning(
            &scope,
            rt_index,
            stmt.returning.as_deref(),
            ExprKind::Returning,
        )?;
        // transformUpdateTargetList: every value first, then each column.
        let assignments = self.refs(&self.get(&stmt.assignments).0);
        let assigned = self.set_assignments(&scope, relation, &relname, &assignments)?;
        self.rewrite_target(
            relation,
            DmlEvent::Update,
            vec![AssignedSet {
                assigned,
                override_kind: None,
                insert: false,
            }],
            stmt.returning.is_some(),
            false,
            &[],
        )?;
        Ok(returning)
    }

    /// The rewriter's check of `restrict_nonsystem_relation_kind` on each
    /// view that the Statement reads or writes. A Utility Statement is not
    /// rewritten before it runs.
    fn nonsystem_view_check(&self) -> Result<()> {
        if !self.settings.restrict_nonsystem_views || self.analysis.utility {
            return Ok(());
        }
        match self.relations.nonsystem_views.borrow().first() {
            None => Ok(()),
            Some(&view) => Err(Diagnostic::new(
                "55000",
                format!(
                    "access to non-system view \"{}\" is restricted",
                    self.catalog()[view].name
                ),
            )
            .into()),
        }
    }

    /// The rewriter's errors for the row-level security policies of each
    /// table that the Statement reads or writes. PostgreSQL rewrites only a
    /// query at this time. The query inside a Utility Statement, such as
    /// EXPLAIN, is rewritten when the Statement runs.
    fn row_security_check(&self) -> Result<()> {
        let rewritten = match self.get(self.ast) {
            Statement::Query(_) | Statement::With(_) => !self.into_consumed,
            Statement::Insert(_) | Statement::Update(_) | Statement::Delete(_) => true,
            #[cfg(feature = "since-pg15")]
            Statement::Merge(_) => true,
            _ => false,
        };
        if !rewritten {
            return Ok(());
        }
        // Only PostgreSQL's own relations never have a policy.
        let catalog = self.catalog();
        if !self
            .relations
            .tables
            .borrow()
            .iter()
            .any(|table| catalog[*table].oid.0 >= FIRST_NORMAL_OID)
        {
            return Ok(());
        }
        let analyzer = Analyzer::new(catalog, self.settings.clone());
        crate::row_security::check(&analyzer, &self.relations.queries.root())
    }

    /// `RewriteQuery` for the target relation of a data-modifying
    /// statement: the rewriter's generated-column checks, its rules, and
    /// the rewriting of an automatically updatable view onto its base
    /// relation, repeated for that relation.
    fn rewrite_target(
        &mut self,
        relation: pgtk_catalog::Handle<pgtk_catalog::Relation>,
        event: DmlEvent,
        sets: Vec<AssignedSet<'a>>,
        has_returning: bool,
        has_on_conflict: bool,
        merge_kinds: &[MergeKind],
    ) -> Result<()> {
        let mut relation = relation;
        let mut sets = sets;
        // The rule actions that take the place of the command or run with it.
        let mut products = Vec::new();
        for depth in 0.. {
            if depth > 32 {
                return Err(unsupported("views nested too deeply", None));
            }
            // rewriteTargetListIU
            for set in &sets {
                self.generated_column_checks(
                    relation,
                    &set.assigned,
                    set.override_kind,
                    set.insert,
                )?;
            }
            let rel = &self.catalog()[relation];
            let relname = rel.name.to_string();
            // matchLocks
            let has_update_rule = rel.rules.iter().any(|r| r.event == RuleEvent::Update);
            let firing: Vec<&pgtk_catalog::Rule> =
                rel.rules.iter().filter(|r| r.fires.in_origin()).collect();
            if event == DmlEvent::Merge && !firing.is_empty() {
                return Err(Diagnostic::new(
                    "0A000",
                    format!("cannot execute MERGE on relation \"{relname}\""),
                )
                .detail("MERGE is not supported for relations with rules.")
                .into());
            }
            let rule_event = match event {
                DmlEvent::Insert => Some(RuleEvent::Insert),
                DmlEvent::Update => Some(RuleEvent::Update),
                DmlEvent::Delete => Some(RuleEvent::Delete),
                DmlEvent::Merge => None,
            };
            let matching: Vec<&pgtk_catalog::Rule> = firing
                .iter()
                .copied()
                .filter(|r| Some(r.event) == rule_event)
                .collect();
            let instead = matching.iter().any(|r| r.instead && r.unconditional);
            let qual_instead = matching.iter().any(|r| r.instead && !r.unconditional);
            let product = !matching.is_empty();
            for rule in &matching {
                let definition = parse_definition(&rule.definition);
                let actions = definition
                    .as_ref()
                    .map_or_else(Vec::new, |parsed| rule_actions(parsed.ast()));
                let kinds: Vec<RuleActionKind> =
                    actions.iter().copied().map(rule_action_kind).collect();
                #[cfg(feature = "since-pg19")]
                let has_conflict_select = actions.iter().copied().any(selects_on_conflict);
                if self.level() == 0
                    && self.has_modifying_cte
                    && kinds.contains(&RuleActionKind::InsertSelect)
                {
                    // PostgreSQL 16 put the spaces into the message.
                    let select = if self.settings.target_version() < TargetVersion::Pg16 {
                        "INSERT...SELECT"
                    } else {
                        "INSERT ... SELECT"
                    };
                    return Err(Diagnostic::new(
                        "0A000",
                        format!(
                            "{select} rule actions are not supported for queries having data-modifying statements in WITH"
                        ),
                    )
                    .into());
                }
                #[cfg(feature = "since-pg19")]
                if !has_returning && has_conflict_select {
                    return Err(Diagnostic::new(
                        "42601",
                        "ON CONFLICT DO SELECT requires a RETURNING clause",
                    )
                    .detail("A rule action is INSERT ... ON CONFLICT DO SELECT, which requires a RETURNING clause.")
                    .into());
                }
                products.extend(kinds.into_iter().map(|kind| (*rule, kind)));
            }
            let mut updatable_view = false;
            // An INSERT that a trigger takes over does not expand the view.
            if event == DmlEvent::Insert
                && rel.kind == RelationKind::View
                && self.view_has_instead_trigger(relation, event, merge_kinds)
            {
                let mut views = self.relations.nonsystem_views.borrow_mut();
                if let Some(i) = views.iter().position(|view| *view == relation) {
                    views.remove(i);
                }
            }
            if !instead
                && rel.kind == RelationKind::View
                && !self.view_has_instead_trigger(relation, event, merge_kinds)
            {
                if qual_instead {
                    return Err(self.view_not_updatable(
                        relation,
                        event,
                        merge_kinds,
                        Some("Views with conditional DO INSTEAD rules are not automatically updatable."),
                    ));
                }
                // rewriteTargetView
                let info = self.view_info_of(relation)?;
                let insert_or_update = match event {
                    DmlEvent::Insert | DmlEvent::Update => true,
                    DmlEvent::Delete => false,
                    DmlEvent::Merge => merge_kinds
                        .iter()
                        .any(|k| matches!(k, MergeKind::Insert | MergeKind::Update)),
                };
                if let Some(detail) = info.auto_update_detail(event != DmlEvent::Delete) {
                    return Err(self.view_not_updatable(
                        relation,
                        event,
                        merge_kinds,
                        Some(detail),
                    ));
                }
                if insert_or_update {
                    // view_cols_are_auto_updatable: the first modified column
                    // that is not updatable, in the view's column order.
                    // rewriteTargetListIU has added the defaults of the view
                    // to an INSERT, so a column with one is modified too.
                    let mut modified: std::collections::HashSet<i16> = sets
                        .iter()
                        .flat_map(|set| set.assigned.iter().map(|c| c.attnum))
                        .collect();
                    if sets.iter().any(|set| set.insert) {
                        modified.extend(
                            rel.columns
                                .iter()
                                .filter(|c| c.has_default)
                                .map(|c| c.position),
                        );
                    }
                    for (i, col) in info.columns.iter().enumerate() {
                        let attnum = i16::try_from(i + 1).expect("column count");
                        if let Err(reason) = col
                            && modified.contains(&attnum)
                        {
                            let colname = rel
                                .column_at(attnum)
                                .map_or_else(String::new, |c| c.name.to_string());
                            let message = match event {
                                DmlEvent::Insert => {
                                    format!(
                                        "cannot insert into column \"{colname}\" of view \"{relname}\""
                                    )
                                }
                                DmlEvent::Update => {
                                    format!(
                                        "cannot update column \"{colname}\" of view \"{relname}\""
                                    )
                                }
                                _ => format!(
                                    "cannot merge into column \"{colname}\" of view \"{relname}\""
                                ),
                            };
                            return Err(Diagnostic::new("0A000", message).detail(*reason).into());
                        }
                    }
                }
                if event == DmlEvent::Merge
                    && merge_kinds
                        .iter()
                        .any(|k| *k != MergeKind::Nothing && self.instead_trigger_for(relation, *k))
                {
                    return Err(Diagnostic::new(
                        "0A000",
                        format!("cannot merge into view \"{relname}\""),
                    )
                    .detail("MERGE is not supported for views with INSTEAD OF triggers for some actions but not all.")
                    .hint("To enable merging into the view, either provide a full set of INSTEAD OF triggers or drop the existing INSTEAD OF triggers.")
                    .into());
                }
                // The base relation takes the view's place.
                sets = sets
                    .into_iter()
                    .map(|set| AssignedSet {
                        assigned: set
                            .assigned
                            .iter()
                            .filter_map(|set| {
                                // rewriteTargetListIU replaces DEFAULT on a
                                // view column that has a default with that
                                // default; otherwise DEFAULT reaches the base.
                                let has_default =
                                    rel.column_at(set.attnum).is_some_and(|c| c.has_default);
                                info.columns
                                    .get(usize::try_from(set.attnum - 1).ok()?)
                                    .and_then(|c| c.ok())
                                    .map(|attnum| AssignedColumn {
                                        attnum,
                                        all_default: set.all_default && !has_default,
                                        partial: set.partial,
                                    })
                            })
                            .collect(),
                        override_kind: set.override_kind,
                        insert: set.insert,
                    })
                    .collect();
                relation = info.base.expect("an updatable view has a base");
                self.relations.queries.target_is_view_of(relation);
                updatable_view = true;
            } else if (instead || qual_instead) && has_returning {
                // The rewriter keeps the Statement's own RETURNING list, with
                // the view's columns replaced by the rule action's RETURNING
                // expressions, so the Result Descriptor is the list as written
                // against the view; without such an action it refuses.
                let commands = self.instead_commands(relation, event);
                if !commands.iter().any(|(_, returns)| *returns) {
                    let what = match event {
                        DmlEvent::Insert => "INSERT",
                        DmlEvent::Update => "UPDATE",
                        DmlEvent::Delete => "DELETE",
                        DmlEvent::Merge => "MERGE",
                    };
                    return Err(Diagnostic::new(
                        "0A000",
                        format!("cannot perform {what} RETURNING on relation \"{relname}\""),
                    )
                    .hint(format!(
                        "You need an unconditional ON {what} DO INSTEAD rule with a RETURNING clause."
                    ))
                    .into());
                }
                // `QueryRewrite`: when no query is the Statement's own, the
                // last action of its command answers for it. When there is
                // none, or it returns nothing, the server sends no rows.
                let answer = commands.iter().rev().find(|(command, _)| *command == event);
                if self.level() == 0 && instead && !answer.is_some_and(|(_, returns)| *returns) {
                    self.rules_answer_nothing = true;
                }
            }
            if has_on_conflict && (product || has_update_rule) && !updatable_view {
                return Err(Diagnostic::new(
                    "0A000",
                    "INSERT with ON CONFLICT clause cannot be used with table that has INSERT or UPDATE rules",
                )
                .into());
            }
            if !updatable_view {
                if instead {
                    self.relations.queries.is_replaced();
                }
                // A data-modifying statement below the top level is the query
                // of a WITH item.
                if self.level() > 0 {
                    check_rewritten_cte(&products, !instead)?;
                }
                return Ok(());
            }
        }
        Ok(())
    }

    /// `view_has_instead_trigger`.
    /// The parts of a possibly qualified name: at most a schema and a
    /// name, as `DeconstructQualifiedName` allows.
    fn schema_and_name(&self, qn: &'a AnyName<'a>, at: usize) -> Result<(Option<String>, String)> {
        let mut parts = self.any_name_parts(qn)?;
        if parts.len() > 2 {
            return Err(Diagnostic::new(
                "42601",
                format!(
                    "improper qualified name (too many dotted names): {}",
                    parts.join(".")
                ),
            )
            .at(at)
            .into());
        }
        let name = parts.pop().expect("at least one part");
        Ok((parts.pop(), name))
    }

    /// `LookupCollation`: by name through the Search Path, for the
    /// database encoding.
    fn lookup_collation(
        &self,
        qn: &'a AnyName<'a>,
        at: usize,
    ) -> Result<pgtk_catalog::Handle<Collation>> {
        let (schema, name) = self.schema_and_name(qn, at)?;
        let catalog = self.catalog();
        let found = match &schema {
            Some(schema) => catalog.collation_named(&pgtk_catalog::QualifiedName::new(
                schema.as_str(),
                name.as_str(),
            )),
            None => catalog.collation_visible(self.resolver.search_path, &name),
        };
        found.ok_or_else(|| {
            let written = match &schema {
                Some(schema) => format!("{schema}.{name}"),
                None => name.clone(),
            };
            Diagnostic::new(
                "42704",
                format!(
                    "collation \"{written}\" for encoding \"{}\" does not exist",
                    catalog.metadata().encoding.name
                ),
            )
            .at(at)
            .into()
        })
    }

    /// The first checks of `resolve_unique_index_expr`: the raw grammar has the
    /// index element of CREATE INDEX in ON CONFLICT, and an element with an
    /// order is refused. From 19 opclass options are refused too, and the
    /// position is that of the element.
    fn plain_inference_element(
        &self,
        handle: &'a ConflictTargetItem<'a>,
        infer_location: usize,
    ) -> Result<()> {
        let element = self.get(handle);
        let from_19 = self.settings.target_version() >= TargetVersion::Pg19;
        let options = element
            .opclass
            .as_ref()
            .is_some_and(|opclass| self.get(opclass).options.is_some());
        let message = if element.dir.is_some() {
            "ASC/DESC is not allowed in ON CONFLICT clause"
        } else if element.nulls.is_some() {
            "NULLS FIRST/LAST is not allowed in ON CONFLICT clause"
        } else if from_19 && options {
            "operator class options are not allowed in ON CONFLICT clause"
        } else {
            return Ok(());
        };
        let at = if from_19 {
            self.span(handle).start
        } else {
            infer_location
        };
        Err(Diagnostic::new("42P10", message).at(at).into())
    }

    /// `get_opclass_oid` for an access method, without a position.
    fn lookup_operator_class_parts(
        &self,
        schema: Option<String>,
        name: String,
        method: &str,
    ) -> Result<pgtk_catalog::Handle<pgtk_catalog::OperatorClass>> {
        let catalog = self.catalog();
        let found = match &schema {
            Some(schema) => catalog.operator_class_named(
                &pgtk_catalog::QualifiedName::new(schema.as_str(), name.as_str()),
                method,
            ),
            None => catalog.operator_class_visible(self.resolver.search_path, &name, method),
        };
        found.ok_or_else(|| {
            let written = match &schema {
                Some(schema) => format!("{schema}.{name}"),
                None => name.clone(),
            };
            Diagnostic::new(
                "42704",
                format!(
                    "operator class \"{written}\" does not exist for access method \"{method}\""
                ),
            )
            .into()
        })
    }

    /// The data-modifying actions of the DO INSTEAD rules for the event, in
    /// the order in which they run, each with whether it has a RETURNING
    /// list. They are read from the definitions of the rules.
    fn instead_commands(
        &self,
        relation: pgtk_catalog::Handle<pgtk_catalog::Relation>,
        event: DmlEvent,
    ) -> Vec<(DmlEvent, bool)> {
        let rule_event = match event {
            DmlEvent::Insert => RuleEvent::Insert,
            DmlEvent::Update => RuleEvent::Update,
            DmlEvent::Delete => RuleEvent::Delete,
            DmlEvent::Merge => return Vec::new(),
        };
        let mut commands = Vec::new();
        for rule in &self.catalog()[relation].rules {
            if rule.event == rule_event
                && rule.instead
                && let Some(definition) = parse_definition(&rule.definition)
            {
                commands.extend(
                    rule_actions(definition.ast())
                        .into_iter()
                        .filter_map(rule_action_command),
                );
            }
        }
        commands
    }

    fn view_has_instead_trigger(
        &self,
        relation: pgtk_catalog::Handle<pgtk_catalog::Relation>,
        event: DmlEvent,
        merge_kinds: &[MergeKind],
    ) -> bool {
        match event {
            DmlEvent::Insert => self.instead_trigger_for(relation, MergeKind::Insert),
            DmlEvent::Update => self.instead_trigger_for(relation, MergeKind::Update),
            DmlEvent::Delete => self.instead_trigger_for(relation, MergeKind::Delete),
            DmlEvent::Merge => merge_kinds
                .iter()
                .all(|k| *k == MergeKind::Nothing || self.instead_trigger_for(relation, *k)),
        }
    }

    /// Whether the relation has an INSTEAD OF row trigger for the command.
    fn instead_trigger_for(
        &self,
        relation: pgtk_catalog::Handle<pgtk_catalog::Relation>,
        kind: MergeKind,
    ) -> bool {
        self.catalog()[relation].triggers.iter().any(|t| {
            t.is_instead_of_row()
                && match kind {
                    MergeKind::Insert => t.insert,
                    MergeKind::Update => t.update,
                    MergeKind::Delete => t.delete,
                    MergeKind::Nothing => false,
                }
        })
    }

    /// `error_view_not_updatable`.
    fn view_not_updatable(
        &self,
        relation: pgtk_catalog::Handle<pgtk_catalog::Relation>,
        event: DmlEvent,
        merge_kinds: &[MergeKind],
        detail: Option<&'static str>,
    ) -> AnalyzeError {
        let relname = self.catalog()[relation].name.to_string();
        let (message, hint) = match event {
            DmlEvent::Insert => (
                format!("cannot insert into view \"{relname}\""),
                "To enable inserting into the view, provide an INSTEAD OF INSERT trigger or an unconditional ON INSERT DO INSTEAD rule.".to_owned(),
            ),
            DmlEvent::Update => (
                format!("cannot update view \"{relname}\""),
                "To enable updating the view, provide an INSTEAD OF UPDATE trigger or an unconditional ON UPDATE DO INSTEAD rule.".to_owned(),
            ),
            DmlEvent::Delete => (
                format!("cannot delete from view \"{relname}\""),
                "To enable deleting from the view, provide an INSTEAD OF DELETE trigger or an unconditional ON DELETE DO INSTEAD rule.".to_owned(),
            ),
            DmlEvent::Merge => {
                let missing = merge_kinds
                    .iter()
                    .find(|k| **k != MergeKind::Nothing && !self.instead_trigger_for(relation, **k))
                    .copied()
                    .unwrap_or(MergeKind::Nothing);
                match missing {
                    MergeKind::Update => (
                        format!("cannot update view \"{relname}\""),
                        "To enable updating the view using MERGE, provide an INSTEAD OF UPDATE trigger.".to_owned(),
                    ),
                    MergeKind::Delete => (
                        format!("cannot delete from view \"{relname}\""),
                        "To enable deleting from the view using MERGE, provide an INSTEAD OF DELETE trigger.".to_owned(),
                    ),
                    _ => (
                        format!("cannot insert into view \"{relname}\""),
                        "To enable inserting into the view using MERGE, provide an INSTEAD OF INSERT trigger.".to_owned(),
                    ),
                }
            }
        };
        let mut d = Diagnostic::new("55000", message).hint(hint);
        if let Some(detail) = detail {
            d = d.detail(detail);
        }
        d.into()
    }

    /// The view's query analysed on its own, with the search path the
    /// Catalog was loaded under, as `pg_get_viewdef` wrote it.
    fn view_info_of(
        &self,
        relation: pgtk_catalog::Handle<pgtk_catalog::Relation>,
    ) -> Result<ViewInfo> {
        let catalog = self.catalog();
        let Some(text) = catalog[relation].view_definition.as_deref() else {
            return Err(unsupported("a view without a definition", None));
        };
        let analyzer = Analyzer::new(catalog, self.settings.clone()).for_definitions();
        analyzer.view_info(text).map_err(|e| match e {
            AnalyzeError::Diagnostic(d) => {
                unsupported(format!("view definition: {}", d.message), None)
            }
            other => other,
        })
    }

    /// The shape of this Walker's statement as a view query, after
    /// `statement()` analysed it.
    fn view_shape(&self) -> Result<ViewInfo> {
        let root = self.ast;
        let (mut cte, mut body) = match self.get(root) {
            Statement::Query(b) => (false, self.get(b)),
            Statement::With(w) => {
                let ws = self.get(w);
                match self.get(&ws.body) {
                    WithBody::Query(b) => (true, self.get(b)),
                    _ => return Err(unsupported("view definition form", None)),
                }
            }
            _ => return Err(unsupported("view definition form", None)),
        };
        let mut limit = false;
        let mut setop = false;
        let select = loop {
            let qb = self.get(body);
            let (own_limit, _) = self.limit_locking(qb.limit_locking.as_deref());
            limit |= own_limit.is_some();
            match self.get(&qb.clause) {
                SelectClause::Parens(p) => {
                    let inner = self.get(&self.get(p).inner);
                    cte |= inner.with.is_some();
                    body = self.get(&inner.body);
                }
                SelectClause::Select(s) => break Some(self.get(s)),
                SelectClause::Union(..)
                | SelectClause::Except(..)
                | SelectClause::Intersect(..) => {
                    setop = true;
                    break None;
                }
                SelectClause::Values(_) | SelectClause::Table(_) => break None,
            }
        };
        let single_table =
            "Views that do not select from a single table or view are not automatically updatable.";
        let Some(select) = select else {
            let detail = if setop {
                "Views containing UNION, INTERSECT, or EXCEPT are not automatically updatable."
            } else if cte {
                "Views containing WITH are not automatically updatable."
            } else if limit {
                "Views containing LIMIT or OFFSET are not automatically updatable."
            } else {
                single_table
            };
            return Ok(ViewInfo {
                detail: Some(detail),
                base: None,
                columns: Vec::new(),
            });
        };
        let stmt = self.get(select);
        let (distinct, items, from) = match stmt.head.as_ref().map(|h| self.get(h)) {
            None => (false, Vec::new(), None),
            Some(SelectHead::Distinct(d)) => {
                let l = self.get(&self.get(d).targets);
                (true, self.refs(&l.items), self.opt(&l.from_clause))
            }
            Some(SelectHead::DistinctOn(d)) => {
                let l = self.get(&self.get(d).targets);
                (true, self.refs(&l.items), self.opt(&l.from_clause))
            }
            Some(SelectHead::Plain(t)) => self.view_targets(t),
            Some(SelectHead::All(a)) => match &self.get(a).targets {
                Some(t) => self.view_targets(t),
                None => (false, Vec::new(), None),
            },
        };
        let detail = if distinct {
            Some("Views containing DISTINCT are not automatically updatable.")
        } else if stmt.group_by.is_some() {
            Some("Views containing GROUP BY are not automatically updatable.")
        } else if stmt.having.is_some() {
            Some("Views containing HAVING are not automatically updatable.")
        } else if cte {
            Some("Views containing WITH are not automatically updatable.")
        } else if limit {
            Some("Views containing LIMIT or OFFSET are not automatically updatable.")
        } else if self.has_aggs {
            Some("Views that return aggregate functions are not automatically updatable.")
        } else if self.has_window_funcs {
            Some("Views that return window functions are not automatically updatable.")
        } else if self.has_target_srfs {
            Some("Views that return set-returning functions are not automatically updatable.")
        } else {
            None
        };
        if let Some(detail) = detail {
            return Ok(ViewInfo {
                detail: Some(detail),
                base: None,
                columns: Vec::new(),
            });
        }
        // One FROM item that is a table or view, without joins.
        let tables: Vec<&'a TableRef<'a>> = from
            .map(|f| self.refs(&self.get(f).tables))
            .unwrap_or_default();
        let single = match tables.as_slice() {
            [t] => {
                let tr = self.get(*t);
                self.list(&tr.joins).is_empty()
                    && match self.get(&tr.base) {
                        SimpleTableRef::Named(n) => !matches!(
                            self.get(n).tail.as_ref().map(|t| self.get(t)),
                            Some(NamedTableRefTail::Function(_))
                        ),
                        SimpleTableRef::Only(_) | SimpleTableRef::ColName(_) => true,
                        _ => false,
                    }
            }
            _ => false,
        };
        let rtable = self.analysis.range_tables.get(select);
        let base = if single {
            rtable
                .and_then(|r| r.first())
                .and_then(crate::relation::RangeTableEntry::relation)
                .filter(|b| {
                    matches!(
                        self.catalog()[*b].kind,
                        RelationKind::Table
                            | RelationKind::ForeignTable
                            | RelationKind::View
                            | RelationKind::PartitionedTable
                    )
                })
        } else {
            None
        };
        let Some(base) = base else {
            return Ok(ViewInfo {
                detail: Some(single_table),
                base: None,
                columns: Vec::new(),
            });
        };
        if self.base_has_tablesample(&self.get(tables[0]).base) {
            return Ok(ViewInfo {
                detail: Some("Views containing TABLESAMPLE are not automatically updatable."),
                base: Some(base),
                columns: Vec::new(),
            });
        }
        // view_col_is_auto_updatable per output column.
        let mut columns = Vec::new();
        for item in items {
            match self.get(item) {
                SelectItem::Star(_) => {
                    let entries = self
                        .analysis
                        .star_expansions
                        .get(item)
                        .cloned()
                        .unwrap_or_default();
                    for e in entries {
                        columns.push(match e.origin {
                            Some((r, attnum)) if r == base && attnum > 0 => Ok(attnum),
                            _ => Err("View columns that are not columns of their base relation are not updatable."),
                        });
                    }
                }
                SelectItem::Expr(e) => {
                    let expr = self.get(&self.get(e).expr);
                    columns.push(match self.plain_var(expr) {
                        Some(var) if var.varno == 1 && var.levelsup == 0 => {
                            if var.varattno < 0 {
                                Err("View columns that refer to system columns are not updatable.")
                            } else if var.varattno == 0 {
                                Err("View columns that return whole-row references are not updatable.")
                            } else {
                                Ok(var.varattno)
                            }
                        }
                        _ => Err("View columns that are not columns of their base relation are not updatable."),
                    });
                }
            }
        }
        Ok(ViewInfo {
            detail: None,
            base: Some(base),
            columns,
        })
    }

    /// Whether a relation form in FROM carries a TABLESAMPLE clause.
    fn base_has_tablesample(&self, base: &'a SimpleTableRef<'a>) -> bool {
        match self.get(base) {
            SimpleTableRef::Named(n) => match self.get(n).tail.as_ref().map(|t| self.get(t)) {
                Some(NamedTableRefTail::Alias(a)) => self.get(a).tablesample.is_some(),
                Some(NamedTableRefTail::Inherited(i)) => self.get(i).tablesample.is_some(),
                Some(NamedTableRefTail::Sample(_)) => true,
                _ => false,
            },
            SimpleTableRef::ColName(c) => match self.get(c).tail.as_ref().map(|t| self.get(t)) {
                Some(ColNameTableTail::Alias(a)) => self.get(a).tablesample.is_some(),
                Some(ColNameTableTail::Inherited(i)) => self.get(i).tablesample.is_some(),
                Some(ColNameTableTail::Sample(_)) => true,
                _ => false,
            },
            SimpleTableRef::Only(o) => self.get(o).tablesample.is_some(),
            _ => false,
        }
    }

    /// The items and FROM clause of a plain or ALL target list.
    fn view_targets(
        &self,
        targets: &'a SelectTargets<'a>,
    ) -> (bool, Vec<&'a SelectItem<'a>>, Option<&'a FromClause<'a>>) {
        match self.get(targets) {
            SelectTargets::Items(l) => {
                let l = self.get(l);
                (false, self.refs(&l.items), l.from_clause.as_deref())
            }
            SelectTargets::Into(i) => (false, Vec::new(), self.get(i).from_clause.as_deref()),
            SelectTargets::Empty(f) => (false, Vec::new(), Some(f)),
        }
    }

    /// `transformUpdateTargetList`: every value first, then each column;
    /// returns each assigned column with whether its value is `DEFAULT`.
    fn set_assignments(
        &mut self,
        scope: &Scope,
        relation: pgtk_catalog::Handle<pgtk_catalog::Relation>,
        relname: &str,
        assignments: &[&'a SetAssignment<'a>],
    ) -> Result<Vec<AssignedColumn>> {
        // Each target: its column handle, its indirection, and its value.
        let mut values: Vec<(&'a ColId<'a>, Vec<&'a IndirectionEl<'a>>, InsertValue<'a>)> =
            Vec::new();
        self.expr_kind = ExprKind::UpdateSource;
        for a in assignments {
            match self.get(*a) {
                SetAssignment::Tuple(t) => {
                    // transformMultiAssignRef: a ROW() or a sub-SELECT with
                    // one value per target.
                    let t = self.get(t);
                    let targets = self.refs(&self.get(&t.columns).0);
                    let source = &t.values;
                    let at = self.span(&source).start;
                    let sources: Vec<InsertValue<'a>> = if let Some(elements) =
                        self.row_elements(source)
                    {
                        // transformRowExpr with DEFAULT allowed and `t.*`
                        // expanded to the columns.
                        let mut values = Vec::new();
                        for e in elements {
                            if let Expr::Default = self.get(e) {
                                values.push(InsertValue::Default(self.span(e).start));
                            } else if let Some(entries) = self.star_columns(scope, e)? {
                                for entry in entries {
                                    values.push(InsertValue::Column(Typed {
                                        ty: entry.ty,
                                        typmod: entry.typmod,
                                        form: Form::Var,
                                        location: entry.location,
                                        returns_set: false,
                                    }));
                                }
                            } else {
                                let typed = self.expr(scope, e)?;
                                values.push(InsertValue::Expr(e, typed));
                            }
                        }
                        if values.len() != targets.len() {
                            return Err(Diagnostic::new(
                                "42601",
                                "number of columns does not match number of values",
                            )
                            .at(at)
                            .into());
                        }
                        values
                    } else if let Expr::SubSelect(q) = self.get(source) {
                        let sub = &self.get(q).inner;
                        self.sublinks.insert(source);
                        let columns = self.sublink_columns(scope, source, sub)?;
                        if columns.len() != targets.len() {
                            return Err(Diagnostic::new(
                                "42601",
                                "number of columns does not match number of values",
                            )
                            .at(at)
                            .into());
                        }
                        columns
                            .iter()
                            .map(|c| {
                                InsertValue::Column(Typed {
                                    ty: c.ty,
                                    typmod: c.typmod,
                                    form: Form::Other,
                                    location: at,
                                    returns_set: false,
                                })
                            })
                            .collect()
                    } else {
                        return Err(Diagnostic::new(
                            "0A000",
                            "source for a multiple-column UPDATE item must be a sub-SELECT or ROW() expression",
                        )
                        .at(self.span(self.unparen(source)).start)
                        .into());
                    };
                    for (target, value) in targets.into_iter().zip(sources) {
                        let target = self.get(target);
                        values.push((
                            &target.column,
                            self.assignment_indirection(target.indirection.as_ref())?,
                            value,
                        ));
                    }
                }
                SetAssignment::Single(single) => {
                    let single = self.get(single);
                    let value = if let Expr::Default = self.get(&single.value) {
                        InsertValue::Default(self.span(&single.value).start)
                    } else {
                        InsertValue::Expr(&single.value, self.expr(scope, &single.value)?)
                    };
                    values.push((
                        &single.column,
                        self.assignment_indirection(single.indirection.as_ref())?,
                        value,
                    ));
                }
            }
        }
        let mut assigned: Vec<AssignedColumn> = Vec::new();
        for (column, parts, value) in values {
            let span = self.span(column);
            let name = self.fold(&self.source[span.clone()], span.start)?;
            let Some((attnum, ty, typmod)) = self.target_attnum(relation, &name, true) else {
                return Err(Diagnostic::new(
                    "42703",
                    format!("column \"{name}\" of relation \"{relname}\" does not exist"),
                )
                .at(span.start)
                .into());
            };
            if attnum <= 0 {
                return Err(Diagnostic::new(
                    "0A000",
                    format!("cannot assign to system column \"{name}\""),
                )
                .at(span.start)
                .into());
            }
            self.assign(scope, &value, &name, ty, typmod, &parts, span.start)?;
            assigned.push(AssignedColumn {
                attnum,
                all_default: matches!(value, InsertValue::Default(_)),
                partial: !parts.is_empty(),
            });
        }
        Ok(assigned)
    }

    /// `transformMergeStmt`, returning the RETURNING list.
    #[cfg(feature = "since-pg15")]
    fn merge(&mut self, handle: &'a MergeStmt<'a>) -> Result<Vec<TargetEntry>> {
        let stmt = self.get(handle);
        // Which kinds of WHEN clause are possible, and terminal ones.
        let mut terminal = [false; 3];
        let whens: Vec<&'a WhenClause<'a>> = self.refs(&stmt.when_clauses);
        for w in &whens {
            // gram.y groups WHEN NOT MATCHED BY SOURCE with WHEN MATCHED,
            // because its actions need a target row.
            let (kind, unconditional) = match self.get(*w) {
                WhenClause::Matched(m) => {
                    let m = self.get(m);
                    let kind = match self.get(&m.kind) {
                        MatchedKind::Matched => 0usize,
                        #[cfg(feature = "since-pg17")]
                        MatchedKind::NotMatchedBySource => 1,
                    };
                    (kind, m.and.is_none())
                }
                WhenClause::NotMatched(n) => (2usize, self.get(n).and.is_none()),
            };
            if terminal[kind] {
                return Err(Diagnostic::new(
                    "42601",
                    "unreachable WHEN clause specified after unconditional WHEN clause",
                )
                .into());
            }
            if unconditional {
                terminal[kind] = true;
            }
        }
        let mut scope = self.level_scope();
        let target = self.get(&stmt.target);
        let alias_name = match target.alias.as_ref().map(|a| self.get(a)) {
            None => None,
            Some(MergeTableAlias::WithAs(w)) => Some(self.col_id(&self.get(w).name)?.0),
            Some(MergeTableAlias::Bare(b)) => Some(self.relation_alias_name(b)?),
        };
        let (target_name, inh) = self.relation_expr(&target.relation);
        let rt_index = self.dml_target(
            &mut scope,
            target_name,
            alias_name,
            inh,
            false,
            DmlEvent::Merge,
        )?;
        let relation = scope.rtable[rt_index - 1]
            .relation()
            .expect("the target is a relation");
        let rel = &self.catalog()[relation];
        let relname = rel.name.to_string();
        // Before 17, MERGE takes no view and no table with rules.
        let before_17 = self.settings.target_version() < TargetVersion::Pg17;
        let detail = match rel.kind {
            RelationKind::MaterializedView => {
                Some("This operation is not supported for materialized views.")
            }
            RelationKind::ForeignTable => {
                Some("This operation is not supported for foreign tables.")
            }
            RelationKind::Sequence => Some("This operation is not supported for sequences."),
            RelationKind::View if before_17 => Some("This operation is not supported for views."),
            _ if before_17 && !rel.rules.is_empty() => {
                Some("MERGE is not supported for relations with rules.")
            }
            _ => None,
        };
        if let Some(detail) = detail {
            return Err(Diagnostic::new(
                "0A000",
                format!("cannot execute MERGE on relation \"{relname}\""),
            )
            .detail(detail)
            .into());
        }
        // The source, then the target, in the namespace.
        self.transform_from_items(&mut scope, &[&stmt.source])?;
        let source_index = scope.rtable.len();
        let target_name = scope.rtable[rt_index - 1].eref_name.clone();
        if scope.rtable[source_index - 1].eref_name == target_name {
            return Err(Diagnostic::new(
                "42712",
                format!("name \"{target_name}\" specified more than once"),
            )
            .detail("The name is used both as MERGE target table and data source.")
            .into());
        }
        scope.namespace.push(NamespaceItem::plain(rt_index));
        self.expr_kind = ExprKind::JoinOn;
        self.expr(&scope, &stmt.condition)?;
        // MERGE ... RETURNING is from 17.
        #[cfg(feature = "since-pg17")]
        let (returning, has_returning) = (
            self.returning(
                &scope,
                rt_index,
                stmt.returning.as_deref(),
                ExprKind::MergeReturning,
            )?,
            stmt.returning.is_some(),
        );
        #[cfg(not(feature = "since-pg17"))]
        let (returning, has_returning) = (Vec::new(), false);
        // Each WHEN clause sees the target, the source, or both.
        let mut sets: Vec<AssignedSet<'a>> = Vec::new();
        let mut kinds: Vec<MergeKind> = Vec::new();
        for w in whens {
            let kind = match self.get(w) {
                WhenClause::Matched(m) => match self.get(&self.get(m).action) {
                    MatchedAction::Update(_) => MergeKind::Update,
                    MatchedAction::Delete => MergeKind::Delete,
                    MatchedAction::DoNothing => MergeKind::Nothing,
                },
                WhenClause::NotMatched(n) => match self.get(&self.get(n).action) {
                    NotMatchedAction::Insert(_) => MergeKind::Insert,
                    NotMatchedAction::DoNothing => MergeKind::Nothing,
                },
            };
            if kind == MergeKind::Nothing {
                self.relations.queries.reads_target();
            }
            kinds.push(kind);
            let (target_visible, source_visible, condition, action) = match self.get(w) {
                WhenClause::Matched(m) => {
                    let m = self.get(m);
                    // WHEN NOT MATCHED BY SOURCE sees the target only.
                    #[cfg(feature = "since-pg17")]
                    let by_source = matches!(self.get(&m.kind), MatchedKind::NotMatchedBySource);
                    #[cfg(not(feature = "since-pg17"))]
                    let by_source = false;
                    let action = match self.get(&m.action) {
                        MatchedAction::Update(u) => MergeAction::Update(u),
                        MatchedAction::Delete | MatchedAction::DoNothing => MergeAction::None,
                    };
                    (true, !by_source, m.and.as_ref(), action)
                }
                WhenClause::NotMatched(n) => {
                    let n = self.get(n);
                    let action = match self.get(&n.action) {
                        NotMatchedAction::Insert(i) => MergeAction::Insert(i),
                        NotMatchedAction::DoNothing => MergeAction::None,
                    };
                    (false, true, n.and.as_ref(), action)
                }
            };
            // setNamespaceVisibilityForRTE on the target and the source.
            for item in &mut scope.namespace {
                let visible = if item.rt_index == rt_index {
                    target_visible
                } else if item.rt_index == source_index {
                    source_visible
                } else {
                    continue;
                };
                item.rel_visible = visible;
                item.cols_visible = visible;
            }
            if let Some(c) = condition {
                let expr = &self.get(c).condition;
                self.expr_kind = ExprKind::MergeWhen;
                let t = self.expr(&scope, expr)?;
                let (_, steps) = self.coercer().coerce_to_boolean(&t, "WHEN")?;
                self.record_coercions(expr, steps);
            }
            match action {
                MergeAction::None => {}
                MergeAction::Update(u) => {
                    let assignments = self.refs(&self.get(u).assignments);
                    let assigned =
                        self.set_assignments(&scope, relation, &relname, &assignments)?;
                    sets.push(AssignedSet {
                        assigned,
                        override_kind: None,
                        insert: false,
                    });
                }
                MergeAction::Insert(i) => {
                    // `INSERT DEFAULT VALUES` takes no column list, no
                    // OVERRIDING and no values.
                    let (columns, overriding, values) = match self.get(i) {
                        InsertAction::Default => (None, None, None),
                        InsertAction::Values(v) => {
                            let v = self.get(v);
                            (v.columns.as_ref(), v.overriding.as_ref(), Some(&v.values))
                        }
                    };
                    let override_kind = overriding.as_ref().map(|o| self.get(&self.get(*o).which));
                    // checkInsertTargets
                    let mut icolumns: Vec<InsertColumn<'a>> = Vec::new();
                    let mut attnums: Vec<i16> = Vec::new();
                    let cols_given = columns.is_some();
                    match columns {
                        Some(c) => {
                            // checkInsertTargets, as for a plain INSERT: a
                            // column written whole once, or in parts any
                            // number of times.
                            let mut wholecols = std::collections::HashSet::new();
                            let mut partialcols = std::collections::HashSet::new();
                            for item in self.list(&self.get(c).0) {
                                let it = self.get(item);
                                let (name, loc) = self.col_id(&it.name)?;
                                let parts = self.assignment_indirection(it.indirection.as_ref())?;
                                let Some((attnum, ty, typmod)) =
                                    self.target_attnum(relation, &name, false)
                                else {
                                    return Err(Diagnostic::new(
                                        "42703",
                                        format!("column \"{name}\" of relation \"{relname}\" does not exist"),
                                    )
                                    .at(loc)
                                    .into());
                                };
                                let duplicate = if parts.is_empty() {
                                    !wholecols.insert(attnum) || partialcols.contains(&attnum)
                                } else {
                                    partialcols.insert(attnum);
                                    wholecols.contains(&attnum)
                                };
                                if duplicate {
                                    return Err(Diagnostic::new(
                                        "42701",
                                        format!("column \"{name}\" specified more than once"),
                                    )
                                    .at(loc)
                                    .into());
                                }
                                icolumns.push((name, ty, typmod, loc, parts));
                                attnums.push(attnum);
                            }
                        }
                        None => {
                            let rel = &self.catalog()[relation];
                            let mut cols: Vec<_> = rel.columns.iter().collect();
                            cols.sort_by_key(|c| c.position);
                            for c in cols {
                                icolumns.push((
                                    c.name.to_string(),
                                    c.ty,
                                    c.typmod.0,
                                    NO_LOCATION,
                                    Vec::new(),
                                ));
                                attnums.push(c.position);
                            }
                        }
                    }
                    let mut vals: Vec<InsertValue<'a>> = Vec::new();
                    if let Some(values) = values {
                        // gram.y's `merge_values_clause` is one row.
                        self.expr_kind = ExprKind::ValuesSingle;
                        for e in self.refs(&self.get(values).values) {
                            if let Expr::Default = self.get(e) {
                                vals.push(InsertValue::Default(self.span(&e).start));
                            } else {
                                let t = self.expr(&scope, e)?;
                                vals.push(InsertValue::Expr(e, t));
                            }
                        }
                    }
                    if vals.len() > icolumns.len() {
                        return Err(Diagnostic::new(
                            "42601",
                            "INSERT has more expressions than target columns",
                        )
                        .at(vals[icolumns.len()].location())
                        .into());
                    }
                    if cols_given && vals.len() < icolumns.len() {
                        return Err(Diagnostic::new(
                            "42601",
                            "INSERT has more target columns than expressions",
                        )
                        .at(icolumns[vals.len()].3)
                        .into());
                    }
                    for (v, col) in vals.iter().zip(&icolumns) {
                        self.assign(&scope, v, &col.0, col.1, col.2, &col.4, col.3)?;
                    }
                    let assigned: Vec<AssignedColumn> = attnums
                        .iter()
                        .take(vals.len())
                        .enumerate()
                        .map(|(j, &attnum)| AssignedColumn {
                            attnum,
                            all_default: matches!(vals[j], InsertValue::Default(_)),
                            partial: !icolumns[j].4.is_empty(),
                        })
                        .collect();
                    sets.push(AssignedSet {
                        assigned,
                        override_kind,
                        insert: true,
                    });
                }
            }
        }
        self.rewrite_target(
            relation,
            DmlEvent::Merge,
            sets,
            has_returning,
            false,
            &kinds,
        )?;
        Ok(returning)
    }

    /// `transformDeleteStmt`, returning the RETURNING list.
    fn delete(&mut self, handle: &'a DeleteStmt<'a>) -> Result<Vec<TargetEntry>> {
        let stmt = self.get(handle);
        let mut scope = self.level_scope();
        let alias = match stmt.alias.as_ref().map(|a| self.get(a)) {
            None => None,
            Some(DeleteTableAlias::WithAs(w)) => Some(self.col_id(&self.get(w).name)?.0),
            Some(DeleteTableAlias::Bare(b)) => Some(self.relation_alias_name(b)?),
        };
        let (table_name, inh) = self.relation_expr(&stmt.relation);
        let rt_index =
            self.dml_target(&mut scope, table_name, alias, inh, true, DmlEvent::Delete)?;
        let relation = scope.rtable[rt_index - 1]
            .relation()
            .expect("the target is a relation");
        scope.namespace[0].lateral_only = true;
        scope.namespace[0].lateral_ok = false;
        if let Some(ref using) = stmt.using_clause {
            let tables = self.refs(&self.get(using).tables);
            self.transform_from_items(&mut scope, &tables)?;
        }
        scope.namespace[0].lateral_only = false;
        scope.namespace[0].lateral_ok = true;
        self.where_or_current_clause(&scope, relation, stmt.where_clause.as_deref())?;
        let returning = self.returning(
            &scope,
            rt_index,
            stmt.returning.as_deref(),
            ExprKind::Returning,
        )?;
        self.rewrite_target(
            relation,
            DmlEvent::Delete,
            Vec::new(),
            stmt.returning.is_some(),
            false,
            &[],
        )?;
        Ok(returning)
    }

    /// `transformExplainStmt` plus `ExplainResultDesc`.
    fn explain(&mut self, handle: &'a ExplainStmt<'a>) -> Result<()> {
        let stmt = self.get(handle);
        let (options, statement) = match self.get(&stmt.input) {
            ExplainInput::WithOptions(o) => {
                let o = self.get(o);
                (Some(&o.options), &o.statement)
            }
            ExplainInput::WithKeywords(k) => (None, &self.get(k).statement),
            ExplainInput::Statement(s) => (None, s),
        };
        let mut result_type = self.types().builtin(Builtin::Text);
        if let Some(opts) = options {
            for opt in self.list(&self.get(opts).options) {
                let opt = self.get(opt);
                let is_format = match self.get(&opt.name) {
                    UtilityOptionName::Text(t) => self.text(t).eq_ignore_ascii_case("format"),
                    UtilityOptionName::Unicode(_) => false,
                    // `FORMAT` before `JSON` is the merged kind `FORMAT_LA`.
                    #[cfg(feature = "since-pg16")]
                    UtilityOptionName::Format => true,
                };
                if !is_format {
                    continue;
                }
                let value = match opt.value.as_ref().map(|v| self.get(v)) {
                    Some(ExplainOptValue::Ident(c)) => self.non_reserved_word(c)?,
                    Some(ExplainOptValue::String(t)) => self.sconst(t).0,
                    _ => String::new(),
                };
                result_type = match value.as_str() {
                    "xml" => self.types().builtin(Builtin::Xml),
                    "json" => self.types().builtin(Builtin::Json),
                    _ => self.types().builtin(Builtin::Text),
                };
            }
        }
        match self.get(statement) {
            ExplainableStmt::Query(b) => {
                self.allow_into = true;
                self.query_body(b, None, None, Vec::new())?;
                self.allow_into = false;
            }
            ExplainableStmt::Insert(i) => {
                self.insert(i)?;
            }
            ExplainableStmt::Update(u) => {
                self.update(u)?;
            }
            ExplainableStmt::Delete(d) => {
                self.delete(d)?;
            }
            #[cfg(feature = "since-pg15")]
            ExplainableStmt::Merge(m) => {
                self.merge(m)?;
            }
            ExplainableStmt::With(w) => {
                self.with_statement(w)?;
            }
            // EXPLAIN EXECUTE looks the name up only when it runs.
            ExplainableStmt::Execute(_) => {}
            ExplainableStmt::Declare(d) => {
                self.declare(d)?;
            }
            ExplainableStmt::CreateTable(t) => {
                self.create_table_as(&self.get(&self.get(t).body).source)?;
            }
            ExplainableStmt::CreateMaterializedView(m) => {
                self.create_matview(m)?;
            }
            ExplainableStmt::Refresh(_) => return Err(unsupported("REFRESH", None)),
        }
        // EXPLAIN runs nothing, so a DECLARE inside it opens no cursor.
        self.analysis.session_effect = None;
        self.analysis.result = ResultDescriptor {
            columns: vec![ResultColumn {
                name: "QUERY PLAN".to_owned(),
                ty: result_type,
                typmod: -1,
                origin: None,
            }],
            params: self.finish_params()?,
        };
        Ok(())
    }

    /// A Utility Statement: parse analysis leaves it as it is, and a
    /// Describe message answers with no columns.
    fn utility(&mut self) -> Result<()> {
        self.analysis.utility = true;
        self.analysis.result = ResultDescriptor {
            columns: Vec::new(),
            params: self.finish_params()?,
        };
        Ok(())
    }

    /// `check_variable_parameters`.
    fn finish_params(&self) -> Result<Vec<TypeRef>> {
        let params = self.coercer().params.borrow();
        let mut out = Vec::with_capacity(params.len());
        for (i, p) in params.iter().enumerate() {
            match p {
                Some(t) if !self.types().is_unknown(*t) => out.push(*t),
                _ => {
                    return Err(Diagnostic::new(
                        "42P18",
                        format!("could not determine data type of parameter ${}", i + 1),
                    )
                    .into());
                }
            }
        }
        Ok(out)
    }

    /// `transformSelectStmt` for one plain SELECT. Returns the target list.
    fn select(
        &mut self,
        handle: &'a SelectStmt<'a>,
        order_by: Option<&'a OrderByClause<'a>>,
        limit_offset: Option<&'a LimitOffsetClause<'a>>,
        locking: &[&'a ForUpdateClause<'a>],
    ) -> Result<Vec<TargetEntry>> {
        let stmt = self.get(handle);
        let mut scope = self.level_scope();
        self.windows.clear();
        self.has_window_funcs = false;
        self.has_target_srfs = false;
        self.grouping_calls.clear();
        self.window_locations.clear();
        if let Some(w) = &stmt.window {
            for def in self.list(&self.get(w).defs) {
                let from = self.span(def).start;
                let def = self.get(def);
                let (name, _) = self.col_id(&def.name)?;
                let mut wd = self.window_spec(&def.spec, from)?;
                wd.name = Some(name);
                self.windows.push(wd);
            }
        }
        let mut distinct = false;
        let mut distinct_on: Option<Vec<&'a Expr<'a>>> = None;
        let (items, from) = match &stmt.head {
            None => (None, None),
            Some(head) => match self.get(head) {
                SelectHead::DistinctOn(d) => {
                    let d = self.get(d);
                    distinct_on = Some(self.refs(&self.get(&d.qualifier).exprs));
                    let list = self.get(&d.targets);
                    if let Some(into) = &list.into {
                        self.select_into(into)?;
                    }
                    (Some(&list.items), self.opt(&list.from_clause))
                }
                SelectHead::Distinct(d) => {
                    distinct = true;
                    let list = self.get(&self.get(d).targets);
                    if let Some(into) = &list.into {
                        self.select_into(into)?;
                    }
                    (Some(&list.items), self.opt(&list.from_clause))
                }
                SelectHead::All(a) => match &self.get(a).targets {
                    None => (None, None),
                    Some(targets) => match self.get(targets) {
                        SelectTargets::Items(list) => {
                            let list = self.get(list);
                            if let Some(into) = &list.into {
                                self.select_into(into)?;
                            }
                            (Some(&list.items), self.opt(&list.from_clause))
                        }
                        SelectTargets::Empty(from) => (None, Some(self.get(from))),
                        SelectTargets::Into(i) => {
                            let i = self.get(i);
                            self.select_into(&i.into)?;
                            (None, self.opt(&i.from_clause))
                        }
                    },
                },
                SelectHead::Plain(targets) => match self.get(targets) {
                    SelectTargets::Items(list) => {
                        let list = self.get(list);
                        if let Some(into) = &list.into {
                            self.select_into(into)?;
                        }
                        (Some(&list.items), self.opt(&list.from_clause))
                    }
                    SelectTargets::Empty(from) => (None, Some(self.get(from))),
                    SelectTargets::Into(i) => {
                        let i = self.get(i);
                        self.select_into(&i.into)?;
                        (None, self.opt(&i.from_clause))
                    }
                },
            },
        };
        if let Some(from) = from {
            self.transform_from_clause(&mut scope, from)?;
        }
        let mut target_list = Vec::new();
        let mut target_exprs: Vec<Option<&'a Expr<'a>>> = Vec::new();
        self.expr_kind = ExprKind::SelectTarget;
        if let Some(items) = items {
            for item in self.list(items) {
                let before = target_list.len();
                self.target_item(&scope, item, &mut target_list)?;
                let expr = match self.get(item) {
                    SelectItem::Expr(e) if target_list.len() == before + 1 => {
                        Some(&self.get(e).expr)
                    }
                    _ => None,
                };
                target_exprs.resize(before, None);
                target_exprs.push(expr);
                target_exprs.resize(target_list.len(), None);
            }
        }
        // markTargetListOrigins happened as entries were made.
        self.where_clause(&scope, stmt.where_clause.as_deref())?;
        // HAVING, then the sort and group clauses, as transformSelectStmt orders them.
        let has_distinct = distinct || distinct_on.is_some();
        let mut having_expr = None;
        if let Some(having) = &stmt.having {
            let expr = &self.get(having).condition;
            self.expr_kind = ExprKind::Having;
            let typed = self.expr(&scope, expr)?;
            let (_, steps) = self.coercer().coerce_to_boolean(&typed, "HAVING")?;
            self.record_coercions(expr, steps);
            having_expr = Some(expr);
        }
        let sort_refs = self.sort_clause(&scope, order_by, &mut target_list, &mut target_exprs)?;
        // transformGroupClause, with grouping sets expanded as
        // expand_grouping_sets does.
        let has_group_by = stmt.group_by.is_some();
        let mut grouping = Grouping::default();
        if let Some(group_by) = &stmt.group_by {
            let clause = self.get(group_by);
            let _ = clause
                .modifier
                .as_ref()
                .map(|m| matches!(self.get(m), GroupByModifier::Distinct));
            self.expr_kind = ExprKind::GroupBy;
            let items = self.refs(&clause.items);
            let mut sets: Vec<Vec<usize>> = vec![Vec::new()];
            let mut numsets: f64 = 1.0;
            let mut has_sets = false;
            for item in items {
                let expanded = match self.get(item) {
                    GroupByItem::Expr(e) => {
                        let refs = self.group_element(
                            &scope,
                            e,
                            &mut target_list,
                            &mut target_exprs,
                            &mut grouping,
                        )?;
                        vec![refs]
                    }
                    _ => {
                        has_sets = true;
                        self.grouping_set(
                            &scope,
                            item,
                            &mut target_list,
                            &mut target_exprs,
                            &mut grouping,
                        )?
                    }
                };
                numsets *= expanded.len() as f64;
                if numsets <= 4096.0 {
                    sets = cross_union(&sets, &expanded);
                }
            }
            if numsets > 4096.0 {
                return Err(Diagnostic::new(
                    "54001",
                    "too many grouping sets present (maximum 4096)",
                )
                .into());
            }
            if has_sets {
                grouping.sets = Some(sets);
            }
        }
        let group_entries: Vec<GroupEntry<'a>> = grouping.entries.clone();
        let common_entries: Vec<GroupEntry<'a>> = grouping.common();
        // transformDistinctOnClause.
        if let Some(exprs) = distinct_on {
            self.expr_kind = ExprKind::DistinctOn;
            let mut refs: Vec<usize> = Vec::new();
            for &expr in &exprs {
                let index = self.find_targetlist_entry_sql92(
                    &scope,
                    expr,
                    &mut target_list,
                    &mut target_exprs,
                    ExprKind::DistinctOn,
                )?;
                refs.push(index);
            }
            // ORDER BY items that are DISTINCT ON items lead the result;
            // once one is skipped no more may follow.
            let mut result: Vec<usize> = Vec::new();
            let mut skipped = false;
            for &sort in &sort_refs {
                if let Some(pos) = refs.iter().position(|&r| r == sort) {
                    if skipped {
                        return Err(Diagnostic::new(
                            "42P10",
                            "SELECT DISTINCT ON expressions must match initial ORDER BY expressions",
                        )
                        .at(self.span(exprs[pos]).start)
                        .into());
                    }
                    if !result.contains(&sort) {
                        result.push(sort);
                    }
                } else {
                    skipped = true;
                }
            }
            for (pos, &index) in refs.iter().enumerate() {
                if result.contains(&index) {
                    continue;
                }
                if skipped {
                    return Err(Diagnostic::new(
                        "42P10",
                        "SELECT DISTINCT ON expressions must match initial ORDER BY expressions",
                    )
                    .at(self.span(exprs[pos]).start)
                    .into());
                }
                // addTargetToGroupList
                let entry = &mut target_list[index];
                if self.types().is_unknown(entry.ty) {
                    entry.ty = self.types().builtin(Builtin::Text);
                    entry.typmod = -1;
                }
                let ty = entry.ty;
                if self.types().equality_operator(ty).is_none() {
                    return Err(Diagnostic::new(
                        "42883",
                        format!(
                            "could not identify an equality operator for type {}",
                            self.types().format(ty)
                        ),
                    )
                    .at(self.span(exprs[pos]).start)
                    .into());
                }
                result.push(index);
            }
            self.extra_sortgroup_refs.extend(result.iter().copied());
        }
        // transformDistinctClause.
        if distinct {
            for &index in &sort_refs {
                if target_list[index].junk {
                    let location = target_exprs[index].map_or(0, |e| self.span(e).start);
                    return Err(Diagnostic::new(
                        "42P10",
                        "for SELECT DISTINCT, ORDER BY expressions must appear in select list",
                    )
                    .at(location)
                    .into());
                }
            }
            let mut any = false;
            for (index, entry) in target_list.iter_mut().enumerate() {
                if entry.junk {
                    continue;
                }
                any = true;
                if self.types().is_unknown(entry.ty) {
                    entry.ty = self.types().builtin(Builtin::Text);
                    entry.typmod = -1;
                }
                let ty = entry.ty;
                if self.types().equality_operator(ty).is_none() {
                    let location = target_exprs[index].map_or(0, |e| self.span(e).start);
                    return Err(Diagnostic::new(
                        "42883",
                        format!(
                            "could not identify an equality operator for type {}",
                            self.types().format(ty)
                        ),
                    )
                    .at(location)
                    .into());
                }
            }
            if !any {
                return Err(Diagnostic::new(
                    "42601",
                    "SELECT DISTINCT must have at least one column",
                )
                .into());
            }
        }
        self.limit_clause(&scope, limit_offset)?;
        // transformWindowDefinitions
        self.window_definitions(&scope, &mut target_list, &mut target_exprs)?;
        // Per spec, aggregates can't appear in a recursive term.
        if self.has_aggs
            && scope.rtable.iter().any(|rte| {
                matches!(
                    rte.kind,
                    RteKind::Cte {
                        self_reference: true,
                        ..
                    }
                )
            })
        {
            return Err(Diagnostic::new(
                "42P19",
                "aggregate functions are not allowed in a recursive query's recursive term",
            )
            .at(self
                .agg_locations
                .iter()
                .copied()
                .min()
                .unwrap_or(NO_LOCATION))
            .into());
        }
        // parseCheckAggregates, including references to this level from
        // subqueries in the target list and HAVING.
        let level = self.level();
        let outer_refs: Vec<OuterRef> = self
            .outer_vars
            .iter()
            .filter(|r| r.level == level)
            .copied()
            .collect();
        self.outer_vars.retain(|r| r.level != level);
        if self.has_aggs || has_group_by || having_expr.is_some() {
            // finalize_grouping_exprs: every GROUPING argument is a
            // grouping expression of this level.
            let have_non_var = group_entries
                .iter()
                .any(|g| matches!(g, GroupEntry::Expr(_)));
            let not_grouping = |at: usize| {
                Diagnostic::new(
                    "42803",
                    "arguments to GROUPING must be grouping expressions of the associated query level",
                )
                .at(at)
            };
            for (_, args) in std::mem::take(&mut self.grouping_calls) {
                for arg in args {
                    let grouped = if let Some(var) = self.analysis.vars.get(arg) {
                        self.grouped_var(&scope, *var, &group_entries)
                    } else {
                        have_non_var
                            && group_entries.iter().any(
                                |g| matches!(g, GroupEntry::Expr(ge) if self.expr_equal(ge.to_owned(), arg)),
                            )
                    };
                    if !grouped {
                        return Err(not_grouping(self.span(arg).start).into());
                    }
                }
            }
            // The GROUPING calls of subqueries that belong to this level:
            // only a plain column can match from there.
            let outer_groupings: Vec<OuterGrouping<'a>> = self
                .outer_grouping_calls
                .iter()
                .filter(|g| g.level == level)
                .cloned()
                .collect();
            self.outer_grouping_calls.retain(|g| g.level != level);
            for grouping in outer_groupings {
                for (arg, var) in grouping.args {
                    let grouped = var.is_some_and(|v| self.grouped_var(&scope, v, &group_entries))
                        || self.settings.target_version() >= TargetVersion::Pg19
                            && group_entries.iter().any(|g| {
                                matches!(g, GroupEntry::Expr(e)
                                    if self.expr_equal_below(e, arg, grouping.levelsup))
                            });
                    if !grouped {
                        return Err(not_grouping(self.span(arg).start).into());
                    }
                }
            }
            let mut checked: Vec<&'a Expr<'a>> = target_exprs.iter().flatten().copied().collect();
            checked.extend(having_expr.as_ref().map(|e| self.get(*e)));
            // The walker does not enter these, so a subquery inside one of
            // them can refer to an ungrouped column.
            let mut accepted: Vec<std::ops::Range<usize>> = Vec::new();
            let checked = checked.into_iter().try_for_each(|expr| {
                self.check_ungrouped(
                    &scope,
                    expr,
                    &group_entries,
                    &common_entries,
                    false,
                    &mut accepted,
                )
            });
            // The walker enters a subquery where it is, so its error comes
            // first when the subquery does.
            let end = match &checked {
                Err(AnalyzeError::Diagnostic(d)) => d.location,
                _ => None,
            }
            .unwrap_or(usize::MAX);
            for r in outer_refs {
                if r.location > end
                    || accepted.iter().any(|span| span.contains(&r.location))
                    || self.in_outer_grouping_expr(r, &group_entries)
                {
                    continue;
                }
                if matches!(
                    r.kind,
                    ExprKind::SelectTarget
                        | ExprKind::OrderBy
                        | ExprKind::DistinctOn
                        | ExprKind::GroupBy
                        | ExprKind::Having
                ) {
                    self.check_ungrouped_var(
                        &scope,
                        r.var,
                        &group_entries,
                        &common_entries,
                        r.location,
                        UngroupedPlace::Subquery,
                    )?;
                }
            }
            checked?;
        }
        // CheckSelectLocking, for this level's own clause and for one
        // pushed down from above.
        let own = if has_distinct {
            Some("DISTINCT clause")
        } else if has_group_by {
            Some("GROUP BY clause")
        } else if having_expr.is_some() {
            Some("HAVING clause")
        } else if self.has_aggs {
            Some("aggregate functions")
        } else if self.has_window_funcs {
            Some("window functions")
        } else if self.has_target_srfs {
            Some("set-returning functions in the target list")
        } else {
            None
        };
        for &l in locking {
            self.locking_clause(&scope, l, own)?;
        }
        self.lock_refusal = own.or_else(|| Self::pushed_down_refusal(&scope));
        // resolveTargetListUnknowns
        if self.resolve_unknowns {
            let text = self.types().builtin(Builtin::Text);
            for (index, entry) in target_list.iter_mut().enumerate() {
                if self.types().is_unknown(entry.ty) {
                    entry.ty = text;
                    entry.typmod = -1;
                    // coerce_type of a parameter of unknown type calls
                    // variable_coerce_param_hook, which gives the parameter
                    // the type: `SELECT $1` describes $1 as text.
                    if let Some(Expr::PositionalParam(param)) = target_exprs
                        .get(index)
                        .copied()
                        .flatten()
                        .map(|e| self.get(e))
                        && self.get(param).indirection.is_none()
                        && let Ok(number) = self
                            .text(&self.get(param).param)
                            .trim_start_matches('$')
                            .parse::<usize>()
                        && number > 0
                    {
                        let mut params = self.coercer().params.borrow_mut();
                        if let Some(slot) = params.get_mut(number - 1)
                            && slot.is_none_or(|ty| self.types().is_unknown(ty))
                        {
                            *slot = Some(text);
                        }
                    }
                }
            }
        }
        // assign_query_collations: DISTINCT makes every output column a
        // group key.
        let mut sortgroup: Vec<usize> = sort_refs.clone();
        sortgroup.extend(grouping.refs.iter().copied());
        sortgroup.extend(std::mem::take(&mut self.extra_sortgroup_refs));
        if distinct {
            sortgroup.extend(
                target_list
                    .iter()
                    .enumerate()
                    .filter(|(_, t)| !t.junk)
                    .map(|(i, _)| i),
            );
        }
        self.assign_query_collations(&scope, &mut target_list, &target_exprs, &sortgroup)?;
        self.last_target_exprs = target_exprs;
        self.analysis
            .range_tables
            .insert(handle, scope.rtable.clone());
        Ok(target_list)
    }

    /// `transformLimitClause`: the count is coerced to bigint and must not
    /// reference a column.
    fn limit_expr(&mut self, scope: &Scope, expr: &'a Expr<'a>, construct: &str) -> Result<()> {
        let typed = self.expr(scope, expr)?;
        if typed.returns_set {
            // check_srf_call_placement for EXPR_KIND_LIMIT / OFFSET.
            return Err(Diagnostic::new(
                "0A000",
                format!("set-returning functions are not allowed in {construct}"),
            )
            .at(typed.location)
            .into());
        }
        let int8 = self.types().builtin(Builtin::Int8);
        if typed.ty != int8 {
            match self.coercer().coerce_to_target_type(
                &typed,
                int8,
                -1,
                CoercionContext::Assignment,
            )? {
                Some((_, steps)) => self.record_coercions(expr, steps),
                None => {
                    return Err(Diagnostic::new(
                        "42804",
                        format!(
                            "argument of {construct} must be type {}, not type {}",
                            "bigint",
                            self.types().format(typed.ty)
                        ),
                    )
                    .at(typed.location)
                    .label_span(self.span(expr), self.has_type(typed.ty), true)
                    .explained(
                        crate::Explanation::default()
                            .with_note(format!("{construct} needs a `bigint` value")),
                    )
                    .into());
                }
            }
        }
        if typed.returns_set {
            return Err(Diagnostic::new(
                "42804",
                format!("argument of {construct} must not return a set"),
            )
            .at(typed.location)
            .into());
        }
        if let Some(at) = self.locate_var(expr) {
            return Err(Diagnostic::new(
                "42P10",
                format!("argument of {construct} must not contain variables"),
            )
            .at(at)
            .into());
        }
        Ok(())
    }

    /// `contain_vars_of_level(expr, 0)`: whether the expression holds a column
    /// of this query level, written directly or as an outer reference inside a
    /// subquery.
    fn contains_var(&self, expr: &'a Expr<'a>) -> bool {
        self.locate_var(expr).is_some()
    }

    /// `locate_var_of_level(expr, 0)`: the first column of this query level
    /// inside the expression.
    fn locate_var(&self, expr: &'a Expr<'a>) -> Option<usize> {
        self.locate_var_of_level(&[expr], self.level(), 0)
    }

    /// `findTargetlistEntrySQL92`: a bare name matches an output column
    /// name, an integer is an ordinal, anything else is an expression that
    /// becomes a resjunk entry unless one already equals it.
    fn find_targetlist_entry_sql92(
        &mut self,
        scope: &Scope,
        expr: &'a Expr<'a>,
        target_list: &mut Vec<TargetEntry>,
        target_exprs: &mut Vec<Option<&'a Expr<'a>>>,
        kind: ExprKind,
    ) -> Result<usize> {
        let index =
            self.find_targetlist_entry_sql92_inner(scope, expr, target_list, target_exprs, kind)?;
        // checkTargetlistEntrySQL92: a GROUP BY item that names an output
        // column may not hold an aggregate or a window function.
        if kind == ExprKind::GroupBy
            && let Some(e) = target_exprs.get(index).copied().flatten()
        {
            let span = self.span(e);
            if let Some(&at) = self
                .agg_locations
                .iter()
                .find(|&&l| l >= span.start && l < span.end)
            {
                return Err(Diagnostic::new(
                    "42803",
                    "aggregate functions are not allowed in GROUP BY",
                )
                .at(at)
                .into());
            }
            if let Some(&at) = self
                .window_locations
                .iter()
                .find(|&&l| l >= span.start && l < span.end)
            {
                return Err(Diagnostic::new(
                    "42P20",
                    "window functions are not allowed in GROUP BY",
                )
                .at(at)
                .into());
            }
        }
        Ok(index)
    }

    fn find_targetlist_entry_sql92_inner(
        &mut self,
        scope: &Scope,
        expr: &'a Expr<'a>,
        target_list: &mut Vec<TargetEntry>,
        target_exprs: &mut Vec<Option<&'a Expr<'a>>>,
        kind: ExprKind,
    ) -> Result<usize> {
        let construct = kind.name();
        let location = self.span(expr).start;
        if let Expr::ColumnRef(c) = self.get(expr) {
            let c = self.get(c);
            if c.indirection.is_none() {
                let (name, _) = self.col_id(&c.name)?;
                // In GROUP BY a name that is a column of the FROM clause is
                // not matched against output names.
                let is_column = kind == ExprKind::GroupBy
                    && self
                        .relations
                        .col_name_to_var(scope, &self.outer, &name, location)?
                        .is_some();
                let mut found: Option<usize> = None;
                let _ = is_column;
                for (i, entry) in target_list.iter().enumerate() {
                    if !is_column && !entry.junk && entry.name == name {
                        if let Some(first) = found {
                            // Two output columns with the name: ambiguous
                            // unless their expressions are equal.
                            let same = match (target_exprs[first], target_exprs[i]) {
                                (Some(a), Some(b)) => self.expr_equal(a, b),
                                _ => false,
                            };
                            if !same {
                                return Err(Diagnostic::new(
                                    "42702",
                                    format!("{construct} \"{name}\" is ambiguous"),
                                )
                                .at(location)
                                .into());
                            }
                            continue;
                        }
                        found = Some(i);
                    }
                }
                if let Some(i) = found {
                    return Ok(i);
                }
            }
        }
        if let Expr::IntegerLit(t) = self.get(expr) {
            let text = self.text(t);
            let Some(position) = crate::consts::integer_value(text) else {
                return Err(unsupported("ordinal", Some(location..location)));
            };
            let mut n = 0;
            for (i, entry) in target_list.iter().enumerate() {
                if !entry.junk {
                    n += 1;
                    if n == position {
                        return Ok(i);
                    }
                }
            }
            return Err(Diagnostic::new(
                "42P10",
                format!("{construct} position {position} is not in select list"),
            )
            .at(location)
            .into());
        }
        if let Expr::NumericLit(_) = self.get(expr) {
            return Err(
                Diagnostic::new("42601", format!("non-integer constant in {construct}"))
                    .at(location)
                    .into(),
            );
        }
        self.find_targetlist_entry_sql99(scope, expr, target_list, target_exprs)
    }

    /// The `Var` an expression is, looking through parentheses, when it is
    /// a bare column reference.
    fn plain_var(&self, expr: &'a Expr<'a>) -> Option<crate::relation::Var> {
        if let Some(v) = self.analysis.vars.get(expr) {
            return Some(*v);
        }
        if let Expr::Parenthesized(p) = self.get(expr) {
            let p = self.get(p);
            if p.indirection.is_none() {
                return self.plain_var(&p.expr);
            }
        }
        None
    }

    /// `equal()` over two analysed expressions: the same resolution and the
    /// same structure. Parentheses are transparent, as `gram.y` keeps no
    /// node for them.
    fn expr_equal(&self, a: &'a Expr<'a>, b: &'a Expr<'a>) -> bool {
        self.expr_equal_below(a, b, 0)
    }

    /// [`Self::expr_equal`] when `b` is in a subquery `levels` below `a`:
    /// each column that `b` names is the one that `a` names from there.
    fn expr_equal_below(&self, a: &'a Expr<'a>, b: &'a Expr<'a>, levels: usize) -> bool {
        let a = self.unparen(a);
        let b = self.unparen(b);
        if std::ptr::eq(a, b) {
            return true;
        }
        match (self.get(a), self.get(b)) {
            (Expr::ColumnRef(_) | Expr::QualRef(_), Expr::ColumnRef(_) | Expr::QualRef(_)) => {
                let same_var = match (self.analysis.vars.get(a), self.analysis.vars.get(b)) {
                    (Some(x), Some(y)) => {
                        Var {
                            levelsup: x.levelsup + levels,
                            ..*x
                        } == *y
                    }
                    _ => false,
                };
                // A subscripted or field-selected reference is compared as
                // written.
                let indirect = |w: &Self, h: &'a Expr<'a>| match w.get(h) {
                    Expr::ColumnRef(c) => w.get(c).indirection.is_some(),
                    Expr::QualRef(q) => w.qref_indirect(q),
                    _ => false,
                };
                match (indirect(self, a), indirect(self, b)) {
                    (false, false) => same_var,
                    (true, true) => {
                        same_var
                            && self.source[self.span(a)].trim() == self.source[self.span(b)].trim()
                    }
                    _ => false,
                }
            }
            (Expr::IntegerLit(x), Expr::IntegerLit(y)) => self.text(x) == self.text(y),
            (Expr::NumericLit(x), Expr::NumericLit(y)) => self.text(x) == self.text(y),
            (Expr::StringLit(x), Expr::StringLit(y)) => {
                self.source[self.span(x)] == self.source[self.span(y)]
            }
            (Expr::BoolTrue, Expr::BoolTrue)
            | (Expr::BoolFalse, Expr::BoolFalse)
            | (Expr::Null, Expr::Null) => true,
            (Expr::Func(_), Expr::Func(_)) => {
                let same_function = match (
                    self.analysis.functions.get(a),
                    self.analysis.functions.get(b),
                ) {
                    (Some(x), Some(y)) => x.function == y.function,
                    _ => false,
                };
                same_function && self.children_equal(a, b, levels)
            }
            _ => {
                let same_variant =
                    std::mem::discriminant(self.get(a)) == std::mem::discriminant(self.get(b));
                let same_operator = match (
                    self.analysis.operators.get(a),
                    self.analysis.operators.get(b),
                ) {
                    (Some(x), Some(y)) => x == y,
                    (None, None) => true,
                    _ => false,
                };
                let same_type = self.analysis.expr_types.get(a) == self.analysis.expr_types.get(b);
                same_variant && same_operator && same_type && self.children_equal(a, b, levels)
            }
        }
    }

    /// Whether two expressions of the same variant have pairwise equal
    /// child expressions, found through their spans in source order.
    fn children_equal(&self, a: &'a Expr<'a>, b: &'a Expr<'a>, levels: usize) -> bool {
        let ca = self.child_exprs(a);
        let cb = self.child_exprs(b);
        if ca.len() != cb.len() {
            return false;
        }
        // Non-expression content (operator spelling, a cast's type name)
        // must match textually once child expressions are blanked.
        let ta = self.skeleton(a, &ca);
        let tb = self.skeleton(b, &cb);
        if ta != tb {
            return false;
        }
        ca.iter()
            .zip(&cb)
            .all(|(&x, &y)| self.expr_equal_below(x, y, levels))
    }

    /// Whether a subquery's reference to an outer level is part of an
    /// expression that the outer level groups by. PostgreSQL 19 finds such an
    /// expression in a subquery, and older versions look for columns only.
    fn in_outer_grouping_expr(&self, r: OuterRef, groups: &[GroupEntry<'a>]) -> bool {
        self.settings.target_version() >= TargetVersion::Pg19
            && groups.iter().any(|g| {
                let GroupEntry::Expr(grouped) = g else {
                    return false;
                };
                self.typed_exprs.iter().any(|e| {
                    self.span(e).contains(&r.location)
                        && !std::ptr::eq(*grouped, e)
                        && self.expr_equal_below(grouped, e, r.levelsup)
                })
            })
    }

    /// The direct child expressions of an expression, in source order: the
    /// analysed expressions whose spans lie inside it and inside no other
    /// analysed descendant.
    fn child_exprs(&self, e: &'a Expr<'a>) -> Vec<&'a Expr<'a>> {
        let span = self.span(e);
        let mut inside: Vec<(std::ops::Range<usize>, &'a Expr<'a>)> = self
            .typed_exprs
            .iter()
            .map(|h| (self.span(h), h))
            .filter(|(s, h)| {
                !std::ptr::eq(*h, e)
                    && s.start >= span.start
                    && s.end <= span.end
                    && !(s.start == span.start && s.end == span.end)
            })
            .collect();
        inside.sort_by_key(|(s, _)| (s.start, std::cmp::Reverse(s.end)));
        let mut out: Vec<(std::ops::Range<usize>, &'a Expr<'a>)> = Vec::new();
        for (s, h) in inside {
            if out
                .last()
                .is_some_and(|(last, _)| s.start >= last.start && s.end <= last.end)
            {
                continue;
            }
            out.push((s, h));
        }
        out.into_iter().map(|(_, h)| h).collect()
    }

    /// The source text of an expression with its child expressions blanked
    /// and whitespace collapsed.
    fn skeleton(&self, e: &'a Expr<'a>, children: &[&'a Expr<'a>]) -> String {
        let span = match self.get(e) {
            Expr::SubSelect(q) => self.span(self.unparen_query(&self.get(q).inner)),
            _ => self.span(e),
        };
        let mut text = String::new();
        let mut pos = span.start;
        for &c in children {
            let cs = self.span(c);
            text.push_str(&self.source[pos..cs.start]);
            text.push('\u{0}');
            pos = cs.end;
        }
        text.push_str(&self.source[pos..span.end]);
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase()
    }

    /// The query of `((SELECT ...))`, for which `gram.y` keeps one node.
    fn unparen_query(&self, mut query: &'a Subquery<'a>) -> &'a Subquery<'a> {
        loop {
            let q = self.get(query);
            let body = self.get(&q.body);
            let SelectClause::Parens(inner) = self.get(&body.clause) else {
                return query;
            };
            if q.with.is_some() || body.order_by.is_some() || body.limit_locking.is_some() {
                return query;
            }
            query = &self.get(inner).inner;
        }
    }

    fn unparen(&self, mut e: &'a Expr<'a>) -> &'a Expr<'a> {
        loop {
            let Expr::Parenthesized(p) = self.get(e) else {
                return e;
            };
            let p = self.get(p);
            if !p.indirection.is_none() {
                return e;
            }
            e = &p.expr;
        }
    }

    /// `check_ungrouped_columns_walker` at a `Var`. A merged column of a
    /// join stands for the input columns it is computed from, as
    /// `flatten_join_alias_vars` expands it before the check; those carry
    /// no location.
    fn check_ungrouped_var(
        &self,
        scope: &Scope,
        var: Var,
        groups: &[GroupEntry<'a>],
        common: &[GroupEntry<'a>],
        location: usize,
        place: UngroupedPlace,
    ) -> Result<()> {
        if var.levelsup != 0 {
            return Ok(());
        }
        let grouped = groups.iter().any(
            |g| matches!(g, GroupEntry::Var(gv) if gv.levelsup == 0 && gv.varno == var.varno && gv.varattno == var.varattno),
        );
        if grouped {
            return Ok(());
        }
        let rte = &scope.rtable[var.varno - 1];
        if let RteKind::Join { inputs, .. } = &rte.kind {
            let inputs = &inputs[usize::try_from(var.varattno - 1).expect("join attnum")];
            for input in inputs {
                self.check_ungrouped_var(scope, *input, groups, common, NO_LOCATION, place)?;
            }
            return Ok(());
        }
        // check_functional_grouping: every column of a non-deferrable
        // primary key of the same range table entry is grouped, in every
        // grouping set.
        let key = rte
            .relation()
            .and_then(|r| self.catalog()[r].primary_key.as_ref())
            .and_then(pgtk_catalog::PrimaryKey::grouping_columns);
        if let Some(key) = key
            && !key.is_empty()
            && key.iter().all(|&k| {
                common.iter().any(|g| {
                    matches!(g, GroupEntry::Var(gv) if gv.levelsup == 0 && gv.varno == var.varno && gv.varattno == k)
                })
            })
        {
            return Ok(());
        }
        let attname = if var.varattno > 0 {
            rte.colnames[usize::try_from(var.varattno - 1).expect("attnum")].clone()
        } else {
            match var.varattno {
                -1 => "ctid",
                -2 => "xmin",
                -3 => "cmin",
                -4 => "xmax",
                -5 => "cmax",
                _ => "tableoid",
            }
            .to_owned()
        };
        let column = format!("\"{}.{}\"", rte.eref_name, attname);
        let diagnostic = if place == UngroupedPlace::Subquery {
            Diagnostic::new(
                "42803",
                format!("subquery uses ungrouped column {column} from outer query"),
            )
        } else {
            Diagnostic::new(
                "42803",
                format!(
                    "column {column} must appear in the GROUP BY clause or be used in an aggregate function"
                ),
            )
        };
        let diagnostic = if place == UngroupedPlace::DirectArgument {
            diagnostic.detail(
                "Direct arguments of an ordered-set aggregate must use only grouped columns.",
            )
        } else {
            diagnostic
        };
        Err(diagnostic.at(location).into())
    }

    /// `check_ungrouped_columns` over one expression: every column
    /// reference must be grouped, be inside an aggregate, or be part of an
    /// expression equal to a GROUP BY expression. `accepted` gets the spans
    /// of those expressions and of the GROUPING calls.
    fn check_ungrouped(
        &self,
        scope: &Scope,
        expr: &'a Expr<'a>,
        groups: &[GroupEntry<'a>],
        common: &[GroupEntry<'a>],
        direct: bool,
        accepted: &mut Vec<std::ops::Range<usize>>,
    ) -> Result<()> {
        // GROUPING arguments are checked by finalize_grouping_exprs.
        if matches!(self.get(expr), Expr::Grouping(_)) {
            accepted.push(self.span(expr));
            return Ok(());
        }
        let have_non_var = groups.iter().any(|g| matches!(g, GroupEntry::Expr(_)));
        if have_non_var {
            for g in groups {
                if let GroupEntry::Expr(ge) = g
                    && self.expr_equal(ge, expr)
                {
                    accepted.push(self.span(expr));
                    return Ok(());
                }
            }
        }
        if let Some(var) = self.analysis.vars.get(expr) {
            return self.check_ungrouped_var(
                scope,
                *var,
                groups,
                common,
                self.span(expr).start,
                if direct {
                    UngroupedPlace::DirectArgument
                } else {
                    UngroupedPlace::Query
                },
            );
        }
        // The subquery's own expressions belong to its level; its
        // references to this level are checked through `outer_vars`. The left
        // side of `x IN (SELECT ...)` belongs to this level.
        if self.sublinks.contains(expr) {
            let Some(SublinkInfo { span, .. }) = self.sublink_info.get(expr) else {
                return Ok(());
            };
            for child in self.child_exprs(expr) {
                let at = self.span(child).start;
                if !span.contains(&at) {
                    self.check_ungrouped(scope, child, groups, common, direct, accepted)?;
                }
            }
            return Ok(());
        }
        // An aggregate's arguments are not checked, except the direct
        // arguments of an ordered-set aggregate of this level, which are
        // checked as though they were outside it.
        if self
            .analysis
            .functions
            .get(expr)
            .is_some_and(|f| self.catalog()[f.function].aggregate.is_some())
        {
            let start = self.span(expr).start;
            let level = self.level();
            let local = self
                .agg_refs
                .iter()
                .any(|r| r.location == start && r.level == level);
            if local && !direct {
                for arg in self.direct_arg_handles(expr) {
                    self.check_ungrouped(scope, arg, groups, common, true, accepted)?;
                }
            }
            return Ok(());
        }
        for child in self.child_exprs(expr) {
            self.check_ungrouped(scope, child, groups, common, direct, accepted)?;
        }
        Ok(())
    }

    /// The direct arguments of an ordered-set aggregate call: its
    /// arguments before WITHIN GROUP.
    fn direct_arg_handles(&self, expr: &'a Expr<'a>) -> Vec<&'a Expr<'a>> {
        let Expr::Func(fc) = self.get(expr) else {
            return Vec::new();
        };
        let FunctionCallTail::Call(suffix) = self.get(&self.get(fc).tail) else {
            return Vec::new();
        };
        let suffix = self.get(suffix);
        if suffix.within_group.is_none() {
            return Vec::new();
        }
        self.call_items(&suffix.application)
            .0
            .into_iter()
            .map(|item| match self.get(item) {
                FuncArg::Plain(e) => self.get(e),
                FuncArg::Named(n) => self.get(&self.get(n).value),
            })
            .collect()
    }

    /// The argument items of a function call, its ORDER BY, and whether it
    /// is `(*)`, `DISTINCT` or `VARIADIC`.
    fn call_items(&self, application: &'a FunctionCallApplication<'a>) -> CallItems<'a> {
        let mut items: Vec<&'a FuncArg<'a>> = Vec::new();
        let mut order_by = None;
        let (mut star, mut distinct, mut variadic) = (false, false, false);
        match self.get(application) {
            FunctionCallApplication::Empty => {}
            FunctionCallApplication::Star => star = true,
            FunctionCallApplication::Args(args) => {
                let args = self.get(args);
                items.extend(self.refs(&args.args));
                order_by = self.opt(&args.order_by);
            }
            FunctionCallApplication::TrailingVariadic(args) => {
                let args = self.get(args);
                items.extend(self.refs(&args.args));
                items.push(self.get(&self.get(&args.variadic).argument));
                variadic = true;
                order_by = self.opt(&args.order_by);
            }
            FunctionCallApplication::All(all) => {
                let all = self.get(all);
                items.extend(self.refs(&self.get(&all.args).0));
                order_by = self.opt(&all.order_by);
            }
            FunctionCallApplication::Distinct(d) => {
                let d = self.get(d);
                distinct = true;
                items.extend(self.refs(&self.get(&d.args).0));
                order_by = self.opt(&d.order_by);
            }
            FunctionCallApplication::LeadingVariadic(l) => {
                let l = self.get(l);
                items.push(self.get(&self.get(&l.variadic).argument));
                variadic = true;
                order_by = self.opt(&l.order_by);
            }
        }
        (items, order_by, (star, distinct, variadic))
    }

    /// Whether `var`, through join aliases, is one of the grouping
    /// columns.
    fn grouped_var(&self, scope: &Scope, var: Var, groups: &[GroupEntry<'a>]) -> bool {
        if var.levelsup != 0 {
            return false;
        }
        if groups.iter().any(
            |g| matches!(g, GroupEntry::Var(gv) if gv.levelsup == 0 && gv.varno == var.varno && gv.varattno == var.varattno),
        ) {
            return true;
        }
        if let RteKind::Join { inputs, .. } = &scope.rtable[var.varno - 1].kind
            && var.varattno > 0
        {
            let inputs = &inputs[usize::try_from(var.varattno - 1).expect("join attnum")];
            return !inputs.is_empty()
                && inputs.iter().all(|i| self.grouped_var(scope, *i, groups));
        }
        false
    }

    /// `transformGroupClauseExpr`: the target list index the expression
    /// groups by, added to the grouping entries when new.
    fn group_expr(
        &mut self,
        scope: &Scope,
        expr: &'a Expr<'a>,
        target_list: &mut Vec<TargetEntry>,
        target_exprs: &mut Vec<Option<&'a Expr<'a>>>,
        grouping: &mut Grouping<'a>,
    ) -> Result<usize> {
        let index = self.find_targetlist_entry_sql92(
            scope,
            expr,
            target_list,
            target_exprs,
            ExprKind::GroupBy,
        )?;
        if grouping.refs.contains(&index) {
            return Ok(index);
        }
        // addTargetToGroupList: unknown becomes text; an equality
        // operator must exist.
        let entry = &mut target_list[index];
        if self.types().is_unknown(entry.ty) {
            entry.ty = self.types().builtin(Builtin::Text);
            entry.typmod = -1;
        }
        let ty = entry.ty;
        if self.types().equality_operator(ty).is_none() {
            return Err(Diagnostic::new(
                "42883",
                format!(
                    "could not identify an equality operator for type {}",
                    self.types().format(ty)
                ),
            )
            .at(self.span(expr).start)
            .into());
        }
        let entry_expr = target_exprs[index];
        let var = entry_expr.and_then(|e| self.plain_var(e));
        grouping.entries.push(match var {
            Some(v) => GroupEntry::Var(v),
            None => GroupEntry::Expr(entry_expr.unwrap_or(expr)),
        });
        grouping.refs.push(index);
        Ok(index)
    }

    /// One element of a grouping set: an implicit row is its elements
    /// (`flatten_grouping_sets`), anything else one expression.
    fn group_element(
        &mut self,
        scope: &Scope,
        expr: &'a Expr<'a>,
        target_list: &mut Vec<TargetEntry>,
        target_exprs: &mut Vec<Option<&'a Expr<'a>>>,
        grouping: &mut Grouping<'a>,
    ) -> Result<Vec<usize>> {
        let elements = match self.get(expr) {
            Expr::ImplicitRow(row) => self.implicit_row_values(row),
            _ => vec![expr],
        };
        let mut refs = Vec::new();
        for e in elements {
            let r = self.group_expr(scope, e, target_list, target_exprs, grouping)?;
            if !refs.contains(&r) {
                refs.push(r);
            }
        }
        Ok(refs)
    }

    /// The elements of a ROLLUP or CUBE list, each a list of target indexes.
    fn group_elements(
        &mut self,
        scope: &Scope,
        exprs: Vec<&'a Expr<'a>>,
        target_list: &mut Vec<TargetEntry>,
        target_exprs: &mut Vec<Option<&'a Expr<'a>>>,
        grouping: &mut Grouping<'a>,
    ) -> Result<Vec<Vec<usize>>> {
        let mut lists = Vec::with_capacity(exprs.len());
        for e in exprs {
            lists.push(self.group_element(scope, e, target_list, target_exprs, grouping)?);
        }
        Ok(lists)
    }

    /// `transformGroupingSet` and `expand_groupingset_node`: the grouping
    /// sets one item stands for, each a list of target indexes.
    fn grouping_set(
        &mut self,
        scope: &Scope,
        item: &'a GroupByItem<'a>,
        target_list: &mut Vec<TargetEntry>,
        target_exprs: &mut Vec<Option<&'a Expr<'a>>>,
        grouping: &mut Grouping<'a>,
    ) -> Result<Vec<Vec<usize>>> {
        let location = self.span(item).start;
        match self.get(item) {
            GroupByItem::Expr(e) => {
                let refs = self.group_element(scope, e, target_list, target_exprs, grouping)?;
                Ok(vec![refs])
            }
            GroupByItem::Empty(_) => Ok(vec![Vec::new()]),
            GroupByItem::Rollup(r) => {
                let r: &RollupItem = self.get(r);
                let exprs = self.refs(&r.items);
                let lists =
                    self.group_elements(scope, exprs, target_list, target_exprs, grouping)?;
                let mut out = vec![Vec::new()];
                let mut acc: Vec<usize> = Vec::new();
                for list in lists {
                    for r in list {
                        if !acc.contains(&r) {
                            acc.push(r);
                        }
                    }
                    out.push(acc.clone());
                }
                Ok(out)
            }
            GroupByItem::Cube(c) => {
                let c: &CubeItem = self.get(c);
                let exprs = self.refs(&c.items);
                let lists =
                    self.group_elements(scope, exprs, target_list, target_exprs, grouping)?;
                if lists.len() > 12 {
                    return Err(Diagnostic::new("54011", "CUBE is limited to 12 elements")
                        .at(location)
                        .into());
                }
                let mut out: Vec<Vec<usize>> = vec![Vec::new()];
                for list in lists {
                    let mut next = out.clone();
                    for set in &out {
                        let mut u = set.clone();
                        for &r in &list {
                            if !u.contains(&r) {
                                u.push(r);
                            }
                        }
                        next.push(u);
                    }
                    out = next;
                }
                Ok(out)
            }
            GroupByItem::GroupingSets(g) => {
                let subs = self.refs(&self.get(g).groups);
                let mut out = Vec::new();
                for sub in subs {
                    out.extend(self.grouping_set(
                        scope,
                        sub,
                        target_list,
                        target_exprs,
                        grouping,
                    )?);
                }
                Ok(out)
            }
        }
    }

    // ----- FROM -----

    /// `transformFromClause`.
    fn transform_from_clause(&mut self, scope: &mut Scope, from: &'a FromClause<'a>) -> Result<()> {
        let from = self.get(from);
        let tables = self.refs(&from.tables);
        self.transform_from_items(scope, &tables)
    }

    /// `transformFromClause` over its items.
    fn transform_from_items(
        &mut self,
        scope: &mut Scope,
        tables: &[&'a TableRef<'a>],
    ) -> Result<()> {
        for table in tables {
            let (_, mut items) = self.table_ref(scope, table)?;
            self.relations
                .check_namespace_conflicts(scope, &scope.namespace, &items)?;
            // Visible only to LATERAL items until the FROM clause is done.
            for item in &mut items {
                item.lateral_only = true;
                item.lateral_ok = true;
            }
            scope.namespace.extend(items);
        }
        for item in &mut scope.namespace {
            item.lateral_only = false;
            item.lateral_ok = true;
        }
        Ok(())
    }

    /// `transformFromClauseItem` for a table reference with its chain of
    /// joins.
    fn table_ref(
        &mut self,
        scope: &mut Scope,
        handle: &'a TableRef<'a>,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let table_ref = self.get(handle);
        let location = self.span(handle).start;
        let joins = self.refs(&table_ref.joins);
        self.join_chain(scope, &table_ref.base, &joins, None, location)
    }

    /// `transformFromClauseItem` for a parenthesized join, possibly in more
    /// parentheses. `alias` is the alias after the parentheses, which
    /// PostgreSQL hangs on the outermost join.
    fn paren_join_group(
        &mut self,
        scope: &mut Scope,
        group: &'a ParenJoinGroup<'a>,
        alias: Option<&'a PlainTableAlias<'a>>,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let group = self.get(group);
        match self.get(&group.joined) {
            JoinedTable::Chain(chain) => {
                let location = self.span(chain).start;
                let chain = self.get(chain);
                let joins = self.refs(&chain.joins);
                self.join_chain(scope, &chain.base, &joins, alias, location)
            }
            JoinedTable::Group(inner) => self.paren_join_group(scope, inner, alias),
        }
    }

    /// A base table reference and its joins.
    fn join_chain(
        &mut self,
        scope: &mut Scope,
        base: &'a SimpleTableRef<'a>,
        joins: &[&'a JoinSuffix<'a>],
        alias: Option<&'a PlainTableAlias<'a>>,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        // checkWellFormedRecursion: an item on the nullable side of a later
        // outer join may not hold the recursive reference.
        let nullable_after = |w: &Self, from: usize| {
            joins[from..].iter().any(|j| match w.get(*j) {
                JoinSuffix::Qualified(q) => {
                    matches!(
                        w.join_type(&w.get(q).join_type),
                        JoinType::Right | JoinType::Full
                    )
                }
                JoinSuffix::Unqualified(u) => match w.get(&w.get(u).kind) {
                    UnqualifiedJoinKind::Natural(n) => matches!(
                        w.join_type(&w.get(n).join_type),
                        JoinType::Right | JoinType::Full
                    ),
                    UnqualifiedJoinKind::Cross => false,
                },
            })
        };
        let saved_context = self.recursion_context;
        if nullable_after(self, 0) {
            self.recursion_context = RecursionContext::OuterJoin;
        }
        let current = self.simple_table_ref(scope, base, location);
        self.recursion_context = saved_context;
        let mut current = current?;
        for (i, join) in joins.iter().enumerate() {
            let join_alias = if i + 1 == joins.len() { alias } else { None };
            let join_location = self.span(join).start;
            match self.get(*join) {
                JoinSuffix::Unqualified(u) => {
                    let u = self.get(u);
                    let (join_type, natural) = match self.get(&u.kind) {
                        UnqualifiedJoinKind::Cross => (JoinType::Inner, false),
                        UnqualifiedJoinKind::Natural(n) => {
                            (self.join_type(&self.get(n).join_type), true)
                        }
                    };
                    let right_location = self.span(&u.table).start;
                    let saved_len = self.expose_left_side(scope, &current.1, join_type);
                    if matches!(join_type, JoinType::Left | JoinType::Full)
                        || nullable_after(self, i + 1)
                    {
                        self.recursion_context = RecursionContext::OuterJoin;
                    }
                    let right = self.simple_table_ref(scope, &u.table, right_location);
                    self.recursion_context = saved_context;
                    scope.namespace.truncate(saved_len);
                    let right = right?;
                    current = self.join_tables(
                        scope,
                        current,
                        right,
                        join_type,
                        natural,
                        None,
                        join_alias,
                        join_location,
                    )?;
                }
                JoinSuffix::Qualified(q) => {
                    let q = self.get(q);
                    let join_type = self.join_type(&q.join_type);
                    let saved_len = self.expose_left_side(scope, &current.1, join_type);
                    if matches!(join_type, JoinType::Left | JoinType::Full)
                        || nullable_after(self, i + 1)
                    {
                        self.recursion_context = RecursionContext::OuterJoin;
                    }
                    let right = self.table_ref(scope, &q.table);
                    self.recursion_context = saved_context;
                    scope.namespace.truncate(saved_len);
                    let right = right?;
                    current = self.join_tables(
                        scope,
                        current,
                        right,
                        join_type,
                        false,
                        Some(&q.condition),
                        join_alias,
                        join_location,
                    )?;
                }
            }
        }
        Ok(current)
    }

    /// Make the left side of a join visible to a LATERAL item on its right
    /// side, as an error unless the join is INNER or LEFT. Returns the
    /// namespace length to truncate back to.
    fn expose_left_side(
        &self,
        scope: &mut Scope,
        left: &[NamespaceItem],
        join_type: JoinType,
    ) -> usize {
        let lateral_ok = matches!(join_type, JoinType::Inner | JoinType::Left);
        let saved_len = scope.namespace.len();
        scope
            .namespace
            .extend(left.iter().map(|item| NamespaceItem {
                lateral_only: true,
                lateral_ok,
                ..item.clone()
            }));
        saved_len
    }

    fn join_type(&self, handle: &'a AstJoinType) -> JoinType {
        match self.get(handle) {
            AstJoinType::LeftOuter | AstJoinType::Left => JoinType::Left,
            AstJoinType::RightOuter | AstJoinType::Right => JoinType::Right,
            AstJoinType::FullOuter | AstJoinType::Full => JoinType::Full,
            AstJoinType::Inner | AstJoinType::Plain => JoinType::Inner,
        }
    }

    /// The name and column names of a table alias.
    fn plain_alias(
        &self,
        alias: Option<&'a PlainTableAlias<'a>>,
    ) -> Result<(Option<String>, Vec<String>)> {
        let Some(a) = alias else {
            return Ok((None, Vec::new()));
        };
        let (name, columns) = match self.get(a) {
            PlainTableAlias::WithAs(w) => {
                let w = self.get(w);
                (&w.name, w.columns.as_ref())
            }
            PlainTableAlias::Bare(b) => {
                let b = self.get(b);
                (&b.name, b.columns.as_ref())
            }
        };
        let (name, _) = self.col_id(name)?;
        let mut cols = Vec::new();
        if let Some(columns) = columns {
            let columns = self.get(columns);
            for c in self.list(&columns.0) {
                cols.push(self.col_id(c)?.0);
            }
        }
        Ok((Some(name), cols))
    }

    /// One `JoinExpr` of `transformFromClauseItem`: both sides are already
    /// transformed.
    #[allow(clippy::too_many_arguments)]
    fn join_tables(
        &mut self,
        scope: &mut Scope,
        left: (NamespaceItem, Vec<NamespaceItem>),
        right: (NamespaceItem, Vec<NamespaceItem>),
        join_type: JoinType,
        natural: bool,
        condition: Option<&'a JoinCondition<'a>>,
        alias: Option<&'a PlainTableAlias<'a>>,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let (l_top, l_ns) = left;
        let (r_top, r_ns) = right;
        self.relations
            .check_namespace_conflicts(scope, &l_ns, &r_ns)?;
        let mut my_ns = l_ns;
        my_ns.extend(r_ns);
        let l_colnames = scope.rtable[l_top.rt_index - 1].colnames.clone();
        let r_colnames = scope.rtable[r_top.rt_index - 1].colnames.clone();
        // The USING columns, or for NATURAL the names common to both sides
        // in left order.
        let mut using: Vec<String> = Vec::new();
        let mut using_alias: Option<String> = None;
        if natural {
            for l in &l_colnames {
                if !l.is_empty() && r_colnames.iter().any(|r| r == l) {
                    using.push(l.clone());
                }
            }
        } else if let Some(cond) = condition
            && let JoinCondition::Using(u) = self.get(cond)
        {
            let u = self.get(u);
            for c in self.list(&self.get(&u.columns).0) {
                using.push(self.col_id(c)?.0);
            }
            if let Some(a) = &u.alias {
                using_alias = Some(self.col_id(&self.get(a).name)?.0);
            }
        }
        let rtindex = scope.rtable.len() + 1;
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        let mut res_colnames: Vec<String> = Vec::new();
        for u in &using {
            if res_colnames.iter().any(|c| c == u) {
                return Err(Diagnostic::new(
                    "42701",
                    format!("column name \"{u}\" appears more than once in USING clause"),
                )
                .into());
            }
            let li = find_using_column(&l_colnames, u, "left")?;
            let ri = find_using_column(&r_colnames, u, "right")?;
            pairs.push((li, ri));
            res_colnames.push(u.clone());
        }
        if !pairs.is_empty() {
            // transformJoinUsingClause: `l = r` for each column, ANDed.
            let eq = ObjectName {
                schema: None,
                name: "=".to_owned(),
            };
            let construct = if pairs.len() == 1 {
                "JOIN/USING"
            } else {
                "AND"
            };
            let saved_kind = self.expr_kind;
            self.expr_kind = ExprKind::JoinUsing;
            for &(li, ri) in &pairs {
                let lt = typed_var(&self.side_var(scope, &l_top, li));
                let rt = typed_var(&self.side_var(scope, &r_top, ri));
                let resolved = self.resolver.make_op(&eq, Some(&lt), &rt, NO_LOCATION)?;
                self.coercer()
                    .coerce_to_boolean(&resolved.result, construct)?;
            }
            self.expr_kind = saved_kind;
        } else if let Some(cond) = condition
            && let JoinCondition::On(o) = self.get(cond)
        {
            // transformJoinOnClause: only the two sides are visible.
            let expr = &self.get(o).condition;
            let on_ns: Vec<NamespaceItem> = my_ns
                .iter()
                .map(|item| NamespaceItem {
                    lateral_only: false,
                    lateral_ok: true,
                    ..item.clone()
                })
                .collect();
            let saved_ns = std::mem::replace(&mut scope.namespace, on_ns);
            let saved_kind = self.expr_kind;
            self.expr_kind = ExprKind::JoinOn;
            let result = self
                .expr(scope, expr)
                .and_then(|t| self.coercer().coerce_to_boolean(&t, "JOIN/ON"));
            scope.namespace = saved_ns;
            self.expr_kind = saved_kind;
            let (_, steps) = result?;
            self.record_coercions(expr, steps);
        }
        // buildMergedJoinVar for each USING column.
        let mut res_vars: Vec<Var> = Vec::new();
        let mut res_inputs: Vec<Vec<Var>> = Vec::new();
        for &(li, ri) in &pairs {
            let lv = self.side_var(scope, &l_top, li);
            let rv = self.side_var(scope, &r_top, ri);
            let out_ty = self
                .coercer()
                .common_type(&[lv.ty, rv.ty])
                .map_err(|(p, n)| {
                    Diagnostic::new(
                        "42804",
                        format!(
                            "JOIN/USING types {} and {} cannot be matched",
                            self.types().format(p),
                            self.types().format(n)
                        ),
                    )
                })?;
            let out_typmod = if lv.ty == out_ty && rv.ty == out_ty && lv.typmod == rv.typmod {
                lv.typmod
            } else {
                -1
            };
            let l_same = lv.ty == out_ty && lv.typmod == out_typmod;
            let r_same = rv.ty == out_ty && rv.typmod == out_typmod;
            if lv.ty != out_ty {
                self.coercer().coerce_type(
                    &typed_var(&lv),
                    out_ty,
                    out_typmod,
                    CoercionContext::Implicit,
                )?;
            }
            if rv.ty != out_ty {
                self.coercer().coerce_type(
                    &typed_var(&rv),
                    out_ty,
                    out_typmod,
                    CoercionContext::Implicit,
                )?;
            }
            let join_var = Var {
                varno: rtindex,
                varattno: i16::try_from(res_vars.len() + 1).expect("column count"),
                levelsup: 0,
                ty: out_ty,
                typmod: out_typmod,
            };
            let (var, inputs) = match join_type {
                JoinType::Inner => {
                    if l_same {
                        (lv, Vec::new())
                    } else if r_same {
                        (rv, Vec::new())
                    } else {
                        (join_var, vec![lv])
                    }
                }
                JoinType::Left => {
                    if l_same {
                        (lv, Vec::new())
                    } else {
                        (join_var, vec![lv])
                    }
                }
                JoinType::Right => {
                    if r_same {
                        (rv, Vec::new())
                    } else {
                        (join_var, vec![rv])
                    }
                }
                JoinType::Full => (join_var, vec![lv, rv]),
            };
            res_vars.push(var);
            res_inputs.push(inputs);
        }
        // extractRemainingColumns for each side.
        for (i, name) in l_colnames.iter().enumerate() {
            if name.is_empty() || pairs.iter().any(|&(li, _)| li == i + 1) {
                continue;
            }
            res_colnames.push(name.clone());
            res_vars.push(self.side_var(scope, &l_top, i + 1));
            res_inputs.push(Vec::new());
        }
        for (i, name) in r_colnames.iter().enumerate() {
            if name.is_empty() || pairs.iter().any(|&(_, ri)| ri == i + 1) {
                continue;
            }
            res_colnames.push(name.clone());
            res_vars.push(self.side_var(scope, &r_top, i + 1));
            res_inputs.push(Vec::new());
        }
        // addRangeTableEntryForJoin: the alias renames the leading columns.
        let (alias_name, column_aliases) = self.plain_alias(alias)?;
        if column_aliases.len() > res_colnames.len() {
            return Err(Diagnostic::new(
                "42P10",
                format!(
                    "join expression \"{}\" has {} columns available but {} columns specified",
                    alias_name.as_deref().unwrap_or("unnamed_join"),
                    res_colnames.len(),
                    column_aliases.len()
                ),
            )
            .into());
        }
        for (i, a) in column_aliases.into_iter().enumerate() {
            res_colnames[i] = a;
        }
        let eref_name = alias_name
            .clone()
            .unwrap_or_else(|| "unnamed_join".to_owned());
        scope.rtable.push(crate::relation::RangeTableEntry {
            kind: RteKind::Join {
                join_type,
                columns: res_vars,
                inputs: res_inputs,
            },
            alias: alias_name.clone(),
            eref_name,
            colnames: res_colnames,
            location,
            composite_only: false,
        });
        if let Some(name) = using_alias {
            let item = NamespaceItem {
                rt_index: rtindex,
                rel_visible: true,
                cols_visible: true,
                using_alias: Some((name, using.len())),
                lateral_only: false,
                lateral_ok: true,
            };
            self.relations
                .check_namespace_conflicts(scope, &my_ns, std::slice::from_ref(&item))?;
            my_ns.push(item);
        }
        // An alias hides the inputs; otherwise only their column names are
        // hidden.
        if alias_name.is_some() {
            my_ns.clear();
        } else {
            for item in &mut my_ns {
                item.cols_visible = false;
            }
        }
        let top = NamespaceItem {
            rt_index: rtindex,
            rel_visible: alias_name.is_some(),
            cols_visible: true,
            using_alias: None,
            lateral_only: false,
            lateral_ok: true,
        };
        my_ns.push(top.clone());
        Ok((top, my_ns))
    }

    /// The `Var` of one column of a join input.
    fn side_var(&self, scope: &Scope, item: &NamespaceItem, attnum: usize) -> Var {
        self.relations.make_var(
            item.rt_index,
            &scope.rtable[item.rt_index - 1],
            i16::try_from(attnum).expect("column count"),
            0,
        )
    }

    /// A function call's name, schema-qualified or not.
    fn func_call_name(&self, name: &'a FuncCallName<'a>, location: usize) -> Result<ObjectName> {
        Ok(match self.get(name) {
            FuncCallName::Name(n) => {
                let word = self.type_function_word(n);
                ObjectName {
                    schema: None,
                    name: self.fold_word(word, word.start)?,
                }
            }
            FuncCallName::Qualified(q) => {
                let q = self.get(q);
                let (first, _) = self.col_id(&q.first)?;
                let mut parts = vec![first];
                for part in self.list(&q.tail) {
                    parts.push(self.name_part(part)?);
                }
                if parts.len() > 2 {
                    return Err(unsupported(
                        "catalog-qualified function name",
                        Some(location..location),
                    ));
                }
                let name = parts.pop().expect("at least two parts");
                ObjectName {
                    schema: parts.pop(),
                    name,
                }
            }
        })
    }

    /// One function of a `FROM` item, from its application expression.
    fn function_item(
        &self,
        f: &'a FunctionApplicationExpr<'a>,
        coldef: Option<&'a RowsFromColDef<'a>>,
    ) -> Result<FromFunc<'a>> {
        let location = self.span(f).start;
        let f = self.get(f);
        let name = self.func_call_name(&f.name, location)?;
        let (coldef, coldef_location) = self.rows_from_coldef(coldef)?;
        Ok(FromFunc {
            call: FromFuncCall::Application(&f.application),
            name,
            coldef,
            coldef_location,
            location,
        })
    }

    /// One special expression of a `FROM` item, as
    /// `transformRangeFunction` takes it: an expression the ordinary
    /// walker analyses, named by `FigureColname`, which gives the name of
    /// its form (`coalesce`, `nullif`, `trim`, and so on).
    fn special_function_item(
        &self,
        e: &'a Expr<'a>,
        coldef: Option<&'a RowsFromColDef<'a>>,
    ) -> Result<FromFunc<'a>> {
        let (coldef, coldef_location) = self.rows_from_coldef(coldef)?;
        Ok(FromFunc {
            call: FromFuncCall::Special(e),
            name: ObjectName {
                schema: None,
                name: self
                    .figure_colname(e)
                    .name
                    .unwrap_or_else(|| "?column?".to_owned()),
            },
            coldef,
            coldef_location,
            location: self.span(e).start,
        })
    }

    /// A `json_aggregate_func` of a `FROM` item.
    #[cfg(feature = "since-pg16")]
    fn json_aggregate_item(
        &self,
        aggregate: &'a JsonAggregateFunc<'a>,
        coldef: Option<&'a RowsFromColDef<'a>>,
    ) -> Result<FromFunc<'a>> {
        let (coldef, coldef_location) = self.rows_from_coldef(coldef)?;
        let name = match self.get(aggregate) {
            JsonAggregateFunc::ObjectAgg(_) => "json_objectagg",
            JsonAggregateFunc::ArrayAgg(_) => "json_arrayagg",
        };
        Ok(FromFunc {
            call: FromFuncCall::JsonAggregate(aggregate),
            name: ObjectName {
                schema: None,
                name: name.to_owned(),
            },
            coldef,
            coldef_location,
            location: self.span(aggregate).start,
        })
    }

    fn column_def_of_from(&self, c: &'a FuncTableColumnDef<'a>) -> Result<FromColumnDef<'a>> {
        let (name, location) = self.col_id(&c.name)?;
        Ok(FromColumnDef {
            name,
            location,
            type_name: &c.type_name,
        })
    }

    /// The error for a `SETOF` type in a column definition.
    fn refuse_setof_column(
        &self,
        type_name: &'a CastType<'a>,
        column: &str,
        location: usize,
    ) -> Result<()> {
        if !self.get(type_name).setof {
            return Ok(());
        }
        Err(Diagnostic::new(
            "42P16",
            format!("column \"{column}\" cannot be declared SETOF"),
        )
        .at(location)
        .into())
    }

    /// The function of a `FROM` item that is a special form.
    fn special_table_func(&self, func: &'a SpecialTableFunc<'a>) -> Result<FromFunc<'a>> {
        match self.get(func) {
            SpecialTableFunc::Special(e) => self.special_function_item(e, None),
            #[cfg(feature = "since-pg16")]
            SpecialTableFunc::JsonAggregate(a) => self.json_aggregate_item(a, None),
        }
    }

    /// The column definition list of one `ROWS FROM()` item, with the
    /// location of its first entry.
    #[allow(clippy::type_complexity)]
    fn rows_from_coldef(
        &self,
        coldef: Option<&'a RowsFromColDef<'a>>,
    ) -> Result<(Option<Vec<FromColumnDef<'a>>>, Option<usize>)> {
        let Some(cd) = coldef else {
            return Ok((None, None));
        };
        let cd = self.get(cd);
        let mut cols = Vec::new();
        let mut first = None;
        for c in self.list(&cd.columns) {
            if first.is_none() {
                first = Some(self.span(c).start);
            }
            let c = self.get(c);
            cols.push(self.column_def_of_from(c)?);
        }
        Ok((Some(cols), first))
    }

    /// A `func_alias_clause`: the alias name, plain column aliases, and a
    /// column definition list with the location of its first entry.
    #[allow(clippy::type_complexity)]
    fn func_alias(
        &self,
        alias: Option<&'a FuncTableAlias<'a>>,
    ) -> Result<(
        Option<String>,
        Vec<String>,
        Option<Vec<FromColumnDef<'a>>>,
        Option<usize>,
    )> {
        let Some(alias) = alias else {
            return Ok((None, Vec::new(), None, None));
        };
        // The alias is a name with an optional column list, which names
        // the columns or defines them, or a bare definition list after AS.
        enum Columns<'a> {
            Names(Vec<&'a ColId<'a>>),
            Definitions(Vec<&'a FuncTableColumnDef<'a>>),
        }
        let list_of = |w: &Self, c: Option<&'a FuncTableAliasColumns<'a>>| match c {
            None => Columns::Names(Vec::new()),
            Some(c) => match w.get(&w.get(c).columns) {
                FuncTableAliasColumnList::Names(l) => Columns::Names(w.refs(l)),
                FuncTableAliasColumnList::Definitions(l) => Columns::Definitions(w.refs(l)),
            },
        };
        let (name, columns) = match self.get(alias) {
            FuncTableAlias::WithAs(w) => match self.get(&self.get(w).body) {
                FuncTableAliasAfterAs::Named(n) => {
                    let n = self.get(n);
                    (Some(&n.name), list_of(self, n.columns.as_ref()))
                }
                FuncTableAliasAfterAs::Definitions(d) => {
                    (None, Columns::Definitions(self.refs(&self.get(d).columns)))
                }
            },
            FuncTableAlias::Named(n) => {
                let n = self.get(n);
                (Some(&n.name), list_of(self, n.columns.as_ref()))
            }
        };
        let name = match name {
            Some(n) => Some(self.col_id(n)?.0),
            None => None,
        };
        match columns {
            Columns::Names(names) => {
                let mut plain = Vec::with_capacity(names.len());
                for c in names {
                    plain.push(self.col_id(c)?.0);
                }
                Ok((name, plain, None, None))
            }
            Columns::Definitions(list) => {
                let first = list.first().map(|c| self.span(c).start);
                let mut defs = Vec::with_capacity(list.len());
                for c in list {
                    let c = self.get(c);
                    if let Some(cl) = &c.collate {
                        let at = self.span(&cl).start;
                        self.lookup_collation(&self.get(cl).name, at)?;
                    }
                    defs.push(self.column_def_of_from(c)?);
                }
                Ok((name, Vec::new(), Some(defs), first))
            }
        }
    }

    /// `transformRangeFunction` and `addRangeTableEntryForFunction`.
    fn function_ref(
        &mut self,
        scope: &mut Scope,
        funcs: Vec<FromFunc<'a>>,
        ordinality: bool,
        alias: Option<&'a FuncTableAlias<'a>>,
        is_rowsfrom: bool,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let saved_kind = self.expr_kind;
        self.expr_kind = ExprKind::FromFunction;
        scope.lateral_active = true;
        let result =
            self.function_ref_inner(scope, funcs, ordinality, alias, is_rowsfrom, location);
        scope.lateral_active = false;
        self.expr_kind = saved_kind;
        result
    }

    fn function_ref_inner(
        &mut self,
        scope: &mut Scope,
        funcs: Vec<FromFunc<'a>>,
        ordinality: bool,
        alias: Option<&'a FuncTableAlias<'a>>,
        is_rowsfrom: bool,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let (alias_name, column_aliases, alias_coldef, alias_coldef_location) =
            self.func_alias(alias)?;
        // Each function: its result, its name for the column, its column
        // definition list, and the pg_proc row when it is one.
        let mut resolved: Vec<ResolvedFromFunc<'a>> = Vec::new();
        for f in &funcs {
            // A special expression is not a call: `transformRangeFunction`
            // analyses it with the ordinary expression walker, and
            // `FigureColname` has already named it.
            let site = match f.call {
                FromFuncCall::Application(site) => site,
                #[cfg(feature = "since-pg16")]
                FromFuncCall::JsonAggregate(aggregate) => {
                    // PostgreSQL refuses an aggregate here, unless it belongs
                    // to an outer query.
                    self.json_aggregate_func(scope, aggregate, f.location)?;
                    return Err(unsupported(
                        "an outer query's aggregate in FROM",
                        Some(f.location..f.location),
                    ));
                }
                FromFuncCall::Special(e) => {
                    let srf_before = self.last_srf;
                    let typed = self.expr(scope, e)?;
                    if self.last_srf != srf_before && self.last_srf != Some(f.location) {
                        return Err(Diagnostic::new(
                            "0A000",
                            "set-returning functions must appear at top level of FROM",
                        )
                        .at(self.last_srf.unwrap_or(f.location))
                        .into());
                    }
                    if f.coldef.is_some() && alias_coldef.is_some() {
                        return Err(Diagnostic::new(
                            "42601",
                            "multiple column definition lists are not allowed for the same function",
                        )
                        .at(alias_coldef_location.unwrap_or(location))
                        .into());
                    }
                    resolved.push(ResolvedFromFunc {
                        ty: typed.ty,
                        typmod: typed.typmod,
                        funcname: f.name.name.clone(),
                        coldef: f.coldef.clone(),
                        coldef_location: f.coldef_location,
                        func: None,
                        actual: Vec::new(),
                        location: f.location,
                    });
                    continue;
                }
            };
            let app = self.get(site);
            // UNNEST(a, b, ...) is ROWS FROM(unnest(a), unnest(b), ...).
            if f.name.schema.is_none()
                && f.name.name == "unnest"
                && f.coldef.is_none()
                && let FunctionCallApplication::Args(args) = app
                && let args = self.get(args)
                && args.order_by.is_none()
                && self.list(&args.args).len() > 1
            {
                for arg in self.list(&args.args) {
                    let FuncArg::Plain(e) = self.get(arg) else {
                        return Err(unsupported("named argument", Some(f.location..f.location)));
                    };
                    let srf_before = self.last_srf;
                    let typed = self.expr(scope, e)?;
                    let unnest = ObjectName {
                        schema: Some("pg_catalog".to_owned()),
                        name: "unnest".to_owned(),
                    };
                    let r = self.resolver.parse_func(
                        &unnest,
                        std::slice::from_ref(&typed),
                        &[],
                        f.location,
                        None,
                        Decoration::default(),
                    )?;
                    let ResolvedFunc::Function {
                        func,
                        rettype,
                        retset,
                        declared,
                    } = r
                    else {
                        return Err(unsupported("UNNEST form", Some(f.location..f.location)));
                    };
                    if typed.ty != declared[0] {
                        let (_, steps) = self.coercer().coerce_type(
                            &typed,
                            declared[0],
                            -1,
                            CoercionContext::Implicit,
                        )?;
                        self.record_coercions(e, steps);
                    }
                    if retset {
                        if self.last_srf != srf_before {
                            return Err(Diagnostic::new(
                                "0A000",
                                "set-returning functions must appear at top level of FROM",
                            )
                            .at(self.last_srf.unwrap_or(f.location))
                            .into());
                        }
                        self.last_srf = Some(f.location);
                    }
                    let actual = if self.types().is_unknown(typed.ty) {
                        declared[0]
                    } else {
                        typed.ty
                    };
                    resolved.push(ResolvedFromFunc {
                        ty: rettype,
                        typmod: -1,
                        funcname: "unnest".to_owned(),
                        coldef: None,
                        coldef_location: None,
                        func: Some(func),
                        actual: vec![actual],
                        location: f.location,
                    });
                }
                continue;
            }
            let srf_before = self.last_srf;
            let typed = self.call(
                scope,
                CallSite::From(site),
                f.name.clone(),
                app,
                None,
                None,
                None,
                false,
                f.location,
            )?;
            if self.last_srf != srf_before && self.last_srf != Some(f.location) {
                return Err(Diagnostic::new(
                    "0A000",
                    "set-returning functions must appear at top level of FROM",
                )
                .at(self.last_srf.unwrap_or(f.location))
                .into());
            }
            if f.coldef.is_some() && alias_coldef.is_some() {
                return Err(Diagnostic::new(
                    "42601",
                    "multiple column definition lists are not allowed for the same function",
                )
                .at(alias_coldef_location.unwrap_or(location))
                .into());
            }
            let (func, declared) = self
                .resolved_function(CallSite::From(site))
                .map_or((None, Vec::new()), |r| {
                    (Some(r.function), r.declared.clone())
                });
            let mut actual = Vec::new();
            for (i, arg) in self.call_arg_types(app).into_iter().enumerate() {
                match arg {
                    Some(t) if !self.types().is_unknown(t) => actual.push(t),
                    _ => match declared.get(i) {
                        Some(d) => actual.push(*d),
                        None => break,
                    },
                }
            }
            // Defaulted arguments take their declared types.
            actual.extend(declared.iter().skip(actual.len()).copied());
            resolved.push(ResolvedFromFunc {
                ty: typed.ty,
                typmod: typed.typmod,
                funcname: f.name.name.clone(),
                coldef: f.coldef.clone(),
                coldef_location: f.coldef_location,
                func,
                actual,
                location: f.location,
            });
        }
        if let Some(cd) = alias_coldef {
            let at = alias_coldef_location.unwrap_or(location);
            if resolved.len() != 1 {
                return Err(if is_rowsfrom {
                    Diagnostic::new(
                        "42601",
                        "ROWS FROM() with multiple functions cannot have a column definition list",
                    )
                    .hint("Put a separate column definition list for each function inside ROWS FROM().")
                    .at(at)
                    .into()
                } else {
                    Diagnostic::new(
                        "42601",
                        "UNNEST() with multiple arguments cannot have a column definition list",
                    )
                    .hint("Use separate UNNEST() calls inside ROWS FROM(), and attach a column definition list to each one.")
                    .at(at)
                    .into()
                });
            }
            if ordinality {
                return Err(Diagnostic::new(
                    "42601",
                    "WITH ORDINALITY cannot be used with a column definition list",
                )
                .hint("Put the column definition list inside ROWS FROM().")
                .at(at)
                .into());
            }
            resolved[0].coldef = Some(cd);
            resolved[0].coldef_location = alias_coldef_location;
        }
        let nfuncs = resolved.len();
        let mut columns: Vec<(String, TypeRef, Typmod)> = Vec::new();
        for r in &resolved {
            let class = self.result_class(r);
            let coldef_at = r.coldef_location.unwrap_or(r.location);
            if let Some(cd) = &r.coldef {
                match class {
                    ResultClass::Record => {
                        for def in cd {
                            self.refuse_setof_column(def.type_name, &def.name, def.location)?;
                            let tn = self.type_name(def.type_name)?;
                            let (ty, typmod) = self.typenames.resolve(&tn)?;
                            columns.push((def.name.clone(), ty, typmod));
                        }
                    }
                    ResultClass::Composite(_) => {
                        let message = if self.types().pseudo(r.ty) == Some(&PseudoType::Record) {
                            "a column definition list is redundant for a function with OUT parameters"
                        } else {
                            "a column definition list is redundant for a function returning a named composite type"
                        };
                        return Err(Diagnostic::new("42601", message).at(coldef_at).into());
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            "42601",
                            "a column definition list is only allowed for functions returning \"record\"",
                        )
                        .at(coldef_at)
                        .into());
                    }
                }
                continue;
            }
            match class {
                ResultClass::Record => {
                    return Err(Diagnostic::new(
                        "42601",
                        "a column definition list is required for functions returning \"record\"",
                    )
                    .at(r.location)
                    .into());
                }
                ResultClass::Composite(fields) => columns.extend(fields),
                ResultClass::Scalar => {
                    // chooseScalarFunctionAlias
                    let out_name = r.func.and_then(|f| {
                        let proc = &self.catalog()[f];
                        let outs: Vec<_> = proc
                            .arguments
                            .iter()
                            .filter(|a| {
                                matches!(a.mode, ArgMode::Out | ArgMode::InOut | ArgMode::Table)
                            })
                            .collect();
                        match outs.as_slice() {
                            [only] => only
                                .name
                                .as_ref()
                                .map(|n| n.to_string())
                                .filter(|n| !n.is_empty()),
                            _ => None,
                        }
                    });
                    let name = match (out_name, &alias_name) {
                        (Some(n), _) => n,
                        (None, Some(a)) if nfuncs == 1 => a.clone(),
                        _ => r.funcname.clone(),
                    };
                    columns.push((name, r.ty, r.typmod));
                }
                ResultClass::Other => {
                    return Err(Diagnostic::new(
                        "42804",
                        format!(
                            "function \"{}\" in FROM has unsupported return type {}",
                            r.funcname,
                            self.types().format(r.ty)
                        ),
                    )
                    .at(r.location)
                    .into());
                }
            }
        }
        if ordinality {
            columns.push((
                "ordinality".to_owned(),
                self.types().builtin(Builtin::Int8),
                -1,
            ));
        }
        let eref_name = alias_name
            .clone()
            .unwrap_or_else(|| resolved[0].funcname.clone());
        // buildRelationAliases: aliases rename the live columns in order.
        let live = columns.iter().filter(|c| !c.0.is_empty()).count();
        if column_aliases.len() > live {
            return Err(Diagnostic::new(
                "42P10",
                format!(
                    "table \"{eref_name}\" has {live} columns available but {} columns specified",
                    column_aliases.len()
                ),
            )
            .into());
        }
        let mut aliases = column_aliases.into_iter();
        let mut colnames = Vec::with_capacity(columns.len());
        let mut coltypes = Vec::with_capacity(columns.len());
        for (name, ty, typmod) in columns {
            if name.is_empty() {
                colnames.push(name);
            } else {
                colnames.push(aliases.next().unwrap_or(name));
            }
            coltypes.push((ty, typmod));
        }
        // makeWholeRowVar: a single composite-returning function gives its
        // type to a whole-row reference.
        let row_type = if nfuncs == 1 && !ordinality {
            let r = &resolved[0];
            self.types()
                .pseudo(r.ty)
                .is_none()
                .then(|| self.types().base_type(r.ty))
                .filter(|t| matches!(self.catalog()[*t].kind, TypeKind::Composite(_)))
                .map(|_| r.ty)
        } else {
            None
        };
        scope.rtable.push(crate::relation::RangeTableEntry {
            kind: RteKind::Function {
                columns: coltypes,
                row_type,
            },
            alias: alias_name,
            eref_name,
            colnames,
            location,
            composite_only: false,
        });
        let item = NamespaceItem::plain(scope.rtable.len());
        Ok((item.clone(), vec![item]))
    }

    /// A `table_alias` with its optional column list.
    fn table_alias(
        &self,
        alias: Option<&'a TableAlias<'a>>,
    ) -> Result<(Option<String>, Vec<String>)> {
        let Some(a) = alias else {
            return Ok((None, Vec::new()));
        };
        let (name, columns) = match self.get(a) {
            TableAlias::WithAs(w) => {
                let w = self.get(w);
                (&w.name, w.columns.as_ref())
            }
            TableAlias::Bare(b) => {
                let b = self.get(b);
                (&b.name, b.columns.as_ref())
            }
        };
        let (name, _) = self.col_id(name)?;
        let mut cols = Vec::new();
        if let Some(c) = columns {
            for id in self.list(&self.get(c).0) {
                cols.push(self.col_id(id)?.0);
            }
        }
        Ok((Some(name), cols))
    }

    /// `transformRangeTableFunc` for XMLTABLE: the row and document
    /// expressions, the columns with their types, paths and defaults, and
    /// the namespaces; then `addRangeTableEntryForTableFunc`.
    /// `transformJsonTable`: the document expression, the path, the
    /// PASSING arguments and each column as the SQL/JSON query function it
    /// stands for; the columns of a level come before those of its NESTED
    /// paths.
    #[cfg(feature = "since-pg17")]
    fn json_table_ref(
        &mut self,
        scope: &mut Scope,
        j: &'a JsonTableRef<'a>,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let j = self.get(j);
        let inner = self.get(&self.get(&j.table).inner);
        // The top-level ON ERROR takes EMPTY [ARRAY] or ERROR only.
        if let Some(ref b) = inner.on_error
            && !matches!(
                self.get(&self.get(b).behavior),
                JsonBehavior::Error | JsonBehavior::Empty | JsonBehavior::EmptyArray
            )
        {
            return Err(Diagnostic::new("42601", "invalid ON ERROR behavior")
                .detail(
                    "Only EMPTY [ ARRAY ] or ERROR is allowed in the top-level ON ERROR clause.",
                )
                .at(self.span(&b).start)
                .into());
        }
        // CheckDuplicateColumnOrPathNames, with the root path name first.
        let mut names: Vec<String> = Vec::new();
        match inner.path_name {
            Some(ref n) => names.push(self.col_id(&self.get(n).name)?.0),
            None => names.push("json_table_path_0".to_owned()),
        }
        self.json_table_names(&inner.column_list, &mut names)?;
        let mut lscope = scope.clone();
        lscope.lateral_active = true;
        let saved_kind = self.expr_kind;
        self.expr_kind = ExprKind::FromFunction;
        let result = self.json_table_body(&lscope, inner);
        self.expr_kind = saved_kind;
        let columns = result?;
        let (alias_name, column_aliases) = self.table_alias(j.alias.as_ref())?;
        let eref_name = alias_name
            .clone()
            .unwrap_or_else(|| "json_table".to_owned());
        if column_aliases.len() > columns.len() {
            return Err(Diagnostic::new(
                "42P10",
                format!(
                    "JSON_TABLE function has {} columns available but {} columns specified",
                    columns.len(),
                    column_aliases.len()
                ),
            )
            .into());
        }
        let mut aliases = column_aliases.into_iter();
        let mut colnames = Vec::with_capacity(columns.len());
        let mut coltypes = Vec::with_capacity(columns.len());
        for (name, ty, typmod) in columns {
            colnames.push(aliases.next().unwrap_or(name));
            coltypes.push((ty, typmod));
        }
        scope.rtable.push(crate::relation::RangeTableEntry {
            kind: RteKind::Function {
                columns: coltypes,
                row_type: None,
            },
            alias: alias_name,
            eref_name,
            colnames,
            location,
            composite_only: false,
        });
        let item = NamespaceItem::plain(scope.rtable.len());
        Ok((item.clone(), vec![item]))
    }

    /// Every column name and written path name of a JSON_TABLE, each once.
    #[cfg(feature = "since-pg17")]
    fn json_table_names(
        &self,
        list: &'a JsonTableColumnList<'a>,
        names: &mut Vec<String>,
    ) -> Result<()> {
        for col in self.refs(&self.get(list).list) {
            match self.get(col) {
                JsonTableColumn::Nested(n) => {
                    let n = self.get(n);
                    if let Some(pn) = &n.as_name {
                        let (name, at) = self.col_id(&self.get(pn).name)?;
                        if names.contains(&name) {
                            return Err(Diagnostic::new(
                                "42712",
                                format!("duplicate JSON_TABLE column or path name: {name}"),
                            )
                            .at(at)
                            .into());
                        }
                        names.push(name);
                    }
                    self.json_table_names(&n.columns, names)?;
                }
                JsonTableColumn::Valued(v) => {
                    let (name, _) = self.col_id(&self.get(v).name)?;
                    if names.contains(&name) {
                        return Err(Diagnostic::new(
                            "42712",
                            format!("duplicate JSON_TABLE column or path name: {name}"),
                        )
                        .at(self.span(&col).start)
                        .into());
                    }
                    names.push(name);
                }
            }
        }
        Ok(())
    }

    /// The document, root path and PASSING arguments of a JSON_TABLE, then
    /// its columns.
    #[cfg(feature = "since-pg17")]
    fn json_table_body(
        &mut self,
        lscope: &Scope,
        inner: &'a JsonTableInner<'a>,
    ) -> Result<Vec<(String, TypeRef, Typmod)>> {
        // The path is a string constant, which can be in parentheses: the
        // parser refuses everything else.
        let mut path = self.get(&inner.path);
        while let Expr::Parenthesized(parens) = path {
            path = self.get(&self.get(parens).expr);
        }
        let jsonb = self.types().builtin(Builtin::Jsonb);
        let context_format = self.json_table_format(inner.context_format.as_ref())?;
        self.json_value_expr_formatted(
            lscope,
            "JSON_TABLE",
            &inner.context,
            context_format,
            JsonFormatKind::Jsonb,
            Some(jsonb),
            false,
        )?;
        let path_t = self.expr(lscope, path)?;
        let jsonpath = self.types().builtin(Builtin::Jsonpath);
        if let Some((_, steps)) = self.coercer().coerce_to_target_type(
            &path_t,
            jsonpath,
            -1,
            CoercionContext::Explicit,
        )? {
            self.record_coercions(path, steps);
        }
        if let Some(p) = &inner.passing {
            for arg in self.refs(&self.get(p).args) {
                let arg = self.get(arg);
                self.json_value_expr(
                    lscope,
                    "JSON_TABLE",
                    &arg.value,
                    arg.format.as_ref(),
                    JsonFormatKind::Jsonb,
                    None,
                    true,
                )?;
            }
        }
        let mut columns = Vec::new();
        self.json_table_columns(
            lscope,
            &inner.column_list,
            inner.passing.as_ref(),
            &mut columns,
        )?;
        Ok(columns)
    }

    /// `transformJsonTableColumns` for one level: its own columns, then
    /// the columns of each NESTED path.
    #[cfg(feature = "since-pg17")]
    fn json_table_columns(
        &mut self,
        lscope: &Scope,
        list: &'a JsonTableColumnList<'a>,
        passing: Option<&'a JsonPassing<'a>>,
        columns: &mut Vec<(String, TypeRef, Typmod)>,
    ) -> Result<()> {
        let cols = self.refs(&self.get(list).list);
        let mut ordinality_found = false;
        for col in &cols {
            let JsonTableColumn::Valued(v) = self.get(*col) else {
                continue;
            };
            let v = self.get(v);
            let (name, _) = self.col_id(&v.name)?;
            let at = self.span(col).start;
            match self.get(&v.kind) {
                JsonTableColumnKind::Ordinality(_) => {
                    if ordinality_found {
                        return Err(Diagnostic::new(
                            "42601",
                            "only one FOR ORDINALITY column is allowed",
                        )
                        .at(at)
                        .into());
                    }
                    ordinality_found = true;
                    columns.push((name, self.types().builtin(Builtin::Int4), -1));
                }
                JsonTableColumnKind::Typed(tc) => {
                    let tc = self.get(tc);
                    let (exists, format, wrapper, quotes, on_empty, on_error) = match self
                        .get(&tc.tail)
                    {
                        JsonTableTypedTail::Exists(e) => {
                            let e = self.get(e);
                            let on_error = e.on_error.as_ref().map(|e| self.json_on_error(e));
                            (true, None, None, None, None, on_error)
                        }
                        JsonTableTypedTail::Regular(r) => {
                            let r = self.get(r);
                            let (on_empty, on_error) = self.json_behaviors(r.on_behavior.as_ref());
                            (
                                false,
                                r.format.as_ref(),
                                r.wrapper.as_ref(),
                                r.quotes.as_ref(),
                                on_empty,
                                on_error,
                            )
                        }
                    };
                    let op = if exists {
                        JsonOp::Exists
                    } else if format.is_some() || quotes.is_some() || wrapper.is_some() {
                        JsonOp::Query
                    } else {
                        // A regular column of a composite type is formatted.
                        let tn = self.type_name(&tc.ty)?;
                        let (ty, _) = self.typenames.resolve(&tn)?;
                        if self.json_composite_type(ty) {
                            JsonOp::Query
                        } else {
                            JsonOp::Value
                        }
                    };
                    let parts = JsonFuncParts {
                        context: JsonContext::Typed,
                        path: None,
                        passing,
                        returning: JsonReturningSpec::Column(&tc.ty, format),
                        wrapper,
                        quotes,
                        on_empty,
                        on_error,
                        column: Some(name.clone()),
                    };
                    let t = self.json_func(lscope, op, &parts, at)?;
                    columns.push((name, t.ty, t.typmod));
                }
            }
        }
        for col in &cols {
            if let JsonTableColumn::Nested(n) = self.get(*col) {
                let n = self.get(n);
                self.json_table_columns(lscope, &n.columns, passing, columns)?;
            }
        }
        Ok(())
    }

    /// `isCompositeType` of parse_jsontable.c: json, jsonb, record, an
    /// array, a composite type, or a domain over one of those.
    #[cfg(feature = "since-pg17")]
    fn json_composite_type(&self, ty: TypeRef) -> bool {
        let types = self.types();
        let base = types.base_type(ty);
        types.is(base, Builtin::Json)
            || types.is(base, Builtin::Jsonb)
            || types.is(base, Builtin::Record)
            || types.element_type(base).is_some()
            || matches!(
                self.catalog()[base].kind,
                pgtk_catalog::TypeKind::Composite(_)
            )
    }

    /// `ROWS FROM (...)`, which is `LATERAL` whether or not it says so, as
    /// every function in `FROM` is.
    fn rows_from_ref(
        &mut self,
        scope: &mut Scope,
        r: &'a RowsFromRef<'a>,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let r = self.get(r);
        let mut funcs = Vec::new();
        for item in self.list(&self.get(&r.items).0) {
            let item = self.get(item);
            let coldef = item.coldef.as_ref();
            funcs.push(match self.get(&item.func) {
                RowsFromFunc::Func(f) => self.function_item(f, coldef)?,
                RowsFromFunc::Special(e) => self.special_function_item(e, coldef)?,
                #[cfg(feature = "since-pg16")]
                RowsFromFunc::JsonAggregate(a) => self.json_aggregate_item(a, coldef)?,
            });
        }
        self.function_ref(scope, funcs, r.ordinality, r.alias.as_ref(), true, location)
    }

    /// A special form in `FROM`.
    fn special_func_ref(
        &mut self,
        scope: &mut Scope,
        r: &'a SpecialFuncTableRef<'a>,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let r = self.get(r);
        let func = self.special_table_func(&r.func)?;
        self.function_ref(
            scope,
            vec![func],
            r.ordinality,
            r.alias.as_ref(),
            false,
            location,
        )
    }

    fn xml_table_ref(
        &mut self,
        scope: &mut Scope,
        x: &'a XmlTableRef<'a>,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let x = self.get(x);
        let inner = self.get(&self.get(&x.table).inner);
        let mut lscope = scope.clone();
        lscope.lateral_active = true;
        let saved_kind = self.expr_kind;
        self.expr_kind = ExprKind::FromFunction;
        let text = self.types().builtin(Builtin::Text);
        let xml = self.types().builtin(Builtin::Xml);
        let t = self.expr(&lscope, &inner.row_expr)?;
        self.coerce_to_specific_type(&inner.row_expr, &t, text, "XMLTABLE")?;
        let doc = &self.get(&inner.passing).doc;
        let t = self.expr(&lscope, doc)?;
        self.coerce_to_specific_type(doc, &t, xml, "XMLTABLE")?;
        let mut columns: Vec<(String, TypeRef, Typmod)> = Vec::new();
        let mut ordinality_seen = false;
        for col in self.refs(&self.get(&inner.column_list).0) {
            let c = self.get(col);
            let (name, at) = self.col_id(&c.name)?;
            let (ty, typmod) = match self.get(&c.kind) {
                XmlTableColumnKind::Ordinality(_) => {
                    if ordinality_seen {
                        return Err(Diagnostic::new(
                            "42601",
                            "only one FOR ORDINALITY column is allowed",
                        )
                        .at(at)
                        .into());
                    }
                    ordinality_seen = true;
                    (self.types().builtin(Builtin::Int4), -1)
                }
                XmlTableColumnKind::Typed(tc) => {
                    let tc = self.get(tc);
                    self.refuse_setof_column(&tc.ty, &name, at)?;
                    let tn = self.type_name(&tc.ty)?;
                    let (ty, typmod) = self.typenames.resolve(&tn)?;
                    let (path, default) =
                        self.xmltable_column_options(self.refs(&tc.options), &name)?;
                    if let Some(e) = path {
                        let t = self.expr(&lscope, e)?;
                        self.coerce_to_specific_type(e, &t, text, "XMLTABLE")?;
                    }
                    if let Some(e) = default {
                        let t = self.expr(&lscope, e)?;
                        // coerce_to_specific_type_typmod
                        match self.coercer().coerce_to_target_type(
                            &t,
                            ty,
                            typmod,
                            CoercionContext::Assignment,
                        )? {
                            Some((_, steps)) => self.record_coercions(e, steps),
                            None => {
                                return Err(Diagnostic::new(
                                    "42804",
                                    format!(
                                        "argument of XMLTABLE must be type {}, not type {}",
                                        self.types().format(ty),
                                        self.types().format(t.ty)
                                    ),
                                )
                                .at(t.location)
                                .into());
                            }
                        }
                    }
                    (ty, typmod)
                }
            };
            if columns.iter().any(|(n, _, _)| *n == name) {
                return Err(Diagnostic::new(
                    "42601",
                    format!("column name \"{name}\" is not unique"),
                )
                .at(at)
                .into());
            }
            columns.push((name, ty, typmod));
        }
        if let Some(ns) = &inner.namespaces {
            let mut names: Vec<String> = Vec::new();
            let mut default_seen = false;
            for item in self.refs(&self.get(ns).items) {
                let at = self.span(item).start;
                match self.get(item) {
                    XmlNamespaceItem::Default(d) => {
                        let uri = &self.get(d).uri;
                        let t = self.expr(&lscope, uri)?;
                        self.coerce_to_specific_type(uri, &t, text, "XMLTABLE")?;
                        if default_seen {
                            return Err(Diagnostic::new(
                                "42601",
                                "only one default namespace is allowed",
                            )
                            .at(at)
                            .into());
                        }
                        default_seen = true;
                    }
                    XmlNamespaceItem::Named(n) => {
                        let n = self.get(n);
                        let t = self.expr(&lscope, &n.uri)?;
                        self.coerce_to_specific_type(&n.uri, &t, text, "XMLTABLE")?;
                        let (prefix, _) = self.alias_name(&n.prefix)?;
                        if names.contains(&prefix) {
                            return Err(Diagnostic::new(
                                "42601",
                                format!("namespace name \"{prefix}\" is not unique"),
                            )
                            .at(at)
                            .into());
                        }
                        names.push(prefix);
                    }
                }
            }
        }
        self.expr_kind = saved_kind;
        let (alias_name, column_aliases) = self.table_alias(x.alias.as_ref())?;
        let eref_name = alias_name.clone().unwrap_or_else(|| "xmltable".to_owned());
        if column_aliases.len() > columns.len() {
            return Err(Diagnostic::new(
                "42P10",
                format!(
                    "XMLTABLE function has {} columns available but {} columns specified",
                    columns.len(),
                    column_aliases.len()
                ),
            )
            .into());
        }
        let mut aliases = column_aliases.into_iter();
        let mut colnames = Vec::with_capacity(columns.len());
        let mut coltypes = Vec::with_capacity(columns.len());
        for (name, ty, typmod) in columns {
            colnames.push(aliases.next().unwrap_or(name));
            coltypes.push((ty, typmod));
        }
        scope.rtable.push(crate::relation::RangeTableEntry {
            kind: RteKind::Function {
                columns: coltypes,
                row_type: None,
            },
            alias: alias_name,
            eref_name,
            colnames,
            location,
            composite_only: false,
        });
        let item = NamespaceItem::plain(scope.rtable.len());
        Ok((item.clone(), vec![item]))
    }

    /// The recorded type of each argument of a call.
    fn call_arg_types(&self, application: &'a FunctionCallApplication<'a>) -> Vec<Option<TypeRef>> {
        let (items, _, _) = self.call_items(application);
        items
            .iter()
            .map(|a| {
                let e = match self.get(*a) {
                    FuncArg::Plain(e) => self.get(e),
                    FuncArg::Named(n) => self.get(&self.get(n).value),
                };
                self.analysis.expr_types.get(e).map(|t| t.ty)
            })
            .collect()
    }

    /// `get_expr_result_type` for a function in FROM.
    fn result_class(&self, r: &ResolvedFromFunc<'a>) -> ResultClass {
        let catalog = self.catalog();
        let types = self.types();
        if let Some(func) = r.func {
            let proc = &catalog[func];
            let outs: Vec<&pgtk_catalog::Argument> = proc
                .arguments
                .iter()
                .filter(|a| matches!(a.mode, ArgMode::Out | ArgMode::InOut | ArgMode::Table))
                .collect();
            // build_function_result_tupdesc_t: OUT parameters make the
            // columns of a function declared to return record.
            if types.pseudo(proc.returns) == Some(&PseudoType::Record)
                && (outs.len() >= 2 || proc.kind == FunctionKind::Procedure)
            {
                let raw: Vec<TypeRef> = proc.input_arguments().map(|a| a.ty).collect();
                let actual: Vec<TypeRef> = if r.actual.len() == raw.len() {
                    r.actual.clone()
                } else {
                    raw.clone()
                };
                let mut fields = Vec::new();
                for (i, a) in outs.iter().enumerate() {
                    let name = a
                        .name
                        .as_ref()
                        .map(|n| n.to_string())
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| format!("column{}", i + 1));
                    let ty = if types.is_polymorphic(a.ty) {
                        // resolve_polymorphic_tupdesc
                        match self
                            .coercer()
                            .enforce_generic_type_consistency(&actual, &raw, a.ty, false)
                        {
                            Ok((resolved, _)) if !types.is_polymorphic(resolved) => resolved,
                            _ => return ResultClass::Record,
                        }
                    } else {
                        a.ty
                    };
                    fields.push((name, ty, -1));
                }
                return ResultClass::Composite(fields);
            }
        }
        let ty = r.ty;
        if let Some(p) = types.pseudo(ty) {
            return match p {
                PseudoType::Record => ResultClass::Record,
                PseudoType::Void | PseudoType::Cstring => ResultClass::Scalar,
                _ => ResultClass::Other,
            };
        }
        let base = types.base_type(ty);
        if let TypeKind::Composite(c) = &catalog[base].kind {
            let mut fields = Vec::new();
            match c.relation {
                Some(rel) => {
                    let rel = &catalog[rel];
                    let max = rel.columns.iter().map(|c| c.position).max().unwrap_or(0);
                    let placeholder = types.builtin(Builtin::Int4);
                    let mut all =
                        vec![(String::new(), placeholder, -1); usize::try_from(max).unwrap_or(0)];
                    for col in &rel.columns {
                        let i = usize::try_from(col.position - 1).expect("attnum >= 1");
                        all[i] = (col.name.to_string(), col.ty, col.typmod.0);
                    }
                    fields = all;
                }
                None => {
                    for f in &c.fields {
                        fields.push((f.name.to_string(), f.ty, f.typmod.0));
                    }
                }
            }
            return ResultClass::Composite(fields);
        }
        ResultClass::Scalar
    }

    /// `transformRangeSubselect` and `addRangeTableEntryForSubquery`.
    fn subquery_ref(
        &mut self,
        scope: &mut Scope,
        sub: &'a Subquery<'a>,
        alias: Option<&'a PlainTableAlias<'a>>,
        lateral: bool,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        let (alias_name, column_aliases) = self.plain_alias(alias)?;
        if alias_name.is_none() && self.settings.target_version() < TargetVersion::Pg16 {
            return Err(
                Diagnostic::new("42601", "subquery in FROM must have an alias")
                    .hint("For example, FROM (SELECT ...) [AS] foo.")
                    .at(location)
                    .into(),
            );
        }
        let saved_kind = self.expr_kind;
        self.expr_kind = ExprKind::FromSubselect;
        let target_list = self.subquery(scope, sub, lateral);
        self.expr_kind = saved_kind;
        let target_list = target_list?;
        self.relations
            .queries
            .sublink_is_entry(scope.rtable.len() + 1);
        let lock_refusal = self.lock_refusal.take();
        let columns: Vec<TargetEntry> = target_list.into_iter().filter(|t| !t.junk).collect();
        let eref_name = alias_name
            .clone()
            .unwrap_or_else(|| "unnamed_subquery".to_owned());
        if column_aliases.len() > columns.len() {
            return Err(Diagnostic::new(
                "42P10",
                format!(
                    "table \"{eref_name}\" has {} columns available but {} columns specified",
                    columns.len(),
                    column_aliases.len()
                ),
            )
            .into());
        }
        let mut colnames: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
        for (i, a) in column_aliases.into_iter().enumerate() {
            colnames[i] = a;
        }
        scope.rtable.push(crate::relation::RangeTableEntry {
            kind: RteKind::Subquery {
                columns,
                lock_refusal,
            },
            alias: alias_name.clone(),
            eref_name,
            colnames,
            location,
            composite_only: false,
        });
        let item = NamespaceItem {
            rel_visible: alias_name.is_some(),
            ..NamespaceItem::plain(scope.rtable.len())
        };
        Ok((item.clone(), vec![item]))
    }

    /// `transformFromClauseItem` for one table reference without joins.
    fn simple_table_ref(
        &mut self,
        scope: &mut Scope,
        base: &'a SimpleTableRef<'a>,
        location: usize,
    ) -> Result<(NamespaceItem, Vec<NamespaceItem>)> {
        {
            let (schema, name, inh, alias, tablesample) = match self.get(base) {
                SimpleTableRef::Named(named) => {
                    let named = self.get(named);
                    let (schema, name) = match self.get(&named.name) {
                        TableFunctionName::Name(n) => {
                            let word = match self.get(n) {
                                pgtk_sql::tokens::table_function_name::Text(t) => {
                                    self.plain_word(t)
                                }
                                pgtk_sql::tokens::table_function_name::Unicode(u) => {
                                    self.unicode_word(u)
                                }
                            };
                            (None, self.fold_word(word, word.start)?)
                        }
                        TableFunctionName::Qualified(q) => {
                            let q = self.get(q);
                            let (first, _) = self.col_id(&q.first)?;
                            let mut parts = vec![first, self.name_part(&q.second)?];
                            if let Some(ref third) = q.third {
                                parts.push(self.name_part(third)?);
                            }
                            if parts.len() > 2 {
                                return Err(unsupported(
                                    "catalog-qualified table name",
                                    Some(location..location),
                                ));
                            }
                            let name = parts.pop().expect("at least two parts");
                            (parts.pop(), name)
                        }
                    };
                    let (inh, alias, tablesample) = match named.tail.as_ref().map(|t| self.get(t)) {
                        None => (true, None, None),
                        Some(NamedTableRefTail::Alias(a)) => {
                            let a = self.get(a);
                            (true, Some(&a.alias), a.tablesample.as_ref())
                        }
                        Some(NamedTableRefTail::Sample(ts)) => (true, None, Some(ts)),
                        Some(NamedTableRefTail::Inherited(i)) => {
                            let i = self.get(i);
                            (true, i.alias.as_ref(), i.tablesample.as_ref())
                        }
                        Some(NamedTableRefTail::Function(t)) => {
                            let t = self.get(t);
                            let func = FromFunc {
                                call: FromFuncCall::Application(&t.application),
                                name: ObjectName { schema, name },
                                coldef: None,
                                coldef_location: None,
                                location,
                            };
                            return self.function_ref(
                                scope,
                                vec![func],
                                t.ordinality,
                                t.alias.as_ref(),
                                false,
                                location,
                            );
                        }
                    };
                    (schema, name, inh, alias, tablesample)
                }
                SimpleTableRef::Only(only) => {
                    let only = self.get(only);
                    let qn = match self.get(&only.name) {
                        OnlyRelationName::Parens(p) => &self.get(p).name,
                        OnlyRelationName::Plain(q) => q,
                    };
                    let mut parts = self.qualified_name_parts(qn)?;
                    if parts.len() > 2 {
                        return Err(unsupported(
                            "catalog-qualified table name",
                            Some(location..location),
                        ));
                    }
                    let name = parts.pop().expect("at least one part");
                    (
                        parts.pop(),
                        name,
                        false,
                        only.alias.as_ref(),
                        only.tablesample.as_ref(),
                    )
                }
                SimpleTableRef::ColName(c) => {
                    let c = self.get(c);
                    // A keyword usable as a table name; its spelling is the
                    // source text, folded.
                    let span = self.span(&c.name);
                    let raw = &self.source[span.clone()];
                    let name = self.fold(raw, span.start)?;
                    let (inh, alias, tablesample) = match c.tail.as_ref().map(|t| self.get(t)) {
                        None => (true, None, None),
                        Some(ColNameTableTail::Alias(a)) => {
                            let a = self.get(a);
                            (true, Some(&a.alias), a.tablesample.as_ref())
                        }
                        Some(ColNameTableTail::Sample(ts)) => (true, None, Some(ts)),
                        Some(ColNameTableTail::Inherited(i)) => {
                            let i = self.get(i);
                            (true, i.alias.as_ref(), i.tablesample.as_ref())
                        }
                    };
                    (None, name, inh, alias, tablesample)
                }
                SimpleTableRef::Paren(p) => {
                    return match self.get(p) {
                        ParenTableRef::Query(q) => {
                            let q = self.get(q);
                            let paren = self.span(&q.query).start;
                            let sub = &self.get(&q.query).inner;
                            self.subquery_ref(scope, sub, subquery_alias!(q.alias), false, paren)
                        }
                        ParenTableRef::Join(j) => {
                            let j = self.get(j);
                            self.paren_join_group(scope, &j.group, j.alias.as_ref())
                        }
                    };
                }
                SimpleTableRef::Lateral(l) => {
                    return match self.get(&self.get(l).body) {
                        LateralBody::Subquery(s) => {
                            let paren = self.span(s).start;
                            let s = self.get(s);
                            self.subquery_ref(
                                scope,
                                &s.query,
                                subquery_alias!(s.alias),
                                true,
                                paren,
                            )
                        }
                        LateralBody::Func(f) => {
                            let f = self.get(f);
                            let func = self.function_item(&f.func, None)?;
                            self.function_ref(
                                scope,
                                vec![func],
                                f.ordinality,
                                f.alias.as_ref(),
                                false,
                                location,
                            )
                        }
                        LateralBody::RowsFrom(r) => self.rows_from_ref(scope, r, location),
                        LateralBody::SpecialFunc(r) => self.special_func_ref(scope, r, location),
                        // XMLTABLE is LATERAL whether or not it says so.
                        LateralBody::XmlTable(x) => self.xml_table_ref(scope, x, location),
                        // JSON_TABLE is LATERAL whether or not it says so.
                        #[cfg(feature = "since-pg17")]
                        LateralBody::JsonTable(j) => self.json_table_ref(scope, j, location),
                    };
                }
                SimpleTableRef::XmlTable(x) => {
                    return self.xml_table_ref(scope, x, location);
                }
                #[cfg(feature = "since-pg17")]
                SimpleTableRef::JsonTable(j) => {
                    return self.json_table_ref(scope, j, location);
                }
                SimpleTableRef::RowsFrom(r) => return self.rows_from_ref(scope, r, location),
                SimpleTableRef::LongFunction(r) => {
                    // `DeconstructQualifiedName`: a function name has at most
                    // three parts.
                    let name = self.get(&self.get(r).name);
                    let (first, _) = self.col_id(&name.first)?;
                    let mut parts = vec![
                        first,
                        self.name_part(&name.second)?,
                        self.name_part(&name.third)?,
                        self.name_part(&name.fourth)?,
                    ];
                    for part in self.list(&name.more) {
                        parts.push(self.name_part(part)?);
                    }
                    return Err(Diagnostic::new(
                        "42601",
                        format!(
                            "improper qualified name (too many dotted names): {}",
                            parts.join(".")
                        ),
                    )
                    .at(location)
                    .into());
                }
                SimpleTableRef::KeywordFunc(r) => {
                    let r = self.get(r);
                    let name = r.name.as_str();
                    let t = self.get(&r.tail);
                    let func = FromFunc {
                        call: FromFuncCall::Application(&t.application),
                        name: ObjectName {
                            schema: None,
                            name: name.to_owned(),
                        },
                        coldef: None,
                        coldef_location: None,
                        location,
                    };
                    return self.function_ref(
                        scope,
                        vec![func],
                        t.ordinality,
                        t.alias.as_ref(),
                        false,
                        location,
                    );
                }
                SimpleTableRef::SpecialFunc(r) => {
                    return self.special_func_ref(scope, r, location);
                }
            };
            let (alias_name, column_aliases) = self.plain_alias(alias)?;
            // getNSItemForSpecialRelationTypes: an unqualified name may be a
            // WITH query.
            let result = if schema.is_none()
                && let Some((levelsup, index)) = self.scan_cte(scope, &name)
            {
                self.cte_ref(scope, levelsup, index, alias_name, column_aliases, location)?
            } else {
                let rt_index = self.relations.add_range_table_entry(
                    scope,
                    schema.as_deref(),
                    &name,
                    alias_name.as_deref(),
                    &column_aliases,
                    inh,
                    location,
                )?;
                let item = NamespaceItem::plain(rt_index);
                (item.clone(), vec![item])
            };
            if let Some(ts) = tablesample {
                self.tablesample(scope, result.0.rt_index, ts)?;
            }
            Ok(result)
        }
    }

    fn name_part(
        &self,
        handle: &'a pgtk_sql::ast::shared::expr::FuncCallNamePart<'a>,
    ) -> Result<String> {
        let span = self.span(handle);
        let raw = self.source[span.clone()].trim_start_matches('.').trim();
        self.fold(raw, span.start)
    }

    /// gram.y `xmltable_column_el`: the `PATH` and `DEFAULT` expressions of
    /// a typed column, with its checks for a repeated option. An option
    /// named by an identifier counts when its folded name is `path` or
    /// `default`; pgtk-sql rejects any other name.
    fn xmltable_column_options(
        &self,
        options: Vec<&'a XmlTableColumnOption<'a>>,
        column: &str,
    ) -> Result<XmlColumnExprs<'a>> {
        let mut path = None;
        let mut default = None;
        let mut nullability_seen = false;
        for option in self.list(&options) {
            let at = self.span(option).start;
            let (is_path, value) = match self.get(*option) {
                #[cfg(feature = "since-pg17")]
                XmlTableColumnOption::Path(e) => (true, e),
                XmlTableColumnOption::Default(e) => (false, e),
                XmlTableColumnOption::Named(n) => {
                    let n = self.get(n);
                    let word = match self.get(&n.name) {
                        pgtk_sql::tokens::literal::IdentOnly::Text(t) => self.plain_word(t),
                        pgtk_sql::tokens::literal::IdentOnly::Unicode(u) => self.unicode_word(u),
                    };
                    let name = self.fold_word_name(word).ok();
                    (name.as_deref() == Some("path"), &n.value)
                }
                XmlTableColumnOption::NotNull | XmlTableColumnOption::Null => {
                    if nullability_seen {
                        return Err(Diagnostic::new(
                            "42601",
                            format!(
                                "conflicting or redundant NULL / NOT NULL declarations for column \"{column}\""
                            ),
                        )
                        .at(at)
                        .into());
                    }
                    nullability_seen = true;
                    continue;
                }
            };
            let (slot, message) = if is_path {
                (&mut path, "only one PATH value per column is allowed")
            } else {
                (&mut default, "only one DEFAULT value is allowed")
            };
            if slot.is_some() {
                return Err(Diagnostic::new("42601", message).at(at).into());
            }
            *slot = Some(value);
        }
        Ok((path.map(|v| self.get(v)), default.map(|v| self.get(v))))
    }

    fn col_label(&self, handle: &'a pgtk_sql::tokens::ColLabel<'a>) -> Result<String> {
        let word = match self.get(handle) {
            pgtk_sql::tokens::ColLabel::Text(t) => self.plain_word(t),
            pgtk_sql::tokens::ColLabel::Unicode(u) => self.unicode_word(u),
        };
        self.fold_word(word, word.start)
    }

    // ----- target list -----

    fn target_item(
        &mut self,
        scope: &Scope,
        item: &'a SelectItem<'a>,
        out: &mut Vec<TargetEntry>,
    ) -> Result<()> {
        match self.get(item) {
            SelectItem::Star(_) => {
                let location = self.span(item).start;
                let mut entries = self.expand_all_tables(scope, location)?;
                for e in &mut entries {
                    e.location = location;
                }
                self.analysis.star_expansions.insert(item, entries.clone());
                out.extend(entries);
                Ok(())
            }
            SelectItem::Expr(e) => {
                let e = self.get(e);
                // `t.*` inside an expression item.
                if let Expr::QualRef(q_handle) = self.get(&e.expr)
                    && self.qref_star(q_handle)
                    && e.alias.is_none()
                {
                    let mut entries = self.expand_qualified_star(scope, q_handle)?;
                    let star_location = self.span(item).start;
                    for e in &mut entries {
                        e.location = star_location;
                    }
                    self.analysis.star_expansions.insert(item, entries.clone());
                    out.extend(entries);
                    return Ok(());
                }
                // `(SELECT ...).*`: ExpandRowReference of a sublink.
                if e.alias.is_none()
                    && let Expr::SubSelectIndirection(q) = self.get(&e.expr)
                    && matches!(
                        self.indirection_parts(&self.get(q).indirection).last(),
                        Some(IndirPart::Star)
                    )
                {
                    let at = self.span(&e.expr).start;
                    return Err(unsupported("row expansion of a subquery", Some(at..at)));
                }
                // `a[1].*` and `$1.*`: ExpandIndirectionStar.
                if e.alias.is_none() {
                    let parts = match self.get(&e.expr) {
                        Expr::ColumnRef(c) => {
                            self.column_ref_parts(self.get(c).indirection.as_deref())
                        }
                        Expr::PositionalParam(p) => {
                            self.opt_indirection_parts(self.get(p).indirection.as_ref())
                        }
                        _ => Vec::new(),
                    };
                    if let Some(IndirPart::Star) = parts.last() {
                        let at = self.span(&e.expr).start;
                        return Err(unsupported(
                            "row expansion of a subscripted column or a parameter",
                            Some(at..at),
                        ));
                    }
                }
                // `(expr).*`: ExpandRowReference.
                if e.alias.is_none()
                    && let Expr::Parenthesized(p) = self.get(&e.expr)
                {
                    let p = self.get(p);
                    let parts = self.opt_indirection_parts(p.indirection.as_ref());
                    if let Some(IndirPart::Star) = parts.last() {
                        let mut entries = self.expand_row_reference(
                            scope,
                            &e.expr,
                            &p.expr,
                            &parts[..parts.len() - 1],
                        )?;
                        let star_location = self.span(item).start;
                        for e in &mut entries {
                            e.location = star_location;
                        }
                        self.analysis.star_expansions.insert(item, entries.clone());
                        out.extend(entries);
                        return Ok(());
                    }
                }
                let typed = self.expr(scope, &e.expr)?;
                let name = match e.alias {
                    Some(ref alias) => match self.get(alias) {
                        Alias::WithAs(w) => {
                            let w = self.get(w);
                            self.alias_name(&w.name)?.0
                        }
                        Alias::Bare(b) => {
                            use pgtk_sql::tokens::literal::SelectBareAliasName;
                            let word = match self.get(b) {
                                SelectBareAliasName::Text(t) => self.plain_word(t),
                                SelectBareAliasName::Unicode(u) => self.unicode_word(u),
                            };
                            self.fold_word(word, word.start)?
                        }
                    },
                    None => self
                        .figure_colname(&e.expr)
                        .name
                        .unwrap_or_else(|| "?column?".to_owned()),
                };
                let origin = if matches!(typed.form, Form::Var) {
                    self.var_origin(scope, &e.expr)
                } else {
                    None
                };
                let fields = if self.types().is_record(typed.ty) {
                    self.record_shape(scope, &e.expr)
                } else {
                    None
                };
                let literal = match typed.form {
                    Form::Const { ref text, .. } if self.types().is_unknown(typed.ty) => {
                        text.clone()
                    }
                    _ => None,
                };
                out.push(TargetEntry {
                    collation_state: CollContext::new(),
                    collation: None,
                    name,
                    ty: typed.ty,
                    typmod: typed.typmod,
                    origin,
                    junk: false,
                    location: self.span(&e.expr).start,
                    fields,
                    literal,
                });
                Ok(())
            }
        }
    }

    /// `markTargetListOrigin`: the table column a target expression is,
    /// looking through parentheses and casts to the column's own type,
    /// which PostgreSQL leaves as the bare `Var`.
    fn var_origin(
        &self,
        scope: &Scope,
        expr: &'a Expr<'a>,
    ) -> Option<(pgtk_catalog::Handle<pgtk_catalog::Relation>, i16)> {
        if let Some(var) = self.analysis.vars.get(expr) {
            return self.origin_of(scope, var);
        }
        let unchanged = self
            .analysis
            .coercions
            .get(expr)
            .is_none_or(|steps| steps.is_empty());
        match self.get(expr) {
            Expr::Cast(inner, _) if unchanged => {
                let inner = self.get(inner);
                let inner_unchanged = self
                    .analysis
                    .coercions
                    .get(inner)
                    .is_none_or(|s| s.is_empty());
                inner_unchanged
                    .then(|| self.var_origin(scope, inner))
                    .flatten()
            }
            Expr::CastCall(c) if unchanged => {
                let value = self.get(&self.get(&self.get(c).inner).value);
                let inner_unchanged = self
                    .analysis
                    .coercions
                    .get(value)
                    .is_none_or(|s| s.is_empty());
                inner_unchanged
                    .then(|| self.var_origin(scope, value))
                    .flatten()
            }
            Expr::Parenthesized(p) => {
                let p = self.get(p);
                if !p.indirection.is_none() {
                    return None;
                }
                self.var_origin(scope, &p.expr)
            }
            _ => None,
        }
    }

    /// `ExpandAllTables`.
    fn expand_all_tables(&self, scope: &Scope, location: usize) -> Result<Vec<TargetEntry>> {
        let mut out = Vec::new();
        let mut found = false;
        for item in &scope.namespace {
            if !item.cols_visible {
                continue;
            }
            found = true;
            out.extend(self.expand_ns_item(scope, item, 0));
        }
        if !found {
            return Err(
                Diagnostic::new("42601", "SELECT * with no tables specified is not valid")
                    .at(location)
                    .into(),
            );
        }
        Ok(out)
    }

    /// `transformColumnRef` for `rel.col`: a column of the entry, or a
    /// field or function applied to its whole row.
    fn item_column(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        schema: Option<&str>,
        relname: &str,
        colname: &str,
        location: usize,
    ) -> Result<Typed> {
        let item =
            self.relations
                .refname_namespace_item(scope, &self.outer, schema, relname, location)?;
        let Some((levelsup, item)) = item else {
            return Err(self
                .relations
                .error_missing_rte(scope, &self.outer, schema, relname, location)
                .into());
        };
        let level = self.scope_at(scope, levelsup);
        if let Some(var) = self
            .relations
            .scan_ns_item_for_column(level, &item, levelsup, colname, location)?
        {
            if self.expr_kind == ExprKind::MergeWhen && var.varattno < 0 && var.varattno != -6 {
                return Err(Diagnostic::new(
                    "42P10",
                    format!("cannot use system column \"{colname}\" in MERGE WHEN condition"),
                )
                .at(location)
                .into());
            }
            self.analysis.vars.insert(handle, var);
            if var.levelsup > 0 {
                let outer_level = self.level() - var.levelsup;
                self.outer_vars.push(OuterRef {
                    level: outer_level,
                    kind: self.outer_kinds[outer_level],
                    var: Var { levelsup: 0, ..var },
                    levelsup: var.levelsup,
                    location,
                });
            }
            return Ok(Typed {
                ty: var.ty,
                typmod: var.typmod,
                form: Form::Var,
                location,
                returns_set: false,
            });
        }
        let row = self.whole_row(scope, levelsup, &item, None, location)?;
        self.field_select(
            scope,
            handle,
            &row,
            None,
            Some((levelsup, item)),
            colname,
            location,
        )
    }

    /// `transformWholeRowRef`: the row of an entry as one value. A table's
    /// row has its row type; any other is a `record` whose fields are the
    /// entry's columns.
    fn whole_row(
        &mut self,
        scope: &Scope,
        levelsup: usize,
        item: &NamespaceItem,
        handle: Option<&'a Expr<'a>>,
        location: usize,
    ) -> Result<Typed> {
        if let Some(h) = handle {
            self.whole_rows.insert(h, (levelsup, item.clone()));
        }
        let level = self.scope_at(scope, levelsup);
        let rte = &level.rtable[item.rt_index - 1];
        let record = self.types().builtin(Builtin::Record);
        let row_type = if item.using_alias.is_some() {
            None
        } else {
            match &rte.kind {
                RteKind::Relation { relation, .. } => self.catalog()[*relation].row_type,
                RteKind::Function { row_type, .. } => *row_type,
                _ => None,
            }
        };
        if let Some(ty) = row_type {
            if let RteKind::Relation { .. } = rte.kind {
                let var = Var {
                    varno: item.rt_index,
                    varattno: 0,
                    levelsup,
                    ty,
                    typmod: -1,
                };
                if let Some(h) = handle {
                    self.analysis.vars.insert(h, var);
                }
                if levelsup > 0 {
                    let outer_level = self.level() - levelsup;
                    self.outer_vars.push(OuterRef {
                        level: outer_level,
                        kind: self.outer_kinds[outer_level],
                        var: Var { levelsup: 0, ..var },
                        levelsup: var.levelsup,
                        location,
                    });
                }
                return Ok(Typed {
                    ty,
                    typmod: -1,
                    form: Form::Var,
                    location,
                    returns_set: false,
                });
            }
            return Ok(Typed {
                ty,
                typmod: -1,
                form: Form::Other,
                location,
                returns_set: false,
            });
        }
        // makeWholeRowVar: a function returning a scalar gives its one
        // column instead of a row.
        if let RteKind::Function { columns, .. } = &rte.kind
            && columns.len() == 1
            && rte.colnames.len() == 1
            && item.using_alias.is_none()
        {
            let var = self.relations.make_var(item.rt_index, rte, 1, levelsup);
            if let Some(h) = handle {
                self.analysis.vars.insert(h, var);
            }
            if levelsup > 0 {
                let outer_level = self.level() - levelsup;
                self.outer_vars.push(OuterRef {
                    level: outer_level,
                    kind: self.outer_kinds[outer_level],
                    var: Var { levelsup: 0, ..var },
                    levelsup: var.levelsup,
                    location,
                });
            }
            return Ok(Typed {
                ty: var.ty,
                typmod: var.typmod,
                form: Form::Var,
                location,
                returns_set: false,
            });
        }
        // A RowExpr of the entry's columns.
        let ncols = item
            .using_alias
            .as_ref()
            .map_or(rte.colnames.len(), |(_, n)| *n);
        let mut fields = Vec::new();
        for (i, name) in rte.colnames[..ncols].iter().enumerate() {
            if name.is_empty() {
                continue;
            }
            let var = self
                .relations
                .make_var(item.rt_index, rte, i as i16 + 1, levelsup);
            fields.push(RecordField {
                name: name.clone(),
                ty: var.ty,
                typmod: var.typmod,
            });
        }
        if let Some(h) = handle {
            self.record_fields.insert(h, fields);
        }
        Ok(Typed {
            ty: record,
            typmod: -1,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// `ParseFuncOrColumn` for `.name` applied to a value: a column of a
    /// whole row, a field of a composite or shaped record, or else a
    /// function taking the value; `unknown_attribute` when none applies.
    #[allow(clippy::too_many_arguments)]
    fn field_select(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        base: &Typed,
        base_handle: Option<&'a Expr<'a>>,
        base_item: Option<(usize, NamespaceItem)>,
        name: &str,
        location: usize,
    ) -> Result<Typed> {
        let item = base_item.or_else(|| base_handle.and_then(|h| self.whole_rows.get(h).cloned()));
        // ParseComplexProjection on a whole-row reference: a column.
        if let Some((levelsup, item)) = &item {
            let level = self.scope_at(scope, *levelsup);
            if let Some(var) = self
                .relations
                .scan_ns_item_for_column(level, item, *levelsup, name, location)?
            {
                self.analysis.vars.insert(handle, var);
                if var.levelsup > 0 {
                    let outer_level = self.level() - var.levelsup;
                    self.outer_vars.push(OuterRef {
                        level: outer_level,
                        kind: self.outer_kinds[outer_level],
                        var: Var { levelsup: 0, ..var },
                        levelsup: var.levelsup,
                        location,
                    });
                }
                return Ok(Typed {
                    ty: var.ty,
                    typmod: var.typmod,
                    form: Form::Var,
                    location,
                    returns_set: false,
                });
            }
        } else if let Some(p) = self.projection_field(self.types().base_type(base.ty), name) {
            return Ok(Typed {
                ty: p.ty,
                typmod: p.typmod,
                form: Form::Other,
                location,
                returns_set: false,
            });
        } else if let Some(fields) = base_handle.and_then(|h| self.record_shape(scope, h))
            && let Some(f) = fields.iter().find(|f| f.name == name)
        {
            return Ok(Typed {
                ty: f.ty,
                typmod: f.typmod,
                form: Form::Other,
                location,
                returns_set: false,
            });
        }
        // A function taking the value.
        let fname = ObjectName {
            schema: None,
            name: name.to_owned(),
        };
        let found = self.resolver.func_get_detail(
            &fname,
            std::slice::from_ref(base),
            &[],
            true,
            true,
            false,
            location,
        )?;
        if matches!(
            found.detail,
            crate::func::FuncDetail::Normal | crate::func::FuncDetail::Coercion
        ) {
            // A value without a node of its own is annotated on the call.
            let base_handle = base_handle.unwrap_or(handle);
            return self.resolve_call(
                handle,
                fname,
                &[base_handle],
                std::slice::from_ref(base),
                location,
                None,
            );
        }
        // unknown_attribute
        let types = self.types();
        let message = if let Some((levelsup, item)) = &item {
            let level = self.scope_at(scope, *levelsup);
            let table = self.relations.item_name(level, item);
            return Err(
                Diagnostic::new("42703", format!("column {table}.{name} does not exist"))
                    .at(location)
                    .label_name_at(location, format!("`{table}` has no column of this name"))
                    .explained(
                        self.relations
                            .missing_item_column_explanation(level, item, name),
                    )
                    .into(),
            );
        } else if types.is_complex(base.ty) {
            return Err(Diagnostic::new(
                "42703",
                format!(
                    "column \"{name}\" not found in data type {}",
                    types.format(base.ty)
                ),
            )
            .at(location)
            .into());
        } else if types.pseudo(base.ty) == Some(&PseudoType::Record) {
            format!("could not identify column \"{name}\" in record data type")
        } else {
            return Err(Diagnostic::new(
                "42809",
                format!(
                    "column notation .{name} applied to type {}, which is not a composite type",
                    types.format(base.ty)
                ),
            )
            .at(location)
            .into());
        };
        Err(Diagnostic::new("42703", message).at(location).into())
    }

    // ----- SQL/JSON -----

    /// A `FORMAT JSON [ENCODING name]` clause: its format kind, position,
    /// and encoding name.
    #[cfg(feature = "since-pg16")]
    fn json_format(
        &self,
        format: Option<&'a JsonFormat<'a>>,
    ) -> Result<(JsonFormatKind, Option<usize>, Option<String>)> {
        let Some(f) = format else {
            return Ok((JsonFormatKind::Default, None, None));
        };
        self.json_format_of(self.get(f).encoding.as_ref(), self.span(f).start)
    }

    /// The FORMAT clause of a JSON_TABLE context item or column.
    #[cfg(feature = "since-pg17")]
    fn json_table_format(
        &self,
        format: Option<&'a JsonTableFormat<'a>>,
    ) -> Result<(JsonFormatKind, Option<usize>, Option<String>)> {
        let Some(f) = format else {
            return Ok((JsonFormatKind::Default, None, None));
        };
        self.json_format_of(self.get(f).encoding.as_ref(), self.span(f).start)
    }

    #[cfg(feature = "since-pg16")]
    fn json_format_of(
        &self,
        encoding: Option<&'a JsonEncoding<'a>>,
        location: usize,
    ) -> Result<(JsonFormatKind, Option<usize>, Option<String>)> {
        let encoding = match encoding {
            None => None,
            Some(e) => {
                let (name, _) = self.col_id(&self.get(e).name)?;
                if !matches!(name.as_str(), "utf8" | "utf16" | "utf32") {
                    return Err(Diagnostic::new(
                        "22023",
                        format!("unrecognized JSON encoding: {name}"),
                    )
                    .into());
                }
                Some(name)
            }
        };
        Ok((JsonFormatKind::Json, Some(location), encoding))
    }

    /// `transformJsonValueExpr`: a value with its optional FORMAT clause,
    /// coerced to json or jsonb when the format or `target` asks for it.
    #[allow(clippy::too_many_arguments)]
    #[cfg(feature = "since-pg16")]
    fn json_value_expr(
        &mut self,
        scope: &Scope,
        construct: &str,
        expr: &'a Expr<'a>,
        format: Option<&'a JsonFormat<'a>>,
        default_format: JsonFormatKind,
        target: Option<TypeRef>,
        isarg: bool,
    ) -> Result<Typed> {
        let format = self.json_format(format)?;
        self.json_value_expr_formatted(
            scope,
            construct,
            expr,
            format,
            default_format,
            target,
            isarg,
        )
    }

    /// `transformJsonValueExpr` with the FORMAT clause already read.
    #[allow(clippy::too_many_arguments)]
    #[cfg(feature = "since-pg16")]
    fn json_value_expr_formatted(
        &mut self,
        scope: &Scope,
        construct: &str,
        expr: &'a Expr<'a>,
        format: (JsonFormatKind, Option<usize>, Option<String>),
        default_format: JsonFormatKind,
        target: Option<TypeRef>,
        isarg: bool,
    ) -> Result<Typed> {
        let mut t = self.expr(scope, expr)?;
        if self.types().is_unknown(t.ty) {
            let text = self.types().builtin(Builtin::Text);
            self.coerce_to_specific_type(expr, &t, text, construct)?;
            t.ty = text;
            t.typmod = -1;
        }
        let exprtype = t.ty;
        let location = t.location;
        let (given, format_location, encoding) = format;
        let types = self.types();
        let category = types.category(exprtype);
        let is_json = types.is(exprtype, Builtin::Json) || types.is(exprtype, Builtin::Jsonb);
        let is_bytea = types.is(exprtype, Builtin::Bytea);
        let format = if given != JsonFormatKind::Default {
            if encoding.is_some() && !is_bytea {
                return Err(Diagnostic::new(
                    "42804",
                    "JSON ENCODING clause is only allowed for bytea input type",
                )
                .at(format_location.unwrap_or(location))
                .into());
            }
            if is_json {
                JsonFormatKind::Default
            } else {
                given
            }
        } else if isarg {
            let plain = [
                Builtin::Bool,
                Builtin::Numeric,
                Builtin::Int2,
                Builtin::Int4,
                Builtin::Int8,
                Builtin::Float4,
                Builtin::Float8,
                Builtin::Text,
                Builtin::Varchar,
                Builtin::Date,
                Builtin::Time,
                Builtin::Timetz,
                Builtin::Timestamp,
                Builtin::Timestamptz,
            ]
            .into_iter()
            .any(|b| types.is(exprtype, b));
            if plain || category == TypeCategory::String {
                return Ok(t);
            }
            default_format
        } else if is_json {
            JsonFormatKind::Default
        } else {
            default_format
        };
        if format == JsonFormatKind::Default && target.is_none_or(|tt| tt == exprtype) {
            return Ok(t);
        }
        let only_allow_cast = target.is_some();
        if !isarg && !only_allow_cast && !is_bytea && category != TypeCategory::String {
            let message = if given == JsonFormatKind::Default {
                "cannot use non-string types with implicit FORMAT JSON clause"
            } else {
                "cannot use non-string types with explicit FORMAT JSON clause"
            };
            return Err(Diagnostic::new("42804", message)
                .at(format_location.unwrap_or(location))
                .into());
        }
        let mut source = t.clone();
        if format == JsonFormatKind::Json && is_bytea {
            source.ty = types.builtin(Builtin::Text);
        }
        let target = target.unwrap_or_else(|| {
            types.builtin(if format == JsonFormatKind::Jsonb {
                Builtin::Jsonb
            } else {
                Builtin::Json
            })
        });
        let result = Typed {
            ty: target,
            typmod: -1,
            form: Form::Other,
            location,
            returns_set: t.returns_set,
        };
        match self.coercer().coerce_to_target_type(
            &source,
            target,
            -1,
            CoercionContext::Explicit,
        )? {
            Some((_, steps)) => {
                self.record_coercions(expr, steps);
                Ok(result)
            }
            None if only_allow_cast => Err(Diagnostic::new(
                "42846",
                format!(
                    "cannot cast type {} to {}",
                    self.types().format(source.ty),
                    self.types().format(target)
                ),
            )
            .at(location)
            .into()),
            // to_json / to_jsonb takes any type.
            None => Ok(result),
        }
    }

    /// `transformJsonOutput`: a RETURNING clause.
    #[cfg(feature = "since-pg16")]
    fn json_output(
        &mut self,
        output: Option<&'a JsonReturningClause<'a>>,
        allow_format: bool,
    ) -> Result<JsonReturning> {
        let Some(o) = output else {
            return Ok(JsonReturning {
                ty: None,
                typmod: -1,
                format: JsonFormatKind::Default,
                format_location: None,
            });
        };
        let o = self.get(o);
        let format = self.json_format(o.format.as_ref())?;
        self.json_output_of(&o.ty, format, allow_format)
    }

    /// `transformJsonOutput` for a type and a FORMAT clause already read.
    #[cfg(feature = "since-pg16")]
    fn json_output_of(
        &mut self,
        type_handle: &'a CastType<'a>,
        format: (JsonFormatKind, Option<usize>, Option<String>),
        allow_format: bool,
    ) -> Result<JsonReturning> {
        let tn = self.type_name(type_handle)?;
        let (ty, typmod) = self.typenames.resolve(&tn)?;
        if self.get(type_handle).setof {
            return Err(Diagnostic::new(
                "0A000",
                "returning SETOF types is not supported in SQL/JSON functions",
            )
            .into());
        }
        if self.types().pseudo(ty).is_some() {
            return Err(Diagnostic::new(
                "0A000",
                "returning pseudo-types is not supported in SQL/JSON functions",
            )
            .into());
        }
        let (given, format_location, encoding) = format;
        let types = self.types();
        let is_jsonb = types.is(ty, Builtin::Jsonb);
        let format = if given == JsonFormatKind::Default {
            if is_jsonb {
                JsonFormatKind::Jsonb
            } else {
                JsonFormatKind::Json
            }
        } else {
            // checkJsonOutputFormat
            let is_bytea = types.is(ty, Builtin::Bytea);
            let stringish = is_bytea || is_jsonb || types.is(ty, Builtin::Json);
            if !allow_format && !stringish && types.category(ty) != TypeCategory::String {
                return Err(Diagnostic::new(
                    "0A000",
                    "cannot use JSON format with non-string output types",
                )
                .at(format_location.unwrap_or(NO_LOCATION))
                .into());
            }
            if given == JsonFormatKind::Json {
                if !is_bytea && encoding.is_some() {
                    return Err(Diagnostic::new(
                        "0A000",
                        "cannot set JSON encoding for non-bytea output types",
                    )
                    .at(format_location.unwrap_or(NO_LOCATION))
                    .into());
                }
                if encoding.as_deref().is_some_and(|e| e != "utf8") {
                    return Err(Diagnostic::new("0A000", "unsupported JSON encoding")
                        .hint("Only UTF8 JSON encoding is supported.")
                        .at(format_location.unwrap_or(NO_LOCATION))
                        .into());
                }
            }
            given
        };
        Ok(JsonReturning {
            ty: Some(ty),
            typmod,
            format,
            format_location,
        })
    }

    /// `transformJsonConstructorOutput`: json unless RETURNING says
    /// otherwise or an argument is jsonb.
    #[cfg(feature = "since-pg16")]
    fn json_constructor_output(
        &mut self,
        output: Option<&'a JsonReturningClause<'a>>,
        args: &[Typed],
    ) -> Result<JsonReturning> {
        let mut returning = self.json_output(output, true)?;
        if returning.ty.is_none() {
            let jsonb = self.types().builtin(Builtin::Jsonb);
            if args.iter().any(|a| a.ty == jsonb) {
                returning.ty = Some(jsonb);
                returning.format = JsonFormatKind::Jsonb;
            } else {
                returning.ty = Some(self.types().builtin(Builtin::Json));
                returning.format = JsonFormatKind::Json;
            }
            returning.typmod = -1;
        }
        Ok(returning)
    }

    /// `coerceJsonFuncExpr`: the result type once a json or jsonb value
    /// of type `placeholder` is coerced to the RETURNING type.
    #[cfg(feature = "since-pg16")]
    fn coerce_json_func(
        &self,
        placeholder: TypeRef,
        returning: &JsonReturning,
    ) -> Result<(TypeRef, Typmod)> {
        let Some(ty) = returning.ty else {
            return Ok((placeholder, -1));
        };
        if ty == placeholder {
            return Ok((placeholder, -1));
        }
        if returning.format == JsonFormatKind::Json && self.types().is(ty, Builtin::Bytea) {
            return Ok((ty, -1));
        }
        let node = Typed {
            ty: placeholder,
            typmod: -1,
            form: Form::Other,
            location: NO_LOCATION,
            returns_set: false,
        };
        if self
            .coercer()
            .coerce_to_target_type(&node, ty, returning.typmod, CoercionContext::Assignment)?
            .is_none()
        {
            return Err(Diagnostic::new(
                "42846",
                format!(
                    "cannot cast type {} to {}",
                    self.types().format(placeholder),
                    self.types().format(ty)
                ),
            )
            .at(returning.format_location.unwrap_or(NO_LOCATION))
            .into());
        }
        Ok((ty, returning.typmod))
    }

    /// `makeJsonConstructorExpr` without a function: the RETURNING type
    /// coerced from the format's own type.
    #[cfg(feature = "since-pg16")]
    fn json_constructor_result(&self, returning: &JsonReturning, location: usize) -> Result<Typed> {
        let placeholder = self
            .types()
            .builtin(if returning.format == JsonFormatKind::Jsonb {
                Builtin::Jsonb
            } else {
                Builtin::Json
            });
        let (ty, typmod) = self.coerce_json_func(placeholder, returning)?;
        Ok(Typed {
            ty,
            typmod,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// `transformJsonObjectConstructor`; `JSON_OBJECT(a, b)` without
    /// key-value pairs is the plain function.
    #[cfg(feature = "since-pg16")]
    fn json_object(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        o: &'a JsonObject<'a>,
        location: usize,
    ) -> Result<Typed> {
        let (entries, on_null, unique, output) = match self.get(o) {
            JsonObject::Empty => (Vec::new(), None, None, None),
            JsonObject::Returning(r) => (Vec::new(), None, None, Some(r)),
            JsonObject::Legacy(l) => {
                let mut handles: Vec<&'a Expr<'a>> = Vec::new();
                for arg in self.refs(&self.get(l).args) {
                    match self.get(arg) {
                        JsonObjectLegacyArg::Positional(x) => handles.push(x),
                        JsonObjectLegacyArg::Named(_) => {
                            return Err(unsupported(
                                "a named argument of json_object",
                                Some(location..location),
                            ));
                        }
                    }
                }
                let mut args = Vec::with_capacity(handles.len());
                for &h in &handles {
                    args.push(self.expr(scope, h)?);
                }
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "json_object".to_owned(),
                };
                return self.resolve_call(handle, name, &handles, &args, location, None);
            }
            JsonObject::Entries(a) => {
                let a = self.get(a);
                (
                    self.refs(&a.entries),
                    a.on_null.as_ref(),
                    a.unique.as_ref(),
                    a.returning.as_ref(),
                )
            }
        };
        let _ = (on_null, unique);
        let mut args = Vec::with_capacity(entries.len() * 2);
        for e in entries {
            let (key, value, format) = self.json_key_value(e);
            args.push(self.expr(scope, key)?);
            args.push(self.json_value_expr(
                scope,
                "JSON_OBJECT()",
                value,
                format,
                JsonFormatKind::Default,
                None,
                false,
            )?);
        }
        let returning = self.json_constructor_output(output, &args)?;
        self.json_constructor_result(&returning, location)
    }

    /// `transformJsonArrayConstructor` and
    /// `transformJsonArrayQueryConstructor`.
    #[cfg(feature = "since-pg16")]
    fn json_array(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        a: &'a JsonArray<'a>,
        location: usize,
    ) -> Result<Typed> {
        let a: &JsonArray = self.get(a);
        match self.get(&a.args) {
            JsonArrayArgs::Empty(e) => {
                let returning =
                    self.json_constructor_output(self.get(e).returning.as_ref(), &[])?;
                self.json_constructor_result(&returning, location)
            }
            JsonArrayArgs::Elements(el) => {
                let el = self.get(el);
                let mut args = Vec::new();
                for item in self.refs(&el.elements) {
                    let item = self.get(item);
                    args.push(self.json_value_expr(
                        scope,
                        "JSON_ARRAY()",
                        &item.value,
                        item.format.as_ref(),
                        JsonFormatKind::Default,
                        None,
                        false,
                    )?);
                }
                let returning = self.json_constructor_output(el.returning.as_ref(), &args)?;
                self.json_constructor_result(&returning, location)
            }
            JsonArrayArgs::Query(q) => {
                let q = self.get(q);
                self.sublinks.insert(handle);
                let columns = self.sublink_columns(scope, handle, &q.query)?;
                if columns.len() != 1 {
                    return Err(
                        Diagnostic::new("42601", "subquery must return only one column")
                            .at(location)
                            .into(),
                    );
                }
                // JSON_ARRAYAGG over the column: json unless it is jsonb.
                let mut col = Typed {
                    ty: columns[0].ty,
                    typmod: columns[0].typmod,
                    form: Form::Other,
                    location,
                    returns_set: false,
                };
                if self.types().is_unknown(col.ty) {
                    col.ty = self.types().builtin(Builtin::Text);
                }
                let returning = self.json_constructor_output(q.returning.as_ref(), &[col])?;
                let array = self.json_constructor_result(&returning, location)?;
                if self.settings.target_version() >= TargetVersion::Pg19 {
                    // The answer for a query without rows, which the input
                    // function makes of `[]`.
                    let (ty, typmod) = self.types().base_type_and_typmod(array.ty, array.typmod);
                    self.coercer()
                        .check_literal("[]", ty, typmod, NO_LOCATION)?;
                }
                Ok(array)
            }
        }
    }

    /// `transformJsonAggConstructor`: the aggregate `fname` over the
    /// arguments, with FILTER, ORDER BY and OVER as an ordinary aggregate.
    #[allow(clippy::too_many_arguments)]
    #[cfg(feature = "since-pg16")]
    fn json_agg(
        &mut self,
        scope: &Scope,
        site: CallSite<'a>,
        fname: &str,
        arg_handles: &[&'a Expr<'a>],
        args: &[Typed],
        order_by: Option<&'a OrderByClause<'a>>,
        filter: Option<&'a pgtk_sql::ast::shared::expr::FilterClause<'a>>,
        window: Option<&'a WindowSpec<'a>>,
        returning: &JsonReturning,
        outer_before: usize,
        location: usize,
    ) -> Result<Typed> {
        if window.is_some() && order_by.is_some() {
            return Err(Diagnostic::new(
                "0A000",
                "aggregate ORDER BY is not implemented for window functions",
            )
            .at(location)
            .into());
        }
        let deco = Decoration {
            filter: filter.is_some(),
            over: window.is_some(),
            order_by: order_by.is_some(),
            ..Decoration::default()
        };
        let name = ObjectName {
            schema: Some("pg_catalog".to_owned()),
            name: fname.to_owned(),
        };
        let srf_before = self.last_srf;
        let typed = self.resolve_call_decorated(
            site,
            name,
            arg_handles,
            args,
            &[],
            location,
            None,
            deco,
            srf_before,
        )?;
        if let Some(over) = window {
            self.window_call(
                scope,
                over,
                arg_handles,
                order_by,
                filter,
                deco,
                true,
                location,
            )?;
        } else {
            let level = self.level();
            if self.outer_vars[outer_before..]
                .iter()
                .any(|r| r.level < level)
            {
                return Err(unsupported(
                    "aggregate over an outer-level column",
                    Some(location..location),
                ));
            }
            let kept: Vec<OuterRef> = self.outer_vars[outer_before..]
                .iter()
                .filter(|r| r.level != level)
                .copied()
                .collect();
            self.outer_vars.truncate(outer_before);
            self.outer_vars.extend(kept);
            self.aggregate_clauses(scope, arg_handles, args, order_by, filter, deco)?;
        }
        let (ty, typmod) = self.coerce_json_func(typed.ty, returning)?;
        Ok(Typed {
            ty,
            typmod,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// The key, the value and the value's format of one `json_name_and_value`.
    #[cfg(feature = "since-pg16")]
    fn json_key_value(
        &self,
        entry: &'a JsonKeyValue<'a>,
    ) -> (&'a Expr<'a>, &'a Expr<'a>, Option<&'a JsonFormat<'a>>) {
        match self.get(entry) {
            JsonKeyValue::Value(v) => {
                let v = self.get(v);
                (&v.key, &v.value, v.format.as_ref())
            }
            JsonKeyValue::Colon(c) => {
                let c = self.get(c);
                (&c.key, &c.value, c.format.as_ref())
            }
        }
    }

    /// gram.y `json_aggregate_func` where no `FILTER` and no `OVER` can
    /// follow: in FROM and in an index.
    #[cfg(feature = "since-pg16")]
    fn json_aggregate_func(
        &mut self,
        scope: &Scope,
        aggregate: &'a JsonAggregateFunc<'a>,
        location: usize,
    ) -> Result<Typed> {
        let site = CallSite::Statement;
        let typed = match self.get(aggregate) {
            JsonAggregateFunc::ObjectAgg(a) => {
                self.json_object_agg(scope, site, a, None, None, location)
            }
            JsonAggregateFunc::ArrayAgg(a) => {
                self.json_array_agg(scope, site, a, None, None, location)
            }
        }?;
        self.register_aggregate(location, false)?;
        Ok(typed)
    }

    /// `transformJsonObjectAgg`.
    #[cfg(feature = "since-pg16")]
    fn json_object_agg(
        &mut self,
        scope: &Scope,
        site: CallSite<'a>,
        inner: &'a JsonObjectAggInner<'a>,
        filter: Option<&'a FilterClause<'a>>,
        window: Option<&'a WindowSpec<'a>>,
        location: usize,
    ) -> Result<Typed> {
        let inner = self.get(inner);
        let (key_handle, value_handle, format) = self.json_key_value(&inner.entry);
        let outer_before = self.outer_vars.len();
        let key = self.expr(scope, key_handle)?;
        let val = self.json_value_expr(
            scope,
            "JSON_OBJECTAGG()",
            value_handle,
            format,
            JsonFormatKind::Default,
            None,
            false,
        )?;
        let returning =
            self.json_constructor_output(inner.returning.as_ref(), &[key.clone(), val.clone()])?;
        let absent = inner
            .on_null
            .as_ref()
            .is_some_and(|n| matches!(self.get(&self.get(n).which), NullOrAbsent::Absent));
        let unique = inner
            .unique
            .as_ref()
            .is_some_and(|u| matches!(self.get(&self.get(u).with_or_without), WithOrWithout::With));
        let fname = match (returning.format == JsonFormatKind::Jsonb, absent, unique) {
            (true, true, true) => "jsonb_object_agg_unique_strict",
            (true, true, false) => "jsonb_object_agg_strict",
            (true, false, true) => "jsonb_object_agg_unique",
            (true, false, false) => "jsonb_object_agg",
            (false, true, true) => "json_object_agg_unique_strict",
            (false, true, false) => "json_object_agg_strict",
            (false, false, true) => "json_object_agg_unique",
            (false, false, false) => "json_object_agg",
        };
        self.json_agg(
            scope,
            site,
            fname,
            &[key_handle, value_handle],
            &[key, val],
            None,
            filter,
            window,
            &returning,
            outer_before,
            location,
        )
    }

    /// `transformJsonArrayAgg`.
    #[cfg(feature = "since-pg16")]
    fn json_array_agg(
        &mut self,
        scope: &Scope,
        site: CallSite<'a>,
        inner: &'a JsonArrayAggInner<'a>,
        filter: Option<&'a FilterClause<'a>>,
        window: Option<&'a WindowSpec<'a>>,
        location: usize,
    ) -> Result<Typed> {
        let inner = self.get(inner);
        let outer_before = self.outer_vars.len();
        let val = self.json_value_expr(
            scope,
            "JSON_ARRAYAGG()",
            &inner.value,
            inner.format.as_ref(),
            JsonFormatKind::Default,
            None,
            false,
        )?;
        let returning =
            self.json_constructor_output(inner.returning.as_ref(), std::slice::from_ref(&val))?;
        let absent = inner
            .on_null
            .as_ref()
            .is_some_and(|n| matches!(self.get(&self.get(n).which), NullOrAbsent::Absent));
        let fname = match (returning.format == JsonFormatKind::Jsonb, absent) {
            (true, true) => "jsonb_agg_strict",
            (true, false) => "jsonb_agg",
            (false, true) => "json_agg_strict",
            (false, false) => "json_agg",
        };
        self.json_agg(
            scope,
            site,
            fname,
            &[&inner.value],
            &[val],
            inner.order_by.as_deref(),
            filter,
            window,
            &returning,
            outer_before,
            location,
        )
    }

    /// `transformJsonParseArg`: the type an IS JSON or WITH UNIQUE KEYS
    /// argument has once bytea and string types become text.
    #[cfg(feature = "since-pg16")]
    fn json_parse_arg(
        &mut self,
        scope: &Scope,
        expr: &'a Expr<'a>,
        format: Option<&'a JsonFormat<'a>>,
    ) -> Result<(TypeRef, Typed)> {
        let t = self.expr(scope, expr)?;
        let types = self.types();
        let text = types.builtin(Builtin::Text);
        let (_, format_location, encoding) = self.json_format(format)?;
        // PostgreSQL 19 looks through a domain.
        let ty = if self.settings.target_version() >= TargetVersion::Pg19 {
            types.base_type(t.ty)
        } else {
            t.ty
        };
        if types.is(ty, Builtin::Bytea) {
            return Ok((text, t));
        }
        if encoding.is_some() {
            return Err(Diagnostic::new(
                "0A000",
                "cannot use JSON FORMAT ENCODING clause for non-bytea input types",
            )
            .at(format_location.unwrap_or(t.location))
            .into());
        }
        if self.types().is_unknown(ty) || self.types().category(ty) == TypeCategory::String {
            let Some((_, steps)) =
                self.coercer()
                    .coerce_to_target_type(&t, text, -1, CoercionContext::Implicit)?
            else {
                return Err(Diagnostic::new(
                    "42846",
                    format!(
                        "cannot cast type {} to {}",
                        self.types().format(t.ty),
                        self.types().format(text)
                    ),
                )
                .at(t.location)
                .into());
            };
            self.record_coercions(expr, steps);
            return Ok((text, t));
        }
        Ok((ty, t))
    }

    /// `transformJsonParseExpr`: `JSON(value)`.
    #[cfg(feature = "since-pg17")]
    fn json_parse(
        &mut self,
        scope: &Scope,
        c: &'a JsonConstructor<'a>,
        location: usize,
    ) -> Result<Typed> {
        let c: &JsonConstructor = self.get(c);
        let inner = self.get(&c.inner);
        let json = self.types().builtin(Builtin::Json);
        let unique = inner
            .unique
            .as_ref()
            .is_some_and(|u| matches!(self.get(&self.get(u).with_or_without), WithOrWithout::With));
        if unique {
            let (ty, _) = self.json_parse_arg(scope, &inner.value, inner.format.as_ref())?;
            if !self.types().is(ty, Builtin::Text) {
                return Err(Diagnostic::new(
                    "42804",
                    "cannot use non-string types with WITH UNIQUE KEYS clause",
                )
                .at(location)
                .into());
            }
        } else {
            self.json_value_expr(
                scope,
                "JSON()",
                &inner.value,
                inner.format.as_ref(),
                JsonFormatKind::Json,
                Some(json),
                false,
            )?;
        }
        Ok(Typed {
            ty: json,
            typmod: -1,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// `transformJsonSerializeExpr`.
    #[cfg(feature = "since-pg17")]
    fn json_serialize(
        &mut self,
        scope: &Scope,
        j: &'a JsonSerialize<'a>,
        location: usize,
    ) -> Result<Typed> {
        let j: &JsonSerialize = self.get(j);
        let inner = self.get(&j.inner);
        self.json_value_expr(
            scope,
            "JSON_SERIALIZE()",
            &inner.value,
            inner.format.as_ref(),
            JsonFormatKind::Json,
            None,
            false,
        )?;
        let returning = match inner.returning {
            Some(ref r) => {
                let returning = self.json_output(Some(r), true)?;
                let ty = returning.ty.expect("a RETURNING type");
                if !self.types().is(ty, Builtin::Bytea)
                    && self.types().category(ty) != TypeCategory::String
                {
                    return Err(Diagnostic::new(
                        "42804",
                        format!(
                            "cannot use type {} in RETURNING clause of JSON_SERIALIZE()",
                            self.types().format(ty)
                        ),
                    )
                    .hint("Try returning a string type or bytea.")
                    .into());
                }
                returning
            }
            None => JsonReturning {
                ty: Some(self.types().builtin(Builtin::Text)),
                typmod: -1,
                format: JsonFormatKind::Json,
                format_location: None,
            },
        };
        let json = self.types().builtin(Builtin::Json);
        let (ty, typmod) = self.coerce_json_func(json, &returning)?;
        Ok(Typed {
            ty,
            typmod,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// `ValidJsonBehaviorDefaultExpr`: a constant, a plain function or
    /// operator call, or a coercion of one of those.
    #[cfg(feature = "since-pg17")]
    fn valid_json_default(&self, e: &'a Expr<'a>) -> bool {
        let e = self.unparen(e);
        match self.get(e) {
            Expr::IntegerLit(_)
            | Expr::NumericLit(_)
            | Expr::StringLit(_)
            | Expr::EscapeStringLit(_)
            | Expr::DollarStringLit(_)
            | Expr::UnicodeStringLit(_)
            | Expr::BitStringLit(_)
            | Expr::HexStringLit(_)
            | Expr::BoolTrue
            | Expr::BoolFalse
            | Expr::Null
            | Expr::CastFunc(_)
            | Expr::PositionalParam(_) => true,
            Expr::Cast(inner, _) => self.valid_json_default_cast(inner),
            Expr::CastCall(c) => self.valid_json_default_cast(&self.get(&self.get(c).inner).value),
            Expr::Collate(inner, _) => self.valid_json_default(inner),
            // doNegate folds the sign into the constant.
            Expr::Neg(inner) if self.negatable_literal(inner).is_some() => true,
            Expr::Parenthesized(_) | Expr::ImplicitRow(_) => false,
            node if matches!(fixed_operands(node), Some((None, r)) if self.negatable_literal(r).is_some()) => {
                true
            }
            _ => {
                if let Some(f) = self.analysis.functions.get(e) {
                    return !f.window && self.catalog()[f.function].aggregate.is_none();
                }
                self.analysis.operators.get(e).is_some()
            }
        }
    }

    /// A cast in a DEFAULT: a cast function is a function call, whatever its
    /// argument is.
    #[cfg(feature = "since-pg17")]
    fn valid_json_default_cast(&self, inner: &'a Expr<'a>) -> bool {
        self.analysis.coercions.get(inner).is_some_and(|steps| {
            steps
                .iter()
                .any(|step| matches!(step.path, crate::value::CoercionPath::Func(_)))
        }) || self.valid_json_default(inner)
    }

    /// The ON EMPTY and the ON ERROR behaviors of a clause, each with the
    /// start of its clause.
    #[cfg(feature = "since-pg17")]
    #[allow(clippy::type_complexity)]
    fn json_behaviors(
        &self,
        clause: Option<&'a JsonBehaviorClause<'a>>,
    ) -> (
        Option<(&'a JsonBehavior<'a>, usize)>,
        Option<(&'a JsonBehavior<'a>, usize)>,
    ) {
        match clause.map(|c| self.get(c)) {
            None => (None, None),
            Some(JsonBehaviorClause::Error(e)) => (None, Some(self.json_on_error(e))),
            Some(JsonBehaviorClause::Empty(c)) => {
                let c = self.get(c);
                let on_empty = (
                    &self.get(&c.on_empty).behavior,
                    self.span(&c.on_empty).start,
                );
                (
                    Some(on_empty),
                    c.on_error.as_ref().map(|e| self.json_on_error(e)),
                )
            }
        }
    }

    /// The behavior of an ON ERROR clause, with the start of the clause.
    #[cfg(feature = "since-pg17")]
    fn json_on_error(
        &self,
        e: &'a pgtk_sql::ast::shared::expr::JsonOnError<'a>,
    ) -> (&'a JsonBehavior<'a>, usize) {
        (&self.get(e).behavior, self.span(e).start)
    }

    /// `transformJsonFuncExpr`: JSON_EXISTS, JSON_QUERY and JSON_VALUE.
    #[cfg(feature = "since-pg17")]
    fn json_func(
        &mut self,
        scope: &Scope,
        op: JsonOp,
        parts: &JsonFuncParts<'a>,
        location: usize,
    ) -> Result<Typed> {
        let (func_name, default_format) = match op {
            JsonOp::Exists => ("JSON_EXISTS", JsonFormatKind::Default),
            JsonOp::Query => ("JSON_QUERY", JsonFormatKind::Jsonb),
            JsonOp::Value => ("JSON_VALUE", JsonFormatKind::Default),
        };
        if op != JsonOp::Query
            && let JsonReturningSpec::Clause(r) = parts.returning
            && let Some(f) = &self.get(r).format
        {
            return Err(Diagnostic::new(
                "42601",
                format!("cannot specify FORMAT JSON in RETURNING clause of {func_name}()"),
            )
            .at(self.span(&f).start)
            .into());
        }
        if op == JsonOp::Query {
            let omit = parts
                .quotes
                .is_some_and(|q| matches!(self.get(&self.get(q).keep_or_omit), KeepOrOmit::Omit));
            let wrapped = parts
                .wrapper
                .is_some_and(|w| matches!(self.get(w), JsonWrapper::With(_)));
            if omit && wrapped {
                return Err(Diagnostic::new(
                    "42601",
                    "SQL/JSON QUOTES behavior must not be specified when WITH WRAPPER is used",
                )
                .at(location)
                .into());
            }
        }
        // The behaviors each function accepts.
        let (on_empty, on_error) = (parts.on_empty, parts.on_error);
        let check = |w: &Self,
                     b: Option<(&'a JsonBehavior<'a>, usize)>,
                     which: &str|
         -> Result<()> {
            let Some((b, start)) = b else {
                return Ok(());
            };
            let behavior = w.get(b);
            let allowed = match op {
                JsonOp::Query => matches!(
                    behavior,
                    JsonBehavior::Error
                        | JsonBehavior::Null
                        | JsonBehavior::Empty
                        | JsonBehavior::EmptyArray
                        | JsonBehavior::EmptyObject
                        | JsonBehavior::Default(_)
                ),
                JsonOp::Exists => matches!(
                    behavior,
                    JsonBehavior::Error
                        | JsonBehavior::True
                        | JsonBehavior::False
                        | JsonBehavior::Unknown
                ),
                JsonOp::Value => matches!(
                    behavior,
                    JsonBehavior::Error | JsonBehavior::Null | JsonBehavior::Default(_)
                ),
            };
            if allowed {
                return Ok(());
            }
            // A JSON_TABLE column names itself instead of the function.
            let (what, message) = match &parts.column {
                Some(column) => (
                    match op {
                        JsonOp::Query => "formatted columns".to_owned(),
                        JsonOp::Exists => "EXISTS columns".to_owned(),
                        JsonOp::Value => "scalar columns".to_owned(),
                    },
                    format!("invalid {which} behavior for column \"{column}\""),
                ),
                None => (
                    format!("{func_name}()"),
                    format!("invalid {which} behavior"),
                ),
            };
            let detail = match op {
                JsonOp::Query => format!(
                    "Only ERROR, NULL, EMPTY ARRAY, EMPTY OBJECT, or DEFAULT expression is allowed in {which} for {what}."
                ),
                JsonOp::Exists => {
                    format!("Only ERROR, TRUE, FALSE, or UNKNOWN is allowed in {which} for {what}.")
                }
                JsonOp::Value => {
                    format!(
                        "Only ERROR, NULL, or DEFAULT expression is allowed in {which} for {what}."
                    )
                }
            };
            Err(Diagnostic::new("42601", message)
                .detail(detail)
                .at(start)
                .into())
        };
        match op {
            JsonOp::Query | JsonOp::Value => {
                check(self, on_empty, "ON EMPTY")?;
                check(self, on_error, "ON ERROR")?;
            }
            JsonOp::Exists => check(self, on_error, "ON ERROR")?,
        }
        let jsonb = self.types().builtin(Builtin::Jsonb);
        if let JsonContext::Expr(context, context_format) = parts.context {
            self.json_value_expr(
                scope,
                func_name,
                context,
                context_format,
                default_format,
                Some(jsonb),
                false,
            )?;
        }
        if let Some(path_expr) = parts.path {
            let path = self.expr(scope, path_expr)?;
            let jsonpath = self.types().builtin(Builtin::Jsonpath);
            match self.coercer().coerce_to_target_type(
                &path,
                jsonpath,
                -1,
                CoercionContext::Explicit,
            )? {
                Some((_, steps)) => self.record_coercions(path_expr, steps),
                None => {
                    return Err(Diagnostic::new(
                        "42804",
                        format!(
                            "JSON path expression must be of type jsonpath, not of type {}",
                            self.types().format(path.ty)
                        ),
                    )
                    .at(path.location)
                    .into());
                }
            }
        }
        if let Some(p) = parts.passing {
            for arg in self.refs(&self.get(p).args) {
                let arg = self.get(arg);
                self.json_value_expr(
                    scope,
                    func_name,
                    &arg.value,
                    arg.format.as_ref(),
                    JsonFormatKind::Jsonb,
                    None,
                    true,
                )?;
            }
        }
        let mut returning = match parts.returning {
            JsonReturningSpec::None => self.json_output(None, false)?,
            JsonReturningSpec::Clause(r) => self.json_output(Some(r), false)?,
            JsonReturningSpec::Column(ty, format) => {
                let format = self.json_table_format(format)?;
                self.json_output_of(ty, format, false)?
            }
        };
        if returning.ty.is_none() {
            returning.ty = Some(self.types().builtin(match op {
                JsonOp::Exists => Builtin::Bool,
                JsonOp::Query => Builtin::Jsonb,
                JsonOp::Value => Builtin::Text,
            }));
            returning.typmod = -1;
        }
        let ret_ty = returning.ty.expect("a result type");
        // transformJsonBehavior for DEFAULT expressions.
        for (b, _) in parts.on_empty.into_iter().chain(parts.on_error) {
            let JsonBehavior::Default(d) = self.get(b) else {
                continue;
            };
            let e = &self.get(d).value;
            let t = self.expr(scope, e)?;
            if !self.valid_json_default(e) {
                return Err(Diagnostic::new(
                    "42804",
                    "can only specify a constant, non-aggregate function, or operator expression for DEFAULT",
                )
                .at(t.location)
                .into());
            }
            // contain_var_clause does not enter a subquery.
            if self.locate_direct_var(&[e]).is_some() {
                return Err(Diagnostic::new(
                    "42804",
                    "DEFAULT expression must not contain column references",
                )
                .at(t.location)
                .into());
            }
            if t.returns_set {
                return Err(
                    Diagnostic::new("42804", "DEFAULT expression must not return a set")
                        .at(t.location)
                        .into(),
                );
            }
            let exprcoll = self
                .assign_expr_collations(scope, e)?
                .or_else(|| self.type_collation(t.ty));
            if let (Some(tc), Some(ec)) = (self.type_collation(ret_ty), exprcoll)
                && tc != ec
            {
                return Err(Diagnostic::new(
                    "42P21",
                    "collation of DEFAULT expression conflicts with RETURNING clause",
                )
                .detail(format!(
                    "\"{}\" versus \"{}\"",
                    self.collation_name(ec),
                    self.collation_name(tc)
                ))
                .at(t.location)
                .into());
            }
            if t.ty == ret_ty {
                continue;
            }
            let types = self.types();
            let is_null = matches!(t.form, Form::Const { is_null: true, .. });
            let int4 = types.builtin(Builtin::Int4);
            if is_null
                || types.is(t.ty, Builtin::Jsonb)
                || (types.is(t.ty, Builtin::Bool) && types.base_type(ret_ty) != int4)
            {
                continue;
            }
            let category = types.category(ret_ty);
            let context = if matches!(category, TypeCategory::String | TypeCategory::BitString) {
                CoercionContext::Assignment
            } else {
                CoercionContext::Explicit
            };
            match self
                .coercer()
                .coerce_to_target_type(&t, ret_ty, returning.typmod, context)?
            {
                Some((_, steps)) => self.record_coercions(e, steps),
                None => {
                    return Err(Diagnostic::new(
                        "42846",
                        format!(
                            "cannot cast behavior expression of type {} to {}",
                            self.types().format(t.ty),
                            self.types().format(ret_ty)
                        ),
                    )
                    .hint(format!(
                        "You will need to explicitly cast the expression to type {}.",
                        self.types().format(ret_ty)
                    ))
                    .at(t.location)
                    .into());
                }
            }
        }
        Ok(Typed {
            ty: ret_ty,
            typmod: returning.typmod,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// `get_expr_result_tupdesc` for a `record`-typed expression: the
    /// fields a row constructor, a whole-row reference, a column that
    /// carries a known row, or a function with OUT parameters gives it.
    fn record_shape(&self, scope: &Scope, h: &'a Expr<'a>) -> Option<Vec<RecordField>> {
        if let Some(fields) = self.record_fields.get(h) {
            return Some(fields.clone());
        }
        if let Some((levelsup, item)) = self.whole_rows.get(h) {
            let level = self.scope_at(scope, *levelsup);
            return Some(
                self.expand_ns_item(level, item, *levelsup)
                    .into_iter()
                    .map(|e| RecordField {
                        name: e.name,
                        ty: e.ty,
                        typmod: e.typmod,
                    })
                    .collect(),
            );
        }
        if let Some(var) = self.analysis.vars.get(h)
            && var.varattno > 0
        {
            let level = self.scope_at(scope, var.levelsup);
            let index = usize::try_from(var.varattno - 1).expect("attnum");
            return match &level.rtable[var.varno - 1].kind {
                RteKind::Subquery { columns, .. } => {
                    columns.get(index).and_then(|c| c.fields.clone())
                }
                RteKind::Cte { columns, .. } => columns.get(index).and_then(|c| c.fields.clone()),
                _ => None,
            };
        }
        if let Some(resolution) = self.analysis.functions.get(h) {
            // build_function_result_tupdesc_t: two or more OUT parameters.
            let proc = &self.catalog()[resolution.function];
            let outs: Vec<RecordField> = proc
                .arguments
                .iter()
                .filter(|a| matches!(a.mode, ArgMode::Out | ArgMode::InOut | ArgMode::Table))
                .map(|a| RecordField {
                    name: a.name.as_ref().map(ToString::to_string).unwrap_or_default(),
                    ty: a.ty,
                    typmod: -1,
                })
                .collect();
            if outs.len() >= 2 {
                return Some(outs);
            }
        }
        if let Expr::Parenthesized(p) = self.get(h) {
            let p = self.get(p);
            if p.indirection.is_none() {
                return self.record_shape(scope, &p.expr);
            }
        }
        None
    }

    /// The values of an operand of `OVERLAPS`, gram.y `row`.
    fn overlaps_row_values(
        &self,
        row: &'a pgtk_sql::ast::shared::expr::Row<'a>,
    ) -> Vec<&'a Expr<'a>> {
        match self.get(row) {
            pgtk_sql::ast::shared::expr::Row::Explicit(r) => self
                .get(r)
                .values
                .as_ref()
                .map_or_else(Vec::new, |v| self.refs(v)),
            pgtk_sql::ast::shared::expr::Row::Implicit(r) => self.implicit_row_values(r),
        }
    }

    /// The values of an implicit row, `(a, b, ...)`: the first value and the
    /// rest, in order.
    fn implicit_row_values(
        &self,
        row: &'a pgtk_sql::ast::shared::expr::ImplicitRow<'a>,
    ) -> Vec<&'a Expr<'a>> {
        let row = self.get(row);
        let mut values: Vec<&'a Expr<'a>> = vec![self.get(&row.first)];
        values.extend(self.refs(&row.rest));
        values
    }

    /// `ExpandRowReference` for `(expr).*` in a target list: one entry per
    /// column of the row.
    fn expand_row_reference(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        inner: &'a Expr<'a>,
        parts: &[IndirPart<'a>],
    ) -> Result<Vec<TargetEntry>> {
        let location = self.span(handle).start;
        let (base, base_handle) = (self.expr(scope, inner)?, Some(inner));
        let (base, base_handle) = if parts.is_empty() {
            (base, base_handle)
        } else {
            (
                self.indirection(scope, handle, base, base_handle, parts, location)?,
                None,
            )
        };
        // A whole-row reference expands to the columns themselves.
        if let Some(h) = base_handle
            && let Some((levelsup, item)) = self.whole_rows.get(h).cloned()
        {
            let level = self.scope_at(scope, levelsup);
            return Ok(self.expand_ns_item(level, &item, levelsup));
        }
        let ty = self.types().base_type(base.ty);
        let fields: Vec<RecordField> = if let TypeKind::Composite(detail) = &self.catalog()[ty].kind
        {
            detail
                .fields
                .iter()
                .map(|f| RecordField {
                    name: f.name.to_string(),
                    ty: f.ty,
                    typmod: f.typmod.0,
                })
                .collect()
        } else if self.types().is_record(ty) {
            match base_handle.and_then(|h| self.record_shape(scope, h)) {
                Some(fields) => fields,
                None => {
                    return Err(unsupported(
                        "row expansion of a record of unknown shape",
                        Some(location..location),
                    ));
                }
            }
        } else {
            return Err(Diagnostic::new(
                "42809",
                format!("type {} is not composite", self.types().format(base.ty)),
            )
            .at(location)
            .into());
        };
        Ok(fields
            .into_iter()
            .map(|f| TargetEntry {
                collation_state: CollContext::new(),
                collation: None,
                name: f.name,
                ty: f.ty,
                typmod: f.typmod,
                origin: None,
                junk: false,
                location,
                fields: None,
                literal: None,
            })
            .collect())
    }

    /// An `xml` value.
    fn xml_result(&self, location: usize) -> Typed {
        Typed {
            ty: self.types().builtin(Builtin::Xml),
            typmod: -1,
            form: Form::Other,
            location,
            returns_set: false,
        }
    }

    /// One named argument of XMLELEMENT's attributes or of XMLFOREST: the
    /// value, and its name from the alias or the column reference.
    fn xml_named_arg(
        &mut self,
        scope: &Scope,
        arg: &'a XmlNamedArg<'a>,
        attribute: bool,
    ) -> Result<String> {
        let a = self.get(arg);
        self.expr(scope, &a.value)?;
        if let Some(ref alias) = a.alias {
            return Ok(self.alias_name(&self.get(alias).name)?.0);
        }
        let is_column = match self.get(&a.value) {
            Expr::ColumnRef(_) => true,
            Expr::QualRef(q) => !self.qref_function(q),
            _ => false,
        };
        if !is_column {
            let message = if attribute {
                "unnamed XML attribute value must be a column reference"
            } else {
                "unnamed XML element value must be a column reference"
            };
            return Err(Diagnostic::new("42601", message)
                .at(self.span(&a.value).start)
                .into());
        }
        Ok(self.figure_colname(&a.value).name.unwrap_or_default())
    }

    /// `ExpandColumnRefStar` for a `t.*` written as an expression list
    /// item: the entry's columns, or `None` for any other expression.
    fn star_columns(&self, scope: &Scope, e: &'a Expr<'a>) -> Result<Option<Vec<TargetEntry>>> {
        let Expr::QualRef(q_handle) = self.get(e) else {
            return Ok(None);
        };
        if !self.qref_star(q_handle) {
            return Ok(None);
        }
        Ok(Some(self.expand_qualified_star(scope, q_handle)?))
    }

    /// `transformRowExpr`: a `record` whose fields are `f1`, `f2`, ...;
    /// a `t.*` element is the entry's columns.
    fn row_expr(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        elements: &[&'a Expr<'a>],
        location: usize,
    ) -> Result<Typed> {
        let mut fields = Vec::with_capacity(elements.len());
        for &e in elements {
            if let Some(entries) = self.star_columns(scope, e)? {
                for entry in entries {
                    fields.push(RecordField {
                        name: format!("f{}", fields.len() + 1),
                        ty: entry.ty,
                        typmod: entry.typmod,
                    });
                }
                continue;
            }
            let t = self.expr(scope, e)?;
            self.element_typed.insert(e, t.clone());
            fields.push(RecordField {
                name: format!("f{}", fields.len() + 1),
                ty: t.ty,
                typmod: t.typmod,
            });
        }
        self.record_fields.insert(handle, fields);
        Ok(Typed {
            ty: self.types().builtin(Builtin::Record),
            typmod: -1,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// The elements of a row constructor: `ROW(...)`, or a parenthesised
    /// list of two or more expressions.
    fn row_elements(&self, e: &'a Expr<'a>) -> Option<Vec<&'a Expr<'a>>> {
        match self.get(e) {
            Expr::RowExpr(r) => Some(
                self.get(r)
                    .values
                    .as_ref()
                    .map_or_else(Vec::new, |v| self.refs(v)),
            ),
            Expr::ImplicitRow(row) => Some(self.implicit_row_values(row)),
            _ => None,
        }
    }

    /// `make_row_comparison_op` for two row constructors: the operator
    /// applied to each pair of elements must yield boolean.
    #[allow(clippy::too_many_arguments)]
    fn row_comparison(
        &mut self,
        scope: &Scope,
        name: &ObjectName,
        left: &[&'a Expr<'a>],
        right: &[&'a Expr<'a>],
        location: usize,
    ) -> Result<Typed> {
        if left.len() != right.len() {
            return Err(
                Diagnostic::new("42601", "unequal number of entries in row expressions")
                    .at(location)
                    .into(),
            );
        }
        if left.is_empty() {
            return Err(
                Diagnostic::new("0A000", "cannot compare rows of zero length")
                    .at(location)
                    .into(),
            );
        }
        let bool_type = self.types().builtin(Builtin::Bool);
        let mut operators = Vec::with_capacity(left.len());
        for (&l, &r) in left.iter().zip(right) {
            let lt = match self.element_typed.get(l) {
                Some(t) => t.clone(),
                None => self.expr(scope, l)?,
            };
            let rt = match self.element_typed.get(r) {
                Some(t) => t.clone(),
                None => self.expr(scope, r)?,
            };
            let resolved = self.resolver.make_op(name, Some(&lt), &rt, location)?;
            if resolved.result.ty != bool_type {
                return Err(Diagnostic::new(
                    "42804",
                    format!(
                        "row comparison operator must yield type boolean, not type {}",
                        self.types().format(resolved.result.ty)
                    ),
                )
                .at(location)
                .into());
            }
            if resolved.result.returns_set {
                return Err(Diagnostic::new(
                    "42804",
                    "row comparison operator must not return a set",
                )
                .at(location)
                .into());
            }
            operators.push(resolved.operator);
            self.record_coercions(l, resolved.left_coercions);
            self.record_coercions(r, resolved.right_coercions);
        }
        self.row_comparison_strategy(name, &operators, location)?;
        Ok(self.bool_result(location))
    }

    /// The end of `make_row_comparison_op`: the operators of a comparison of
    /// more than one column have a btree strategy in common. `<>` has none of
    /// its own, but its negator is the `=` of a btree operator family.
    fn row_comparison_strategy(
        &self,
        name: &ObjectName,
        operators: &[pgtk_catalog::Handle<pgtk_catalog::Operator>],
        location: usize,
    ) -> Result<()> {
        /// The strategies of an operator, with `None` for `<>`.
        fn strategies(
            catalog: &Catalog,
            operator: pgtk_catalog::Handle<pgtk_catalog::Operator>,
        ) -> Vec<Option<BtreeStrategy>> {
            let operator = &catalog[operator];
            if !operator.btree_strategies.is_empty() {
                return operator
                    .btree_strategies
                    .iter()
                    .copied()
                    .map(Some)
                    .collect();
            }
            let negates_equal = operator
                .negator
                .is_some_and(|n| catalog[n].btree_strategies.contains(&BtreeStrategy::Equal));
            if negates_equal {
                vec![None]
            } else {
                Vec::new()
            }
        }
        let [first, rest @ ..] = operators else {
            return Ok(());
        };
        if rest.is_empty() {
            return Ok(());
        }
        let mut common = strategies(self.catalog(), *first);
        for operator in rest {
            let others = strategies(self.catalog(), *operator);
            common.retain(|strategy| others.contains(strategy));
        }
        if common.is_empty() {
            return Err(Diagnostic::new(
                "0A000",
                format!(
                    "could not determine interpretation of row comparison operator {}",
                    name.name
                ),
            )
            .hint("Row comparison operators must be associated with btree operator families.")
            .at(location)
            .into());
        }
        Ok(())
    }

    /// `transformContainerSubscripts`: subscripts applied to an array,
    /// a vector or a jsonb value.
    fn subscripts(
        &mut self,
        scope: &Scope,
        base: &Typed,
        subs: &[&'a BracketSubscript<'a>],
        location: usize,
    ) -> Result<Typed> {
        let _ = location;
        // transformContainerType looks through domains; the types with
        // raw_array_subscript_handler have a fixed element type.
        let (container, container_typmod) = self.types().base_type_and_typmod(base.ty, base.typmod);
        let raw_element = [
            (Builtin::Int2vector, Builtin::Int2),
            (Builtin::Oidvector, Builtin::Oid),
            (Builtin::Name, Builtin::Char),
            (Builtin::Point, Builtin::Float8),
            (Builtin::Box, Builtin::Point),
        ]
        .into_iter()
        .find(|(raw, _)| self.types().is(container, *raw))
        .map(|(_, element)| self.types().builtin(element));
        let mut is_slice = false;
        let mut indexes: Vec<SubscriptBounds<'a>> = Vec::new();
        for sub in subs {
            let sub = self.get(*sub);
            match self.get(&sub.content) {
                BracketSubscriptValue::LowerUnbounded(slice) => {
                    is_slice = true;
                    indexes.push((None, self.get(slice).upper.as_deref()));
                }
                BracketSubscriptValue::Bounded(b) => {
                    let b = self.get(b);
                    match b.slice {
                        Some(ref sl) => {
                            is_slice = true;
                            indexes.push((Some(&b.lower), self.get(sl).upper.as_deref()));
                        }
                        None => indexes.push((None, Some(&b.lower))),
                    }
                }
            }
        }
        if self
            .types()
            .is(self.types().base_type(container), Builtin::Jsonb)
        {
            let int4 = self.types().builtin(Builtin::Int4);
            let text = self.types().builtin(Builtin::Text);
            for (lower, upper) in &indexes {
                if is_slice {
                    let at = upper.or(*lower).map_or(NO_LOCATION, |e| self.span(e).start);
                    return Err(Diagnostic::new(
                        "42804",
                        "jsonb subscript does not support slices",
                    )
                    .at(at)
                    .into());
                }
                let Some(e) = upper else { continue };
                let t = self.expr(scope, e)?;
                let target = if self.types().is_unknown(t.ty) {
                    text
                } else {
                    let to_int =
                        self.coercer()
                            .can_coerce_type(&[t.ty], &[int4], CoercionContext::Implicit);
                    let to_text =
                        self.coercer()
                            .can_coerce_type(&[t.ty], &[text], CoercionContext::Implicit);
                    match (to_int, to_text) {
                        (true, true) => {
                            return Err(Diagnostic::new(
                                "42804",
                                format!("subscript type {} is not supported", self.types().format(t.ty)),
                            )
                            .hint("jsonb subscript must be coercible to only one type, integer or text.")
                            .at(t.location)
                            .into());
                        }
                        (false, false) => {
                            return Err(Diagnostic::new(
                                "42804",
                                format!(
                                    "subscript type {} is not supported",
                                    self.types().format(t.ty)
                                ),
                            )
                            .hint("jsonb subscript must be coercible to either integer or text.")
                            .at(t.location)
                            .into());
                        }
                        (true, false) => int4,
                        (false, true) => text,
                    }
                };
                if t.ty != target {
                    let (_, steps) =
                        self.coercer()
                            .coerce_type(&t, target, -1, CoercionContext::Implicit)?;
                    self.record_coercions(e, steps);
                }
            }
            return Ok(Typed {
                ty: self.types().builtin(Builtin::Jsonb),
                typmod: -1,
                form: Form::Other,
                location: base.location,
                returns_set: false,
            });
        }
        let Some(element) = raw_element.or_else(|| self.types().element_type(container)) else {
            return Err(Diagnostic::new(
                "42804",
                format!(
                    "cannot subscript type {} because it does not support subscripting",
                    self.types().format(base.ty)
                ),
            )
            .at(base.location)
            .into());
        };
        if indexes.len() > 6 {
            return Err(Diagnostic::new(
                "54000",
                format!(
                    "number of array dimensions ({}) exceeds the maximum allowed (6)",
                    indexes.len()
                ),
            )
            .into());
        }
        let int4 = self.types().builtin(Builtin::Int4);
        for (lower, upper) in &indexes {
            for e in [lower, upper].into_iter().flatten() {
                let t = self.expr(scope, e)?;
                match self.coercer().coerce_to_target_type(
                    &t,
                    int4,
                    -1,
                    CoercionContext::Assignment,
                )? {
                    Some((_, steps)) => self.record_coercions(e, steps),
                    None => {
                        return Err(Diagnostic::new(
                            "42804",
                            "array subscript must have type integer",
                        )
                        .at(t.location)
                        .into());
                    }
                }
            }
        }
        Ok(Typed {
            ty: if is_slice { container } else { element },
            typmod: container_typmod,
            form: Form::Other,
            location: base.location,
            returns_set: false,
        })
    }

    /// `transformIndirection` over the parts after a base value: subscripts
    /// group until a field name applies to their result.
    fn indirection(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        mut base: Typed,
        mut base_handle: Option<&'a Expr<'a>>,
        parts: &[IndirPart<'a>],
        location: usize,
    ) -> Result<Typed> {
        let mut subs: Vec<&'a BracketSubscript<'a>> = Vec::new();
        for part in parts {
            match *part {
                IndirPart::Subscript(b) => subs.push(b),
                IndirPart::Star => {
                    return Err(Diagnostic::new(
                        "0A000",
                        "row expansion via \"*\" is not supported here",
                    )
                    .at(base.location)
                    .into());
                }
                IndirPart::Field(f) => {
                    if !subs.is_empty() {
                        base = self.subscripts(scope, &base, &subs, location)?;
                        base_handle = None;
                        subs.clear();
                    }
                    let (name, _) = self.alias_name(&self.get(f).name)?;
                    base = self.field_select(
                        scope,
                        handle,
                        &base,
                        base_handle,
                        None,
                        &name,
                        location,
                    )?;
                    base_handle = None;
                }
            }
        }
        if !subs.is_empty() {
            base = self.subscripts(scope, &base, &subs, location)?;
        }
        Ok(base)
    }

    /// `expandNSItemAttrs`. `scope` is the level the item belongs to,
    /// `levelsup` levels above the current one.
    fn expand_ns_item(
        &self,
        scope: &Scope,
        item: &NamespaceItem,
        levelsup: usize,
    ) -> Vec<TargetEntry> {
        self.relations.queries.reads(levelsup, item.rt_index);
        let rte = &scope.rtable[item.rt_index - 1];
        let mut out = Vec::new();
        let mut ncols = item
            .using_alias
            .as_ref()
            .map_or(rte.colnames.len(), |(_, n)| *n);
        if let RteKind::Cte { hidden, .. } = &rte.kind {
            ncols -= hidden;
        }
        for (i, name) in rte.colnames[..ncols].iter().enumerate() {
            if name.is_empty() {
                continue;
            }
            let var = self
                .relations
                .make_var(item.rt_index, rte, i as i16 + 1, levelsup);
            let fields = match &rte.kind {
                RteKind::Subquery { columns, .. } => columns.get(i).and_then(|c| c.fields.clone()),
                RteKind::Cte { columns, .. } => columns.get(i).and_then(|c| c.fields.clone()),
                _ => None,
            };
            out.push(TargetEntry {
                collation_state: CollContext::new(),
                collation: self
                    .var_collation_at(scope, &Var { levelsup: 0, ..var })
                    .unwrap_or(None),
                name: name.clone(),
                ty: var.ty,
                typmod: var.typmod,
                origin: self.origin_of(scope, &var),
                junk: false,
                location: NO_LOCATION,
                fields,
                literal: None,
            });
        }
        out
    }

    /// `ExpandColumnRefStar` for `t.*` and `s.t.*`.
    fn expand_qualified_star(
        &self,
        scope: &Scope,
        q: &'a pgtk_sql::ast::shared::expr::QualifiedRef<'a>,
    ) -> Result<Vec<TargetEntry>> {
        let location = self.span(q).start;
        let (names, star_at_end) = self.qualified_names(q)?;
        if !star_at_end {
            return Err(unsupported(
                "indirection after .*",
                Some(location..location),
            ));
        }
        let (schema, relname) = match names.len() {
            1 => (None, names[0].as_str()),
            2 => (Some(names[0].as_str()), names[1].as_str()),
            _ => {
                return Err(Diagnostic::new(
                    "42601",
                    format!(
                        "improper qualified name (too many dotted names): {}.*",
                        names.join(".")
                    ),
                )
                .at(location)
                .into());
            }
        };
        let item =
            self.relations
                .refname_namespace_item(scope, &self.outer, schema, relname, location)?;
        let Some((levelsup, item)) = item else {
            return Err(self
                .relations
                .error_missing_rte(scope, &self.outer, schema, relname, location)
                .into());
        };
        let level = self.scope_at(scope, levelsup);
        Ok(self.expand_ns_item(level, &item, levelsup))
    }

    /// The dotted names of a qualified reference, and whether it ends in `*`.
    fn qualified_names(
        &self,
        q: &'a pgtk_sql::ast::shared::expr::QualifiedRef<'a>,
    ) -> Result<(Vec<String>, bool)> {
        let (names, star, rest) = self.qualified_parts(q)?;
        if !rest.is_empty() {
            return Err(unsupported("subscript", None));
        }
        Ok((names, star))
    }

    /// The dotted names of a qualified reference up to its first
    /// subscript, whether they end in `*`, and the indirection after them.
    fn qualified_parts(
        &self,
        q: &'a pgtk_sql::ast::shared::expr::QualifiedRef<'a>,
    ) -> Result<(Vec<String>, bool, Vec<IndirPart<'a>>)> {
        use pgtk_sql::ast::shared::expr::{QualifiedPath, QualifiedTail};
        let q = self.get(q);
        let (table, _) = self.col_id(&q.table)?;
        let mut names = vec![table];
        let mut star = false;
        let mut rest = Vec::new();
        match self.get(&q.path) {
            QualifiedPath::Star(_) => star = true,
            QualifiedPath::Attrs(a) => {
                let a = self.get(a);
                for f in self.list(&a.attrs) {
                    names.push(self.alias_name(&self.get(f).name)?.0);
                }
                match a.tail.as_ref().map(|t| self.get(t)) {
                    None | Some(QualifiedTail::Call(_)) | Some(QualifiedTail::TypedLiteral(_)) => {}
                    Some(QualifiedTail::Star(_)) => star = true,
                    Some(QualifiedTail::Subscripted(sub)) => {
                        let sub = self.get(sub);
                        rest.push(IndirPart::Subscript(&sub.subscript));
                        if let Some(ref more) = sub.rest {
                            rest.extend(self.indirection_parts(more));
                        }
                    }
                }
            }
        }
        Ok((names, star, rest))
    }

    /// The tail of a qualified reference after its dotted names, if any.
    fn qref_tail(
        &self,
        q: &'a pgtk_sql::ast::shared::expr::QualifiedRef<'a>,
    ) -> Option<&'a pgtk_sql::ast::shared::expr::QualifiedTail<'a>> {
        use pgtk_sql::ast::shared::expr::QualifiedPath;
        match self.get(&self.get(q).path) {
            QualifiedPath::Star(_) => None,
            QualifiedPath::Attrs(a) => self.get(a).tail.as_ref().map(|t| self.get(t)),
        }
    }

    /// The call of a dotted function name: `s.f(x)` or `s.t(10) 'v'`.
    fn qref_call(
        &self,
        q: &'a pgtk_sql::ast::shared::expr::QualifiedRef<'a>,
    ) -> Option<&'a pgtk_sql::ast::shared::expr::FunctionCallTail<'a>> {
        match self.qref_tail(q) {
            Some(pgtk_sql::ast::shared::expr::QualifiedTail::Call(call)) => Some(call),
            _ => None,
        }
    }

    /// Whether a qualified reference is `func_name Sconst`: `s.t 'v'`.
    fn qref_typed_literal(&self, q: &'a pgtk_sql::ast::shared::expr::QualifiedRef<'a>) -> bool {
        matches!(
            self.qref_tail(q),
            Some(pgtk_sql::ast::shared::expr::QualifiedTail::TypedLiteral(_))
        )
    }

    /// Whether a qualified reference is a function call or a typed literal,
    /// not a column reference.
    fn qref_function(&self, q: &'a pgtk_sql::ast::shared::expr::QualifiedRef<'a>) -> bool {
        self.qref_call(q).is_some() || self.qref_typed_literal(q)
    }

    /// Whether a qualified reference ends in `.*`.
    fn qref_star(&self, q: &'a pgtk_sql::ast::shared::expr::QualifiedRef<'a>) -> bool {
        use pgtk_sql::ast::shared::expr::{Indirection, QualifiedPath, QualifiedTail};
        if matches!(self.get(&self.get(q).path), QualifiedPath::Star(_)) {
            return true;
        }
        match self.qref_tail(q) {
            Some(QualifiedTail::Star(_)) => true,
            Some(QualifiedTail::Subscripted(sub)) => {
                self.get(sub).rest.as_ref().is_some_and(|more| {
                    matches!(
                        self.get(more),
                        Indirection::Star(_) | Indirection::ElementsStar(..)
                    )
                })
            }
            _ => false,
        }
    }

    /// Whether a qualified reference selects a field or a subscript past
    /// `t.a`: `t.a.b`, `t.a[1]`.
    fn qref_indirect(&self, q: &'a pgtk_sql::ast::shared::expr::QualifiedRef<'a>) -> bool {
        use pgtk_sql::ast::shared::expr::QualifiedPath;
        match self.get(&self.get(q).path) {
            QualifiedPath::Star(_) => false,
            QualifiedPath::Attrs(a) => {
                let a = self.get(a);
                self.list(&a.attrs).len() > 1 || a.tail.is_some()
            }
        }
    }

    /// The parts of an [`Indirection`](pgtk_sql::ast::shared::expr::Indirection).
    fn indirection_parts(
        &self,
        i: &'a pgtk_sql::ast::shared::expr::Indirection<'a>,
    ) -> Vec<IndirPart<'a>> {
        use pgtk_sql::ast::shared::expr::{Indirection, IndirectionEl};
        let elements = |list: &'a [IndirectionEl<'a>]| {
            list.iter()
                .map(|el| match self.get(el) {
                    IndirectionEl::Subscript(b) => IndirPart::Subscript(b),
                    IndirectionEl::Field(f) => IndirPart::Field(f),
                })
                .collect::<Vec<_>>()
        };
        match self.get(i) {
            Indirection::Star(_) => vec![IndirPart::Star],
            Indirection::Elements(list) => elements(list),
            Indirection::ElementsStar(list, _) => {
                let mut parts = elements(list);
                parts.push(IndirPart::Star);
                parts
            }
        }
    }

    /// The elements of the indirection of an assignment target: `SET a[1].b
    /// = ...`, `INSERT INTO t (a[1].b)`. `transformAssignmentIndirection`
    /// refuses a `.*`.
    fn assignment_indirection(
        &self,
        i: Option<&'a pgtk_sql::ast::shared::expr::Indirection<'a>>,
    ) -> Result<Vec<&'a IndirectionEl<'a>>> {
        use pgtk_sql::ast::shared::expr::Indirection;
        let Some(i) = i else {
            return Ok(Vec::new());
        };
        match self.get(i) {
            Indirection::Elements(list) => Ok(self.refs(list)),
            Indirection::Star(_) | Indirection::ElementsStar(..) => Err(Diagnostic::new(
                "0A000",
                "row expansion via \"*\" is not supported here",
            )
            .at(self.span(i).start)
            .into()),
        }
    }

    /// The parts of the indirection of an unqualified column reference:
    /// its subscript and the elements after it.
    fn column_ref_parts(
        &self,
        i: Option<&'a pgtk_sql::ast::shared::expr::SubscriptedIndirection<'a>>,
    ) -> Vec<IndirPart<'a>> {
        let Some(i) = i else {
            return Vec::new();
        };
        let i = self.get(i);
        let mut parts = vec![IndirPart::Subscript(&i.subscript)];
        parts.extend(self.opt_indirection_parts(i.rest.as_ref()));
        parts
    }

    /// The parts of an optional indirection chain; none when it is absent.
    fn opt_indirection_parts(
        &self,
        i: Option<&'a pgtk_sql::ast::shared::expr::Indirection<'a>>,
    ) -> Vec<IndirPart<'a>> {
        i.map_or_else(Vec::new, |i| self.indirection_parts(i))
    }

    /// `FigureColnameInternal`.
    fn figure_colname(&self, handle: &'a Expr<'a>) -> Colname {
        let none = Colname {
            name: None,
            strength: 0,
        };
        match self.get(handle) {
            Expr::ColumnRef(c) => {
                let c = self.get(c);
                // A_Indirection: the last field name after a subscript.
                let mut name =
                    self.last_field_name(&self.column_ref_parts(c.indirection.as_deref()));
                if name.is_none() {
                    name = self.col_id(&c.name).ok().map(|(n, _)| n);
                }
                Colname { name, strength: 2 }
            }
            Expr::QualRef(q) => {
                let q_handle = q;
                if self.qref_function(q_handle) {
                    return Colname {
                        name: self
                            .qualified_names(q_handle)
                            .ok()
                            .and_then(|(n, _)| n.last().cloned()),
                        strength: 2,
                    };
                }
                match self.qualified_parts(q_handle) {
                    Ok((names, _, rest)) => {
                        // The last field name, through any subscripts.
                        let mut name = None;
                        for part in rest {
                            if let IndirPart::Field(f) = part {
                                name = self.alias_name(&self.get(f).name).ok().map(|(n, _)| n);
                            }
                        }
                        Colname {
                            name: name.or_else(|| names.last().cloned()),
                            strength: 2,
                        }
                    }
                    Err(_) => none,
                }
            }
            Expr::Overlaps(..) => Colname {
                name: Some("overlaps".to_owned()),
                strength: 2,
            },
            Expr::Grouping(_) => Colname {
                name: Some("grouping".to_owned()),
                strength: 2,
            },
            Expr::XmlElement(_) => Colname {
                name: Some("xmlelement".to_owned()),
                strength: 2,
            },
            Expr::XmlForest(_) => Colname {
                name: Some("xmlforest".to_owned()),
                strength: 2,
            },
            Expr::XmlParse(_) => Colname {
                name: Some("xmlparse".to_owned()),
                strength: 2,
            },
            Expr::XmlPi(_) => Colname {
                name: Some("xmlpi".to_owned()),
                strength: 2,
            },
            Expr::XmlRoot(_) => Colname {
                name: Some("xmlroot".to_owned()),
                strength: 2,
            },
            Expr::XmlSerialize(_) => Colname {
                name: Some("xmlserialize".to_owned()),
                strength: 2,
            },
            Expr::XmlExists(_) => Colname {
                name: Some("xmlexists".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg16")]
            Expr::JsonObject(o) => {
                // JSON_OBJECT(a, b), the plain function, is named the same.
                let _ = o;
                Colname {
                    name: Some("json_object".to_owned()),
                    strength: 2,
                }
            }
            #[cfg(feature = "since-pg16")]
            Expr::JsonArray(_) => Colname {
                name: Some("json_array".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg16")]
            Expr::JsonObjectAgg(_) => Colname {
                name: Some("json_objectagg".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg16")]
            Expr::JsonArrayAgg(_) => Colname {
                name: Some("json_arrayagg".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg17")]
            Expr::JsonCtor(_) => Colname {
                name: Some("json".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg17")]
            Expr::JsonScalar(_) => Colname {
                name: Some("json_scalar".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg17")]
            Expr::JsonSerialize(_) => Colname {
                name: Some("json_serialize".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg17")]
            Expr::MergeAction(_) => Colname {
                name: Some("merge_action".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg17")]
            Expr::JsonExists(_) => Colname {
                name: Some("json_exists".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg17")]
            Expr::JsonQuery(_) => Colname {
                name: Some("json_query".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg17")]
            Expr::JsonValue(_) => Colname {
                name: Some("json_value".to_owned()),
                strength: 2,
            },
            Expr::Func(f) => {
                let f = self.get(f);
                let name = self.fold_word_name(self.type_function_word(&f.name)).ok();
                Colname { name, strength: 2 }
            }
            Expr::NullIf(_) => Colname {
                name: Some("nullif".to_owned()),
                strength: 2,
            },
            Expr::AtTimeZone(..) => Colname {
                name: Some("timezone".to_owned()),
                strength: 2,
            },
            #[cfg(feature = "since-pg17")]
            Expr::AtLocal(_) => Colname {
                name: Some("timezone".to_owned()),
                strength: 2,
            },
            Expr::XmlConcat(_) => Colname {
                name: Some("xmlconcat".to_owned()),
                strength: 2,
            },
            Expr::Extract(_) => Colname {
                name: Some("extract".to_owned()),
                strength: 2,
            },
            Expr::Position(_) => Colname {
                name: Some("position".to_owned()),
                strength: 2,
            },
            Expr::Overlay(_) => Colname {
                name: Some("overlay".to_owned()),
                strength: 2,
            },
            Expr::Substring(_) => Colname {
                name: Some("substring".to_owned()),
                strength: 2,
            },
            Expr::Trim(t) => {
                let inner = self.get(&self.get(t).inner);
                let n = match inner.dir.as_ref().map(|d| self.get(d)) {
                    Some(TrimDir::Leading) => "ltrim",
                    Some(TrimDir::Trailing) => "rtrim",
                    _ => "btrim",
                };
                Colname {
                    name: Some(n.to_owned()),
                    strength: 2,
                }
            }
            Expr::TimestampLit(t) => {
                let tz = matches!(
                    self.get(t).tz.as_ref().map(|z| self.get(z)),
                    Some(TimeZoneQualifier::With)
                );
                Colname {
                    name: Some(if tz { "timestamptz" } else { "timestamp" }.to_owned()),
                    strength: 1,
                }
            }
            Expr::TimeLit(t) => {
                let tz = matches!(
                    self.get(t).tz.as_ref().map(|z| self.get(z)),
                    Some(TimeZoneQualifier::With)
                );
                Colname {
                    name: Some(if tz { "timetz" } else { "time" }.to_owned()),
                    strength: 1,
                }
            }
            Expr::IntervalLit(_) => Colname {
                name: Some("interval".to_owned()),
                strength: 1,
            },
            Expr::Normalize(_) => Colname {
                name: Some("normalize".to_owned()),
                strength: 2,
            },
            Expr::CollationFor(_) => Colname {
                name: Some("pg_collation_for".to_owned()),
                strength: 2,
            },
            Expr::Coalesce(_) => Colname {
                name: Some("coalesce".to_owned()),
                strength: 2,
            },
            Expr::Greatest(_) => Colname {
                name: Some("greatest".to_owned()),
                strength: 2,
            },
            Expr::Least(_) => Colname {
                name: Some("least".to_owned()),
                strength: 2,
            },
            Expr::Array(_) => Colname {
                name: Some("array".to_owned()),
                strength: 2,
            },
            Expr::RowExpr(_) => Colname {
                name: Some("row".to_owned()),
                strength: 2,
            },
            Expr::Exists(_) => Colname {
                name: Some("exists".to_owned()),
                strength: 2,
            },
            Expr::Case(c) => {
                // FigureColname looks at the ELSE result; "case" otherwise.
                let c = self.get(c);
                let else_expr = self.case_else(&c.body);
                let inner = else_expr.map(|e| self.figure_colname(e));
                match inner {
                    Some(inner) if inner.strength > 1 => inner,
                    _ => Colname {
                        name: Some("case".to_owned()),
                        strength: 1,
                    },
                }
            }
            Expr::Cast(inner, cast_type) => {
                let inner = self.figure_colname(inner);
                if inner.strength > 1 {
                    return inner;
                }
                Colname {
                    name: self.cast_type_last_name(cast_type),
                    strength: 1,
                }
            }
            Expr::CastCall(c) => {
                let c = self.get(c);
                let inner = self.get(&c.inner);
                let name = self.figure_colname(&inner.value);
                if name.strength > 1 {
                    return name;
                }
                Colname {
                    name: self.cast_type_last_name(&inner.target),
                    strength: 1,
                }
            }
            // TREAT is a FuncCall named after the type, so `FigureColname`
            // sees the name of that type.
            Expr::Treat(t) => Colname {
                name: self.cast_type_last_name(&self.get(&self.get(t).inner).target),
                strength: 2,
            },
            Expr::CastFunc(f) => Colname {
                name: self.typed_literal_type_name(f),
                strength: 1,
            },
            Expr::Collate(inner, _) => self.figure_colname(inner),
            Expr::Parenthesized(p) => {
                let p = self.get(p);
                // A_Indirection: the last field name, if any.
                let name =
                    self.last_field_name(&self.opt_indirection_parts(p.indirection.as_ref()));
                if name.is_some() {
                    return Colname { name, strength: 2 };
                }
                self.figure_colname(&p.expr)
            }
            Expr::ImplicitRow(_) => Colname {
                name: Some("row".to_owned()),
                strength: 2,
            },
            Expr::User => Colname {
                name: Some("user".to_owned()),
                strength: 2,
            },
            Expr::SqlValue(v) => Colname {
                name: Some(self.sql_value_keyword(v).0.to_owned()),
                strength: 2,
            },
            // EXPR_SUBLINK: the name of the subquery's single column.
            Expr::SubSelect(_) => match self.sublink_names.get(handle) {
                Some(name) => Colname {
                    name: Some(name.clone()),
                    strength: 2,
                },
                None => none,
            },
            Expr::SubSelectIndirection(q) => {
                // A_Indirection: the last field name, else the sublink's.
                let name = self
                    .last_field_name(&self.indirection_parts(&self.get(q).indirection))
                    .or_else(|| self.sublink_names.get(handle).cloned());
                if name.is_some() {
                    Colname { name, strength: 2 }
                } else {
                    none
                }
            }
            Expr::PositionalParam(_) => none,
            _ => none,
        }
    }

    /// The last field name of an `A_Indirection`, if any.
    fn last_field_name(&self, parts: &[IndirPart<'a>]) -> Option<String> {
        parts.iter().rev().find_map(|ind| match *ind {
            IndirPart::Field(f) => self.alias_name(&self.get(f).name).ok().map(|(n, _)| n),
            _ => None,
        })
    }

    fn case_else(
        &self,
        body: &'a pgtk_sql::ast::shared::expr::CaseBody<'a>,
    ) -> Option<&'a Expr<'a>> {
        let else_clause = match self.get(body) {
            CaseBody::Searched(s) => self.get(s).else_clause.as_ref(),
            CaseBody::Simple(s) => self.get(s).else_clause.as_ref(),
        };
        else_clause.map(|e| self.get(&self.get(e).result))
    }

    /// The last name of a cast's type name, as `FigureColname` uses it.
    fn cast_type_last_name(
        &self,
        cast_type: &'a pgtk_sql::ast::shared::expr::CastType<'a>,
    ) -> Option<String> {
        let tn = self.type_name(cast_type).ok()?;
        Some(tn.name)
    }

    fn typed_literal_type_name(&self, f: &'a TypeCastFunc<'a>) -> Option<String> {
        match self.get(f) {
            TypeCastFunc::Fixed(fixed) => {
                let fixed = self.get(fixed);
                let (name, _) = self.fixed_type(&fixed.type_name).ok()?;
                Some(name.to_owned())
            }
            #[cfg(feature = "since-pg17")]
            TypeCastFunc::Json(_) => Some("json".to_owned()),
            TypeCastFunc::Named(named) => {
                let named = self.get(named);
                self.fold_word_name(self.type_function_word(&named.type_name))
                    .ok()
            }
        }
    }

    // ----- type names -----

    /// The `TypeName` a cast's type syntax means, with `gram.y`'s
    /// `SystemTypeName` mapping for the SQL-standard spellings.
    fn type_name(
        &self,
        cast_type: &'a pgtk_sql::ast::shared::expr::CastType<'a>,
    ) -> Result<TypeName> {
        let ct = self.get(cast_type);
        let location = self.span(cast_type).start;
        let array_dims = match ct.array.as_ref().map(|array| self.get(array)) {
            None => 0,
            Some(TypeArray::Bounds(bounds)) => self.list(bounds).len(),
            Some(TypeArray::Keyword(_)) => 1,
        };
        self.simple_type_name(&ct.head, array_dims, location)
    }

    /// The `TypeName` of a `GenericType` with the parts `first` and `rest`.
    fn dotted_type_name(
        &self,
        first: String,
        rest: &'a [TypeNameAttr<'a>],
        typmods: Vec<TypmodArg>,
        array_dims: usize,
        location: usize,
    ) -> Result<TypeName> {
        let mut parts = vec![first];
        for attr in rest {
            parts.push(self.col_label(&self.get(attr).name)?);
        }
        if parts.len() > 2 {
            return Err(unsupported(
                "catalog-qualified type name",
                Some(location..location),
            ));
        }
        let name = parts.pop().expect("at least one part");
        Ok(TypeName {
            schema: parts.pop(),
            name,
            typmods,
            array_dims,
            location,
        })
    }

    /// The `TypeName` of a `SimpleTypename`, with `array_dims` array
    /// dimensions.
    fn simple_type_name(
        &self,
        head: &'a CastTypeHead<'a>,
        array_dims: usize,
        location: usize,
    ) -> Result<TypeName> {
        let (schema, name, typmods) = match self.get(head) {
            CastTypeHead::Numeric(n) => {
                let (name, typmods) = self.numeric_type(n)?;
                (Some("pg_catalog"), name.to_owned(), typmods)
            }
            CastTypeHead::Bit(b) => {
                let (name, typmods) = self.bit_type(b)?;
                (Some("pg_catalog"), name.to_owned(), typmods)
            }
            CastTypeHead::Character(c) => {
                let (name, typmods) = self.character_type(c);
                (Some("pg_catalog"), name.to_owned(), typmods)
            }
            #[cfg(feature = "since-pg17")]
            CastTypeHead::Json => (Some("pg_catalog"), "json".to_owned(), Vec::new()),
            CastTypeHead::Generic(g) => {
                let g = self.get(g);
                let typmods = match g.modifiers {
                    Some(ref p) => self.typmod_args(p)?,
                    None => Vec::new(),
                };
                let (schema, name) = match self.get(&g.name) {
                    GenericTypeName::Bool => (Some("pg_catalog"), "bool".to_owned()),
                    GenericTypeName::Text => (Some("pg_catalog"), "text".to_owned()),
                    GenericTypeName::Serial => (None, "serial".to_owned()),
                    GenericTypeName::Unknown => (Some("pg_catalog"), "unknown".to_owned()),
                    GenericTypeName::Qualified(name) => {
                        let name = self.get(name);
                        let first = match name.first {
                            TypeNameKeyword::Bool => "bool",
                            TypeNameKeyword::Text => "text",
                            TypeNameKeyword::Serial => "serial",
                            TypeNameKeyword::Unknown => "unknown",
                        };
                        return self.dotted_type_name(
                            first.to_owned(),
                            self.list(&name.rest),
                            typmods,
                            array_dims,
                            location,
                        );
                    }
                    GenericTypeName::Ident(ident) => {
                        let ident = self.get(ident);
                        let word = match self.get(&ident.first) {
                            pgtk_sql::tokens::type_name_ident::Text(t) => self.plain_word(t),
                            pgtk_sql::tokens::type_name_ident::Unicode(u) => self.unicode_word(u),
                        };
                        return self.dotted_type_name(
                            self.fold_word(word, word.start)?,
                            self.list(&ident.rest),
                            typmods,
                            array_dims,
                            location,
                        );
                    }
                };
                (schema, name, typmods)
            }
            CastTypeHead::DateTime(d) => {
                let d = self.get(d);
                let tz = matches!(
                    d.tz.as_ref().map(|t| self.get(t)),
                    Some(TimeZoneQualifier::With)
                );
                let name = match (self.get(&d.base), tz) {
                    (DateTimeCastTypeName::Timestamp, false) => "timestamp",
                    (DateTimeCastTypeName::Timestamp, true) => "timestamptz",
                    (DateTimeCastTypeName::Time, false) => "time",
                    (DateTimeCastTypeName::Time, true) => "timetz",
                };
                let typmods = d
                    .precision
                    .as_ref()
                    .map(|p| vec![TypmodArg::Integer(self.iconst_precision(p))])
                    .unwrap_or_default();
                (Some("pg_catalog"), name.to_owned(), typmods)
            }
            CastTypeHead::Interval(i) => {
                let i = self.get(i);
                let typmods = match i.modifier.as_ref().map(|m| self.get(m)) {
                    None => Vec::new(),
                    Some(IntervalCastTypeModifier::Precision(p)) => vec![
                        TypmodArg::Integer(0x7fff),
                        TypmodArg::Integer(self.iconst_precision(p)),
                    ],
                    Some(IntervalCastTypeModifier::Qualifier(q)) => {
                        let (fields, precision) = self.interval_qualifier(q);
                        let mut v = vec![TypmodArg::Integer(i64::from(fields))];
                        if let Some(p) = precision {
                            v.push(TypmodArg::Integer(p));
                        }
                        v
                    }
                };
                (Some("pg_catalog"), "interval".to_owned(), typmods)
            }
        };
        Ok(TypeName {
            schema: schema.map(str::to_owned),
            name,
            typmods,
            array_dims,
            location,
        })
    }

    /// `SQLValueFunction`: the type of a bare keyword such as
    /// `current_user`, or `None` for an ordinary name.
    fn sql_value_function(&self, name: &str) -> Option<TypeRef> {
        let b = match name {
            "current_date" => Builtin::Date,
            "current_time" => Builtin::Timetz,
            "current_timestamp" => Builtin::Timestamptz,
            "localtime" => Builtin::Time,
            "localtimestamp" => Builtin::Timestamp,
            "current_role" | "current_user" | "session_user" | "user" | "current_catalog"
            | "current_schema" => Builtin::Name,
            _ => return None,
        };
        Some(self.types().builtin(b))
    }

    /// The name of a `SQLValueFunction` keyword, as `FigureColname` gives
    /// it, and its precision, if written.
    fn sql_value_keyword(&self, v: &'a SqlValueFunction<'a>) -> (&'static str, Option<i64>) {
        match self.get(v) {
            SqlValueFunction::CurrentCatalog => ("current_catalog", None),
            SqlValueFunction::CurrentDate => ("current_date", None),
            SqlValueFunction::CurrentRole => ("current_role", None),
            SqlValueFunction::CurrentSchema => ("current_schema", None),
            SqlValueFunction::CurrentUser => ("current_user", None),
            SqlValueFunction::SessionUser => ("session_user", None),
            #[cfg(feature = "since-pg16")]
            SqlValueFunction::SystemUser => ("system_user", None),
            SqlValueFunction::Precision(p) => {
                let p = self.get(p);
                let name = match self.get(&p.name) {
                    PrecisionSqlValueFuncName::CurrentTime => "current_time",
                    PrecisionSqlValueFuncName::CurrentTimestamp => "current_timestamp",
                    PrecisionSqlValueFuncName::LocalTime => "localtime",
                    PrecisionSqlValueFuncName::LocalTimestamp => "localtimestamp",
                };
                let precision = p.precision.as_ref().map(|q| {
                    let raw = self.text(&self.get(q).value);
                    crate::consts::integer_value(raw).expect("an Iconst is an int32")
                });
                (name, precision)
            }
        }
    }

    /// `transformSQLValueFunction`. `SYSTEM_USER` is not one: gram.y makes
    /// it a call of `pg_catalog.system_user()`.
    fn sql_value(
        &mut self,
        handle: &'a Expr<'a>,
        name: &str,
        precision: Option<i64>,
        location: usize,
    ) -> Result<Typed> {
        if name == "system_user" {
            let name = ObjectName {
                schema: Some("pg_catalog".to_owned()),
                name: name.to_owned(),
            };
            return self.resolve_call(handle, name, &[], &[], location, None);
        }
        let ty = self
            .sql_value_function(name)
            .expect("every SQLValueFunction keyword has a type");
        // anytime_typmod_check: a precision above 6 is reduced to 6.
        let typmod = precision.map_or(-1, |p| p.min(6) as i32);
        Ok(Typed {
            ty,
            typmod,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// gram.y `Numeric`: the `pg_catalog` type name and its modifiers, with
    /// `opt_float`'s precision rule for `FLOAT(p)`.
    fn numeric_type(&self, n: &'a NumericType<'a>) -> Result<(&'static str, Vec<TypmodArg>)> {
        Ok(match self.get(n) {
            NumericType::Int | NumericType::Integer => ("int4", Vec::new()),
            NumericType::Smallint => ("int2", Vec::new()),
            NumericType::Bigint => ("int8", Vec::new()),
            NumericType::Real => ("float4", Vec::new()),
            NumericType::DoublePrecision => ("float8", Vec::new()),
            NumericType::Boolean => ("bool", Vec::new()),
            NumericType::Decimal(d) => {
                let typmods = match self.get(d).modifiers {
                    Some(ref p) => self.typmod_args(p)?,
                    None => Vec::new(),
                };
                ("numeric", typmods)
            }
            // opt_float: pgtk-sql refuses a precision outside 1..53.
            NumericType::Float(f) => match self.get(f).precision {
                Some(ref p) if self.float_precision(p) <= 24 => ("float4", Vec::new()),
                _ => ("float8", Vec::new()),
            },
        })
    }

    /// gram.y `Bit`: the `pg_catalog` type name and its modifiers.
    fn bit_type(&self, b: &'a BitType<'a>) -> Result<(&'static str, Vec<TypmodArg>)> {
        let b = self.get(b);
        let typmods = match b.modifiers {
            Some(ref p) => self.typmod_args(p)?,
            None => Vec::new(),
        };
        Ok((if b.varying { "varbit" } else { "bit" }, typmods))
    }

    /// gram.y `Character`: the `pg_catalog` type name and its length.
    fn character_type(&self, c: &'a CharacterType<'a>) -> (&'static str, Vec<TypmodArg>) {
        let c = self.get(c);
        let name = match self.get(&c.name) {
            CharacterTypeName::NationalCharacterVarying
            | CharacterTypeName::NationalCharVarying
            | CharacterTypeName::CharacterVarying
            | CharacterTypeName::CharVarying
            | CharacterTypeName::NcharVarying
            | CharacterTypeName::Varchar => "varchar",
            CharacterTypeName::NationalCharacter
            | CharacterTypeName::NationalChar
            | CharacterTypeName::Character
            | CharacterTypeName::Char
            | CharacterTypeName::Nchar => "bpchar",
        };
        let typmods = c
            .length
            .as_ref()
            .map(|p| vec![TypmodArg::Integer(self.iconst_precision(p))])
            .unwrap_or_default();
        (name, typmods)
    }

    /// gram.y `ConstTypename` for a fixed-keyword typed literal.
    fn fixed_type(
        &self,
        f: &'a FixedTypeCastFuncName<'a>,
    ) -> Result<(&'static str, Vec<TypmodArg>)> {
        match self.get(f) {
            FixedTypeCastFuncName::Numeric(n) => self.numeric_type(n),
            FixedTypeCastFuncName::Bit(b) => self.bit_type(b),
            FixedTypeCastFuncName::Character(c) => Ok(self.character_type(c)),
        }
    }

    /// gram.y `opt_float`'s `'(' Iconst ')'`.
    fn float_precision(&self, p: &'a FloatPrecision<'a>) -> i64 {
        let raw = self.text(&self.get(p).value);
        crate::consts::integer_value(raw).expect("an Iconst is an int32")
    }

    /// gram.y `'(' Iconst ')'`. The grammar admits only an unsigned
    /// integer that fits in `int32`.
    fn iconst_precision(&self, p: &'a IconstPrecision<'a>) -> i64 {
        let raw = self.text(&self.get(p).value);
        crate::consts::integer_value(raw).expect("an Iconst is an int32")
    }

    fn interval_qualifier(&self, q: &'a IntervalQualifier<'a>) -> (i32, Option<i64>) {
        const YEAR: i32 = 4;
        const MONTH: i32 = 2;
        const DAY: i32 = 8;
        const HOUR: i32 = 1024;
        const MINUTE: i32 = 2048;
        const SECOND: i32 = 4096;
        let precision =
            |h: &'a pgtk_sql::ast::shared::expr::SecondWithPrecision<'a>| -> Option<i64> {
                self.get(h)
                    .precision
                    .as_ref()
                    .map(|p| self.iconst_precision(p))
            };
        match self.get(q) {
            IntervalQualifier::Year => (YEAR, None),
            IntervalQualifier::Month => (MONTH, None),
            IntervalQualifier::Day => (DAY, None),
            IntervalQualifier::Hour => (HOUR, None),
            IntervalQualifier::Minute => (MINUTE, None),
            IntervalQualifier::Second(p) => (SECOND, precision(p)),
            IntervalQualifier::YearToMonth => (YEAR | MONTH, None),
            IntervalQualifier::DayToHour => (DAY | HOUR, None),
            IntervalQualifier::DayToMinute => (DAY | HOUR | MINUTE, None),
            IntervalQualifier::DayToSecond(p) => (DAY | HOUR | MINUTE | SECOND, precision(p)),
            IntervalQualifier::HourToMinute => (HOUR | MINUTE, None),
            IntervalQualifier::HourToSecond(p) => (HOUR | MINUTE | SECOND, precision(p)),
            IntervalQualifier::MinuteToSecond(p) => (MINUTE | SECOND, precision(p)),
        }
    }

    /// The constant that gram.y makes of a type modifier. `doNegate` folds a
    /// minus sign into a numeric constant, and parentheses leave no node.
    fn typmod_of_expr(&self, e: &'a Expr<'a>) -> Result<TypmodArg> {
        Ok(match self.get(e) {
            Expr::IntegerLit(t) => {
                let text = self.text(t);
                match crate::consts::integer_value(text).and_then(|v| i32::try_from(v).ok()) {
                    Some(v) => TypmodArg::Integer(v.into()),
                    // A larger integer is a float constant.
                    None => TypmodArg::Text(text.to_owned()),
                }
            }
            Expr::NumericLit(t) => TypmodArg::Text(self.text(t).to_owned()),
            Expr::Neg(inner) => match (self.typmod_of_expr(inner)?, self.is_number(inner)) {
                (TypmodArg::Integer(v), true) => TypmodArg::Integer(-v),
                (TypmodArg::Text(text), true) => TypmodArg::Text(match text.strip_prefix('-') {
                    Some(positive) => positive.to_owned(),
                    None => format!("-{text}"),
                }),
                _ => TypmodArg::Invalid,
            },
            Expr::StringLit(s) => TypmodArg::Text(self.string_value(match self.get(s) {
                StringLitSeq0::Single(t) => self.text(t),
                StringLitSeq0::Sequence(t) => self.text(t),
            })),
            Expr::EscapeStringLit(t) => TypmodArg::Text(self.string_value(self.text(t))),
            Expr::DollarStringLit(t) => TypmodArg::Text(self.string_value(self.text(t))),
            Expr::UnicodeStringLit(u) => TypmodArg::Text(self.unicode_string_value(self.get(u))),
            Expr::ColumnRef(c) => {
                let c = self.get(c);
                if c.indirection.is_none() {
                    TypmodArg::Text(self.col_id(&c.name)?.0)
                } else {
                    TypmodArg::Invalid
                }
            }
            Expr::Parenthesized(p) if self.get(p).indirection.is_none() => {
                self.typmod_of_expr(&self.get(p).expr)?
            }
            _ => TypmodArg::Invalid,
        })
    }

    /// Whether gram.y makes a numeric constant of `e`.
    fn is_number(&self, e: &'a Expr<'a>) -> bool {
        match self.get(e) {
            Expr::IntegerLit(_) | Expr::NumericLit(_) => true,
            Expr::Neg(inner) => self.is_number(inner),
            Expr::Parenthesized(p) => {
                let p = self.get(p);
                p.indirection.is_none() && self.is_number(&p.expr)
            }
            _ => false,
        }
    }

    fn typmod_args(
        &self,
        p: &'a pgtk_sql::ast::shared::expr::TypePrecision<'a>,
    ) -> Result<Vec<TypmodArg>> {
        let args = self.list(&self.get(p).args);
        args.iter().map(|arg| self.typmod_of_expr(arg)).collect()
    }

    // ----- expressions -----

    /// An EXPR_SUBLINK: the type of the subquery's single column.
    fn expr_sublink(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        sub: &'a Subquery<'a>,
        location: usize,
    ) -> Result<Typed> {
        self.sublinks.insert(handle);
        let columns = self.sublink_columns(scope, handle, sub)?;
        if let Some(first) = columns.first() {
            self.sublink_names.insert(handle, first.name.clone());
        }
        if columns.len() != 1 {
            return Err(
                Diagnostic::new("42601", "subquery must return only one column")
                    .at(location)
                    .into(),
            );
        }
        Ok(Typed {
            ty: columns[0].ty,
            typmod: columns[0].typmod,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// `transformMergeSupportFunc`: `MERGE_ACTION()` is `text`, and only the
    /// RETURNING list of a MERGE may use it.
    fn merge_action(&self, location: usize) -> Result<Typed> {
        // Before 17 it is a function like any other, and no catalog has it.
        if self.settings.target_version() < TargetVersion::Pg17 {
            let name = ObjectName {
                schema: None,
                name: "merge_action".to_owned(),
            };
            return Err(self
                .resolver
                .undefined_function(&name, &[], &[], "function", location)
                .into());
        }
        if self.expr_kind != ExprKind::MergeReturning
            && !self.outer_kinds.contains(&ExprKind::MergeReturning)
        {
            return Err(Diagnostic::new(
                "42601",
                "MERGE_ACTION() can only be used in the RETURNING list of a MERGE command",
            )
            .at(location)
            .into());
        }
        Ok(Typed {
            ty: self.types().builtin(Builtin::Text),
            typmod: -1,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// `transformExprRecurse`. Records the expression's type and returns
    /// its type facts.
    fn expr(&mut self, scope: &Scope, handle: &'a Expr<'a>) -> Result<Typed> {
        let top = self.expr_depth == 0;
        self.expr_depth += 1;
        let typed = self.expr_inner(scope, handle);
        self.expr_depth -= 1;
        let typed = typed?;
        self.record_type(handle, &typed);
        if top {
            self.clause_exprs.push(handle);
        }
        Ok(typed)
    }

    fn expr_inner(&mut self, scope: &Scope, handle: &'a Expr<'a>) -> Result<Typed> {
        let location = self.span(handle).start;
        let node = self.get(handle);
        match node {
            Expr::IntegerLit(t) => {
                let text = self.text(t);
                Ok(make_const(
                    self.types(),
                    LiteralKind::Integer,
                    text,
                    location,
                ))
            }
            Expr::NumericLit(t) => {
                let text = self.text(t);
                Ok(make_const(self.types(), LiteralKind::Float, text, location))
            }
            Expr::StringLit(s) => {
                let text = match self.get(s) {
                    StringLitSeq0::Single(t) => self.text(t),
                    StringLitSeq0::Sequence(t) => self.text(t),
                };
                let inner = self.string_value(text);
                Ok(make_const(
                    self.types(),
                    LiteralKind::String,
                    &inner,
                    location,
                ))
            }
            Expr::EscapeStringLit(t) => {
                let text = self.string_value(self.text(t));
                Ok(make_const(
                    self.types(),
                    LiteralKind::String,
                    &text,
                    location,
                ))
            }
            Expr::DollarStringLit(t) => {
                let text = self.string_value(self.text(t));
                Ok(make_const(
                    self.types(),
                    LiteralKind::String,
                    &text,
                    location,
                ))
            }
            Expr::UnicodeStringLit(u) => {
                let u = self.get(u);
                let text = self.unicode_string_value(u);
                Ok(make_const(
                    self.types(),
                    LiteralKind::String,
                    &text,
                    location,
                ))
            }
            Expr::BitStringLit(t) => {
                let text = self.text(t);
                check_bit_digits(text, location)?;
                Ok(make_const(
                    self.types(),
                    LiteralKind::BitString,
                    text,
                    location,
                ))
            }
            Expr::HexStringLit(t) => {
                let text = self.text(t);
                check_bit_digits(text, location)?;
                Ok(make_const(
                    self.types(),
                    LiteralKind::BitString,
                    text,
                    location,
                ))
            }
            Expr::BoolTrue => Ok(make_const(
                self.types(),
                LiteralKind::Boolean,
                "t",
                location,
            )),
            Expr::BoolFalse => Ok(make_const(
                self.types(),
                LiteralKind::Boolean,
                "f",
                location,
            )),
            Expr::Null => Ok(make_const(self.types(), LiteralKind::Null, "", location)),
            Expr::Default => Err(Diagnostic::new(
                "42601",
                "DEFAULT is not allowed in this context",
            )
            .at(location)
            .into()),
            Expr::PositionalParam(p) if self.get(p).indirection.is_some() => Err(unsupported(
                "parameter with indirection",
                Some(location..location),
            )),
            Expr::PositionalParam(p) => {
                let p = self.get(p);
                let text = self.text(&p.param);
                let number: usize = text
                    .trim_start_matches('$')
                    .parse()
                    .map_err(|_| unsupported("parameter number", None))?;
                if number == 0 {
                    return Err(Diagnostic::new("42P02", "there is no parameter $0")
                        .at(location)
                        .into());
                }
                let ty = {
                    let mut params = self.coercer().params.borrow_mut();
                    if params.len() < number {
                        params.resize(number, None);
                    }
                    params[number - 1]
                };
                let ty = ty.unwrap_or_else(|| self.types().builtin(Builtin::Unknown));
                Ok(Typed {
                    ty,
                    typmod: -1,
                    form: Form::Param { number },
                    location,
                    returns_set: false,
                })
            }
            Expr::Neg(inner) => {
                if let Some((kind, text)) = self.negatable_literal(inner) {
                    // doNegate folds the sign into the constant.
                    return Ok(make_const(
                        self.types(),
                        kind,
                        &format!("-{text}"),
                        location,
                    ));
                }
                let inner_handle = inner;
                let arg = self.expr(scope, inner_handle)?;
                self.prefix_op(handle, "-", location, inner_handle, &arg)
            }
            Expr::Pos(inner) => {
                let inner_handle = inner;
                let arg = self.expr(scope, inner_handle)?;
                self.prefix_op(handle, "+", location, inner_handle, &arg)
            }
            Expr::ColumnRef(c) => {
                let c = self.get(c);
                if c.indirection.is_some() {
                    let (name, _) = self.col_id(&c.name)?;
                    let base = self.column_ref(scope, handle, &[name], location)?;
                    let parts = self.column_ref_parts(c.indirection.as_deref());
                    return self.indirection(scope, handle, base, Some(handle), &parts, location);
                }
                let word = self.col_id_word(&c.name);
                let (name, _) = self.col_id(&c.name)?;
                // gram.y turns these unquoted keywords into SQLValueFunction
                // nodes before any column lookup. A quoted or a `U&"..."`
                // name is never a keyword.
                if !word.raw.starts_with('"')
                    && !matches!(self.get(&c.name), ColId::Unicode(_))
                    && let Some(ty) = self.sql_value_function(&name)
                {
                    return Ok(Typed {
                        ty,
                        typmod: -1,
                        form: Form::Other,
                        location,
                        returns_set: false,
                    });
                }
                self.column_ref(scope, handle, &[name], location)
            }
            Expr::QualRef(q) => {
                let q_handle = q;
                if self.qref_typed_literal(q_handle) {
                    return Err(unsupported(
                        "qualified typed literal",
                        Some(location..location),
                    ));
                }
                if let Some(call) = self.qref_call(q_handle) {
                    // A qualified function call: s.f(...).
                    let (names, star) = self.qualified_names(q_handle)?;
                    if star {
                        return Err(unsupported(
                            "qualified star in expression",
                            Some(location..location),
                        ));
                    }
                    if names.len() > 2 {
                        return Err(unsupported(
                            "catalog-qualified function name",
                            Some(location..location),
                        ));
                    }
                    let name = ObjectName {
                        schema: Some(names[0].clone()),
                        name: names[1].clone(),
                    };
                    return self.func_call(scope, handle, name, call, location);
                }
                let (names, star, rest) = self.qualified_parts(q_handle)?;
                if star {
                    // t.* as a value: the whole row.
                    let (schema, relname) = match names.as_slice() {
                        [r] => (None, r.as_str()),
                        [s, r] => (Some(s.as_str()), r.as_str()),
                        _ => {
                            return Err(Diagnostic::new(
                                "42601",
                                format!(
                                    "improper qualified name (too many dotted names): {}.*",
                                    names.join(".")
                                ),
                            )
                            .at(location)
                            .into());
                        }
                    };
                    let item = self.relations.refname_namespace_item(
                        scope,
                        &self.outer,
                        schema,
                        relname,
                        location,
                    )?;
                    let Some((levelsup, item)) = item else {
                        return Err(self
                            .relations
                            .error_missing_rte(scope, &self.outer, schema, relname, location)
                            .into());
                    };
                    return self.whole_row(scope, levelsup, &item, Some(handle), location);
                }
                let base = self.column_ref(scope, handle, &names, location)?;
                if rest.is_empty() {
                    return Ok(base);
                }
                self.indirection(scope, handle, base, Some(handle), &rest, location)
            }
            Expr::Func(f) => {
                let f = self.get(f);
                let word = self.type_function_word(&f.name);
                let name = ObjectName {
                    schema: None,
                    name: self.fold_word(word, location)?,
                };
                self.func_call(scope, handle, name, &f.tail, location)
            }
            Expr::Parenthesized(p) => {
                let p = self.get(p);
                let parts = self.opt_indirection_parts(p.indirection.as_ref());
                if !parts.is_empty() {
                    let base = self.expr(scope, &p.expr)?;
                    // transformIndirection locates its errors at the base.
                    let at = base.location;
                    return self.indirection(scope, handle, base, Some(&p.expr), &parts, at);
                }
                self.expr(scope, &p.expr)
            }
            Expr::ImplicitRow(row) => {
                let elements = self.implicit_row_values(row);
                self.row_expr(scope, handle, &elements, location)
            }
            Expr::SubSelect(q) => {
                let sub = &self.get(q).inner;
                self.expr_sublink(scope, handle, sub, location)
            }
            Expr::User => self.sql_value(handle, "user", None, location),
            Expr::SqlValue(v) => {
                let (name, precision) = self.sql_value_keyword(v);
                self.sql_value(handle, name, precision, location)
            }
            Expr::SubSelectIndirection(q) => {
                let q = self.get(q);
                let sub = &self.get(&q.query).inner;
                let parts = self.indirection_parts(&q.indirection);
                let base = self.expr_sublink(scope, handle, sub, location)?;
                // transformIndirection locates its errors at the base.
                let at = base.location;
                self.indirection(scope, handle, base, None, &parts, at)
            }
            Expr::RowExpr(r) => {
                let elements = self
                    .get(r)
                    .values
                    .as_ref()
                    .map_or_else(Vec::new, |v| self.refs(v));
                self.row_expr(scope, handle, &elements, location)
            }
            Expr::Exists(e) => {
                self.sublinks.insert(handle);
                let sub = &self.get(e).subquery;
                self.sublink_columns(scope, handle, sub)?;
                Ok(Typed {
                    ty: self.types().builtin(Builtin::Bool),
                    typmod: -1,
                    form: Form::Other,
                    location,
                    returns_set: false,
                })
            }
            Expr::QuantifiedComparisonCmp(l, suffix) => {
                let (l, suffix) = (l, suffix);
                let suffix = self.get(suffix);
                self.quantified(
                    scope,
                    handle,
                    l,
                    self.span(&suffix.operator),
                    &suffix.tail,
                    location,
                )
            }
            Expr::QuantifiedComparisonOp(l, suffix) => {
                let (l, suffix) = (l, suffix);
                let suffix = self.get(suffix);
                self.quantified(
                    scope,
                    handle,
                    l,
                    self.span(&suffix.operator),
                    &suffix.tail,
                    location,
                )
            }
            Expr::QuantifiedComparisonAdd(l, suffix) => {
                let (l, suffix) = (l, suffix);
                let suffix = self.get(suffix);
                self.quantified(
                    scope,
                    handle,
                    l,
                    self.span(&suffix.operator),
                    &suffix.tail,
                    location,
                )
            }
            Expr::QuantifiedComparisonMul(l, suffix) => {
                let (l, suffix) = (l, suffix);
                let suffix = self.get(suffix);
                self.quantified(
                    scope,
                    handle,
                    l,
                    self.span(&suffix.operator),
                    &suffix.tail,
                    location,
                )
            }
            Expr::QuantifiedComparisonPow(l, suffix) => {
                let (l, suffix) = (l, suffix);
                let suffix = self.get(suffix);
                self.quantified(
                    scope,
                    handle,
                    l,
                    self.span(&suffix.operator),
                    &suffix.tail,
                    location,
                )
            }
            Expr::QuantifiedComparisonLike(l, suffix) => {
                let (l, suffix) = (l, suffix);
                let suffix = self.get(suffix);
                let name = match self.get(&suffix.operator) {
                    QuantifiedLikeOperator::Like => "~~",
                    QuantifiedLikeOperator::NotLike => "!~~",
                    QuantifiedLikeOperator::Ilike => "~~*",
                    QuantifiedLikeOperator::NotIlike => "!~~*",
                };
                let op_location = self.span(&suffix.operator).start;
                let name = ObjectName {
                    schema: None,
                    name: name.to_owned(),
                };
                self.quantified_op(scope, handle, l, name, op_location, &suffix.tail)
            }
            Expr::Cast(inner, cast_type) => {
                let (inner, cast_type) = (inner, cast_type);
                let arg = self.cast_operand(scope, inner, cast_type)?;
                let inner_end = self.span(&inner).end;
                let cast_location = self.next_token_start(inner_end);
                self.type_cast(handle, inner, &arg, cast_type, cast_location)
            }
            Expr::CastCall(c) => {
                let c = self.get(c);
                let inner = self.get(&c.inner);
                let (value, target) = (&inner.value, &inner.target);
                let arg = self.cast_operand(scope, value, target)?;
                self.type_cast(handle, value, &arg, target, location)
            }
            Expr::Treat(t) => {
                // gram.y: TREAT(expr AS type) is a FuncCall named after the
                // type, through `SystemFuncName` of the last part of the
                // type name, with the expression as its only argument.
                let inner = self.get(&self.get(t).inner);
                let (value, target) = (&inner.value, &inner.target);
                let arg = self.expr(scope, value)?;
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: self.type_name(target)?.name,
                };
                self.resolve_call(handle, name, &[value], &[arg], location, None)
            }
            Expr::CastFunc(f) => self.typed_literal(handle, f, location),
            Expr::TimestampLit(t) => {
                let t = self.get(t);
                let tz = matches!(
                    t.tz.as_ref().map(|z| self.get(z)),
                    Some(TimeZoneQualifier::With)
                );
                let typmods = t
                    .precision
                    .as_ref()
                    .map(|p| vec![TypmodArg::Integer(self.iconst_precision(p))])
                    .unwrap_or_default();
                let tn = TypeName {
                    schema: Some("pg_catalog".to_owned()),
                    name: if tz { "timestamptz" } else { "timestamp" }.to_owned(),
                    typmods,
                    array_dims: 0,
                    location,
                };
                self.string_const_cast(handle, tn, &t.value, location)
            }
            Expr::TimeLit(t) => {
                let t = self.get(t);
                let tz = matches!(
                    t.tz.as_ref().map(|z| self.get(z)),
                    Some(TimeZoneQualifier::With)
                );
                let typmods = t
                    .precision
                    .as_ref()
                    .map(|p| vec![TypmodArg::Integer(self.iconst_precision(p))])
                    .unwrap_or_default();
                let tn = TypeName {
                    schema: Some("pg_catalog".to_owned()),
                    name: if tz { "timetz" } else { "time" }.to_owned(),
                    typmods,
                    array_dims: 0,
                    location,
                };
                self.string_const_cast(handle, tn, &t.value, location)
            }
            Expr::IntervalLit(i) => {
                let i = self.get(i);
                // gram.y: INTERVAL '(' Iconst ')' Sconst carries
                // [FULL_RANGE, precision]; INTERVAL Sconst opt_interval carries
                // the qualifier's [fields] or [fields, precision].
                let mut typmods = Vec::new();
                let value = match self.get(&i.form) {
                    IntervalLitForm::Precision(p) => {
                        let p = self.get(p);
                        typmods.push(TypmodArg::Integer(0x7fff));
                        typmods.push(TypmodArg::Integer(self.iconst_precision(&p.precision)));
                        &p.value
                    }
                    IntervalLitForm::Qualified(q) => {
                        let q = self.get(q);
                        if let Some(qualifier) = &q.qualifier {
                            let (fields, precision) = self.interval_qualifier(qualifier);
                            typmods.push(TypmodArg::Integer(i64::from(fields)));
                            if let Some(p) = precision {
                                typmods.push(TypmodArg::Integer(p));
                            }
                        }
                        &q.value
                    }
                };
                let tn = TypeName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "interval".to_owned(),
                    typmods,
                    array_dims: 0,
                    location,
                };
                self.string_const_cast(handle, tn, value, location)
            }
            Expr::Array(a) if matches!(self.get(a), ArrayExpr::Subquery(_)) => {
                let ArrayExpr::Subquery(sub) = self.get(a) else {
                    unreachable!("matched above");
                };
                self.sublinks.insert(handle);
                let sub = &self.get(sub).subquery;
                let columns = self.sublink_columns(scope, handle, sub)?;
                if columns.len() != 1 {
                    return Err(
                        Diagnostic::new("42601", "subquery must return only one column")
                            .at(location)
                            .into(),
                    );
                }
                // get_promoted_array_type: an array stays its own type.
                let element = columns[0].ty;
                let promoted = self
                    .types()
                    .array_type(element)
                    .or_else(|| self.types().element_type(element).map(|_| element));
                let Some(array) = promoted else {
                    return Err(Diagnostic::new(
                        "42704",
                        format!(
                            "could not find array type for data type {}",
                            self.types().format(element)
                        ),
                    )
                    .into());
                };
                Ok(Typed {
                    ty: array,
                    typmod: -1,
                    form: Form::Other,
                    location,
                    returns_set: false,
                })
            }
            Expr::Array(a) => match self.get(a) {
                ArrayExpr::Subquery(_) => {
                    Err(unsupported("ARRAY(subquery)", Some(location..location)))
                }
                ArrayExpr::Bracket(b) => {
                    let elements = self.array_items(self.get(b).elements.as_ref());
                    self.array_expr(scope, &elements, location, None)
                }
            },
            Expr::Case(c) => {
                let body = &self.get(c).body;
                self.case_expr(scope, body, location)
            }
            Expr::InExpr(l, list) => {
                let (l, list) = (l, list);
                let content = &self.get(list).0;
                let op_location = self.next_token_start(self.span(&l).end);
                let items = match self.get(content) {
                    InContent::Subquery(sub) => {
                        let eq = ObjectName {
                            schema: None,
                            name: "=".to_owned(),
                        };
                        return self.sublink_comparison(scope, handle, l, eq, op_location, sub);
                    }
                    InContent::Exprs(list) => self.refs(list),
                };
                self.in_list(scope, handle, l, &items, false, op_location)
            }
            Expr::NotInExpr(l, suffix) => {
                let (l, suffix) = (l, suffix);
                let content = &self.get(&self.get(suffix).list).0;
                let op_location = self.next_token_start(self.span(&l).end);
                let items = match self.get(content) {
                    InContent::Subquery(sub) => {
                        let eq = ObjectName {
                            schema: None,
                            name: "=".to_owned(),
                        };
                        return self.sublink_comparison(scope, handle, l, eq, op_location, sub);
                    }
                    InContent::Exprs(list) => self.refs(list),
                };
                self.in_list(scope, handle, l, &items, true, op_location)
            }
            Expr::Extract(e) => {
                let inner = self.get(&self.get(e).inner);
                let field = match self.get(&inner.field) {
                    ExtractField::StringLit(s) => self.sconst(s).0,
                    ExtractField::Ident(i) => {
                        let word = match self.get(i) {
                            ExtractFieldWord::Text(t) => self.plain_word(t),
                            ExtractFieldWord::Unicode(u) => self.unicode_word(u),
                        };
                        // extract_arg: IDENT keeps its spelling; the keywords
                        // arrive lower-cased.
                        if word.raw.starts_with('"')
                            || matches!(self.get(i), ExtractFieldWord::Unicode(_))
                        {
                            self.fold_word(word, location)?
                        } else {
                            word.raw.to_owned()
                        }
                    }
                };
                let source = &inner.source;
                let st = self.expr(scope, source)?;
                let field_const = make_const(self.types(), LiteralKind::String, &field, location);
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "extract".to_owned(),
                };
                self.resolve_call(
                    handle,
                    name,
                    &[handle, source],
                    &[field_const, st],
                    location,
                    None,
                )
            }
            Expr::Position(p) => {
                let inner = self.get(&self.get(p).inner);
                let (needle, haystack) = (&inner.needle, &inner.haystack);
                let nt = self.expr(scope, needle)?;
                let ht = self.expr(scope, haystack)?;
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "position".to_owned(),
                };
                // position_list: b_expr IN b_expr -> (haystack, needle).
                self.resolve_call(handle, name, &[haystack, needle], &[ht, nt], location, None)
            }
            Expr::Overlay(o) => {
                let inner = match self.get(o).inner.as_ref().map(|i| self.get(i)) {
                    Some(OverlayInner::Placing(p)) => self.get(p),
                    Some(OverlayInner::Args(list)) => {
                        return self.special_name_call(scope, handle, "overlay", Some(list));
                    }
                    None => return self.special_name_call(scope, handle, "overlay", None),
                };
                let mut handles: Vec<&'a Expr<'a>> = vec![&inner.source, &inner.new, &inner.start];
                if let Some(f) = &inner.for_count {
                    handles.push(self.get(&self.get(f).count));
                }
                let mut args = Vec::new();
                for &h in &handles {
                    args.push(self.expr(scope, h)?);
                }
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "overlay".to_owned(),
                };
                self.resolve_call(handle, name, &handles, &args, location, None)
            }
            Expr::Substring(s) => {
                let inner = match self.get(s).inner.as_ref().map(|i| self.get(i)) {
                    Some(SubstringInner::Special(special)) => self.get(special),
                    Some(SubstringInner::Args(list)) => {
                        return self.special_name_call(scope, handle, "substring", Some(list));
                    }
                    None => return self.special_name_call(scope, handle, "substring", None),
                };
                let mut handles: Vec<&'a Expr<'a>> = vec![&inner.source];
                let mut extra_int4_cast: Option<usize> = None;
                match self.get(&inner.tail) {
                    SubstringTail::FromFor(ff) => {
                        let ff = self.get(ff);
                        handles.push(&ff.start);
                        if let Some(f) = &ff.for_count {
                            handles.push(self.get(&self.get(f).count));
                        }
                    }
                    SubstringTail::ForFrom(f) => {
                        let f = self.get(f);
                        match &f.start {
                            Some(start) => {
                                handles.push(start);
                                handles.push(&f.count);
                            }
                            None => {
                                // a_expr FOR a_expr -> (a, 1, cast(b as int4)).
                                handles.push(&f.count);
                                extra_int4_cast = Some(1);
                            }
                        }
                    }
                    SubstringTail::Similar(sim) => {
                        let sim = self.get(sim);
                        handles.push(&sim.pattern);
                        handles.push(&sim.escape);
                    }
                }
                let mut args = Vec::new();
                for &h in &handles {
                    args.push(self.expr(scope, h)?);
                }
                if let Some(i) = extra_int4_cast {
                    let int4 = self.types().builtin(Builtin::Int4);
                    let count = args.remove(i);
                    let coerced = self.coercer().coerce_to_target_type(
                        &count,
                        int4,
                        -1,
                        CoercionContext::Explicit,
                    )?;
                    let Some((count_typed, steps)) = coerced else {
                        return Err(Diagnostic::new(
                            "42846",
                            format!(
                                "cannot cast type {} to {}",
                                self.types().format(count.ty),
                                "integer"
                            ),
                        )
                        .at(count.location)
                        .into());
                    };
                    self.record_coercions(handles[i], steps);
                    let one = make_const(self.types(), LiteralKind::Integer, "1", location);
                    args.insert(1, one);
                    args.push(count_typed);
                    handles.insert(1, handle);
                }
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "substring".to_owned(),
                };
                self.resolve_call(handle, name, &handles, &args, location, None)
            }
            Expr::Trim(t) => {
                let inner = self.get(&self.get(t).inner);
                let fname = match inner.dir.as_ref().map(|d| self.get(d)) {
                    Some(TrimDir::Leading) => "ltrim",
                    Some(TrimDir::Trailing) => "rtrim",
                    _ => "btrim",
                };
                // trim_list: `a FROM list` -> list ++ [a]; `FROM list` -> list; `list`.
                let mut handles: Vec<&'a Expr<'a>> = Vec::new();
                match self.get(&inner.tail) {
                    TrimTail::FromArgs(f) => handles.extend(self.list(&self.get(f).args)),
                    TrimTail::Values(v) => {
                        let v = self.get(v);
                        match v.rest.as_ref().map(|r| self.get(r)) {
                            None => handles.push(&v.first),
                            Some(TrimValuesRest::From(f)) => {
                                handles.extend(self.list(&self.get(f).args));
                                handles.push(&v.first);
                            }
                            Some(TrimValuesRest::More(m)) => {
                                handles.push(&v.first);
                                for a in self.list(&self.get(m).0) {
                                    handles.push(self.get(&self.get(a).value));
                                }
                            }
                        }
                    }
                }
                let mut args = Vec::new();
                for &h in &handles {
                    args.push(self.expr(scope, h)?);
                }
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: fname.to_owned(),
                };
                self.resolve_call(handle, name, &handles, &args, location, None)
            }
            Expr::And(l, r) | Expr::Or(l, r) => {
                let (l, r) = (l, r);
                let construct = if matches!(node, Expr::And(..)) {
                    "AND"
                } else {
                    "OR"
                };
                let lt = self.expr(scope, l)?;
                let (_, steps) = self.coercer().coerce_to_boolean(&lt, construct)?;
                self.record_coercions(l, steps);
                let rt = self.expr(scope, r)?;
                let (_, steps) = self.coercer().coerce_to_boolean(&rt, construct)?;
                self.record_coercions(r, steps);
                Ok(self.bool_result(location))
            }
            Expr::Not(inner) => {
                let inner = self.get(inner);
                let t = self.expr(scope, inner)?;
                let (_, steps) = self.coercer().coerce_to_boolean(&t, "NOT")?;
                self.record_coercions(inner, steps);
                Ok(self.bool_result(location))
            }
            // transformAExprBetween: `a BETWEEN b AND c` is `a >= b AND a <= c`;
            // `a NOT BETWEEN b AND c` is `a < b OR a > c`. Both operators take
            // the position of the keyword after `a`.
            Expr::BetweenExpr(a, b, c) | Expr::NotBetweenExpr(a, b, c) => {
                let (a, low, c) = (a, self.get(b), c);
                let b = &low.low;
                // SYMMETRIC also compares against the bounds swapped.
                let symmetric = low
                    .modifier
                    .as_ref()
                    .is_some_and(|m| matches!(self.get(m), BetweenModifier::Symmetric));
                let negated = matches!(node, Expr::NotBetweenExpr(..));
                let at = self.expr(scope, a)?;
                let bt = self.expr(scope, b)?;
                let ct = self.expr(scope, c)?;
                let (_, op_location) = self.operator_text(self.span(&a).end, self.span(&b).start);
                let (first, second, construct) = if negated {
                    ("<", ">", "OR")
                } else {
                    (">=", "<=", "AND")
                };
                let name = |n: &str| ObjectName {
                    schema: None,
                    name: n.to_owned(),
                };
                let t1 = self.infix_op(handle, name(first), op_location, a, &at, b, &bt)?;
                self.coercer().coerce_to_boolean(&t1, construct)?;
                let t2 = self.infix_op(handle, name(second), op_location, a, &at, c, &ct)?;
                self.coercer().coerce_to_boolean(&t2, construct)?;
                if symmetric {
                    let t3 = self.infix_op(handle, name(first), op_location, a, &at, c, &ct)?;
                    self.coercer().coerce_to_boolean(&t3, construct)?;
                    let t4 = self.infix_op(handle, name(second), op_location, a, &at, b, &bt)?;
                    self.coercer().coerce_to_boolean(&t4, construct)?;
                }
                Ok(self.bool_result(location))
            }
            #[cfg(feature = "since-pg16")]
            Expr::JsonObject(o) => self.json_object(scope, handle, o, location),
            #[cfg(feature = "since-pg16")]
            Expr::JsonArray(a) => self.json_array(scope, handle, a, location),
            #[cfg(feature = "since-pg16")]
            Expr::JsonObjectAgg(a) => {
                let a = self.get(a);
                self.json_object_agg(
                    scope,
                    CallSite::Expr(handle),
                    &a.inner,
                    a.filter.as_ref(),
                    a.window.as_deref(),
                    location,
                )
            }
            #[cfg(feature = "since-pg16")]
            Expr::JsonArrayAgg(a) => {
                let a = self.get(a);
                self.json_array_agg(
                    scope,
                    CallSite::Expr(handle),
                    &a.inner,
                    a.filter.as_ref(),
                    a.window.as_deref(),
                    location,
                )
            }
            #[cfg(feature = "since-pg17")]
            Expr::JsonCtor(c) => self.json_parse(scope, c, location),
            #[cfg(feature = "since-pg17")]
            Expr::JsonScalar(j) => {
                let j: &JsonScalar = self.get(j);
                let t = self.expr(scope, &j.inner)?;
                if self.types().is_unknown(t.ty) {
                    let text = self.types().builtin(Builtin::Text);
                    self.coerce_to_specific_type(&j.inner, &t, text, "JSON_SCALAR")?;
                }
                Ok(Typed {
                    ty: self.types().builtin(Builtin::Json),
                    typmod: -1,
                    form: Form::Other,
                    location,
                    returns_set: false,
                })
            }
            #[cfg(feature = "since-pg17")]
            Expr::JsonSerialize(j) => self.json_serialize(scope, j, location),
            #[cfg(feature = "since-pg17")]
            Expr::MergeAction(_) => self.merge_action(location),
            #[cfg(feature = "since-pg16")]
            Expr::IsJson(e, _) => {
                let e = self.get(e);
                let (ty, value) = self.json_parse_arg(scope, e, None)?;
                let types = self.types();
                if !(types.is(ty, Builtin::Text)
                    || types.is(ty, Builtin::Json)
                    || types.is(ty, Builtin::Jsonb))
                {
                    let diagnostic = Diagnostic::new(
                        "42804",
                        format!(
                            "cannot use type {} in IS JSON predicate",
                            types.format(value.ty)
                        ),
                    );
                    // PostgreSQL 19 says where the value is.
                    return Err(if self.settings.target_version() >= TargetVersion::Pg19 {
                        diagnostic.at(value.location)
                    } else {
                        diagnostic
                    }
                    .into());
                }
                Ok(self.bool_result(location))
            }
            #[cfg(feature = "since-pg17")]
            Expr::JsonExists(x) => {
                let x: &JsonExists = self.get(x);
                let i = self.get(&x.inner);
                let parts = JsonFuncParts {
                    context: JsonContext::Expr(&i.context, i.context_format.as_ref()),
                    path: Some(&i.path),
                    passing: i.passing.as_ref(),
                    returning: JsonReturningSpec::None,
                    wrapper: None,
                    quotes: None,
                    on_empty: None,
                    on_error: i.on_error.as_ref().map(|e| self.json_on_error(e)),
                    column: None,
                };
                self.json_func(scope, JsonOp::Exists, &parts, location)
            }
            #[cfg(feature = "since-pg17")]
            Expr::JsonQuery(x) => {
                let x: &JsonQuery = self.get(x);
                let i = self.get(&x.inner);
                let parts = JsonFuncParts {
                    context: JsonContext::Expr(&i.context, i.context_format.as_ref()),
                    path: Some(&i.path),
                    passing: i.passing.as_ref(),
                    returning: self
                        .opt(&i.returning)
                        .map_or(JsonReturningSpec::None, JsonReturningSpec::Clause),
                    wrapper: i.wrapper.as_ref(),
                    quotes: i.quotes.as_ref(),
                    on_empty: self.json_behaviors(i.on_behavior.as_ref()).0,
                    on_error: self.json_behaviors(i.on_behavior.as_ref()).1,
                    column: None,
                };
                self.json_func(scope, JsonOp::Query, &parts, location)
            }
            #[cfg(feature = "since-pg17")]
            Expr::JsonValue(x) => {
                let x: &JsonValue = self.get(x);
                let i = self.get(&x.inner);
                let parts = JsonFuncParts {
                    context: JsonContext::Expr(&i.context, i.context_format.as_ref()),
                    path: Some(&i.path),
                    passing: i.passing.as_ref(),
                    returning: self
                        .opt(&i.returning)
                        .map_or(JsonReturningSpec::None, JsonReturningSpec::Clause),
                    wrapper: None,
                    quotes: None,
                    on_empty: self.json_behaviors(i.on_behavior.as_ref()).0,
                    on_error: self.json_behaviors(i.on_behavior.as_ref()).1,
                    column: None,
                };
                self.json_func(scope, JsonOp::Value, &parts, location)
            }
            Expr::XmlParse(x) => {
                let x: &XmlParse = self.get(x);
                let inner = self.get(&x.inner);
                let t = self.expr(scope, &inner.value)?;
                let text = self.types().builtin(Builtin::Text);
                self.coerce_to_specific_type(&inner.value, &t, text, "XMLPARSE")?;
                Ok(self.xml_result(location))
            }
            Expr::XmlPi(x) => {
                let x: &XmlPi = self.get(x);
                let inner = self.get(&x.inner);
                if let Some(c) = &inner.content {
                    let e = &self.get(c).expr;
                    let t = self.expr(scope, e)?;
                    let text = self.types().builtin(Builtin::Text);
                    self.coerce_to_specific_type(e, &t, text, "XMLPI")?;
                }
                Ok(self.xml_result(location))
            }
            Expr::XmlRoot(x) => {
                let x: &XmlRoot = self.get(x);
                let inner = self.get(&x.inner);
                let t = self.expr(scope, &inner.value)?;
                let xml = self.types().builtin(Builtin::Xml);
                self.coerce_to_specific_type(&inner.value, &t, xml, "XMLROOT")?;
                let version: &XmlRootVersion = self.get(&inner.version);
                if let XmlVersionValue::Expr(e) = self.get(&version.value) {
                    let t = self.expr(scope, e)?;
                    let text = self.types().builtin(Builtin::Text);
                    self.coerce_to_specific_type(e, &t, text, "XMLROOT")?;
                }
                Ok(self.xml_result(location))
            }
            Expr::XmlElement(x) => {
                let x: &XmlElement = self.get(x);
                let inner = self.get(&x.inner);
                let (attrs, content) = match inner.tail.as_ref().map(|t| self.get(t)) {
                    None => (None, None),
                    Some(XmlElementTail::Attrs(t)) => {
                        let t = self.get(t);
                        (Some(&t.attrs), t.content.as_ref())
                    }
                    Some(XmlElementTail::Content(c)) => (None, Some(c)),
                };
                let mut names: Vec<String> = Vec::new();
                if let Some(attrs) = attrs {
                    for arg in self.refs(&self.get(attrs).args) {
                        let name = self.xml_named_arg(scope, arg, true)?;
                        if names.contains(&name) {
                            return Err(Diagnostic::new(
                                "42601",
                                format!("XML attribute name \"{name}\" appears more than once"),
                            )
                            .at(self.span(&arg).start)
                            .into());
                        }
                        names.push(name);
                    }
                }
                let exprs = content
                    .as_ref()
                    .map(|c| self.refs(&self.get(*c).exprs))
                    .unwrap_or_default();
                for e in exprs {
                    // Content is converted at execution, whatever its type.
                    self.expr(scope, e)?;
                }
                Ok(self.xml_result(location))
            }
            Expr::XmlForest(x) => {
                let x: &XmlForest = self.get(x);
                for arg in self.refs(&x.args) {
                    self.xml_named_arg(scope, arg, false)?;
                }
                Ok(self.xml_result(location))
            }
            Expr::XmlExists(x) => {
                // gram.y: XMLEXISTS is the function xmlexists(text, xml).
                let x: &XmlExists = self.get(x);
                let inner = self.get(&x.inner);
                let passing = self.get(&inner.passing);
                let doc = match self.get(&passing.document) {
                    XmlExistsDocument::Plain(d) => d,
                    XmlExistsDocument::Qualified(q) => &self.get(q).doc,
                };
                let handles: [&'a Expr<'a>; 2] = [&inner.xpath, doc];
                let mut args = Vec::with_capacity(2);
                for &h in &handles {
                    args.push(self.expr(scope, h)?);
                }
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "xmlexists".to_owned(),
                };
                self.resolve_call(handle, name, &handles, &args, location, None)
            }
            Expr::XmlSerialize(x) => {
                let x: &XmlSerialize = self.get(x);
                let inner = self.get(&x.inner);
                let t = self.expr(scope, &inner.value)?;
                let xml = self.types().builtin(Builtin::Xml);
                self.coerce_to_specific_type(&inner.value, &t, xml, "XMLSERIALIZE")?;
                let tn = self.simple_type_name(&inner.ty, 0, self.span(&inner.ty).start)?;
                let (target, target_typmod) = self.typenames.resolve(&tn)?;
                let text_value = Typed {
                    ty: self.types().builtin(Builtin::Text),
                    typmod: -1,
                    form: Form::Other,
                    location,
                    returns_set: false,
                };
                if self
                    .coercer()
                    .coerce_to_target_type(
                        &text_value,
                        target,
                        target_typmod,
                        CoercionContext::Implicit,
                    )?
                    .is_none()
                {
                    return Err(Diagnostic::new(
                        "42846",
                        format!(
                            "cannot cast XMLSERIALIZE result to {}",
                            self.types().format(target)
                        ),
                    )
                    .at(location)
                    .into());
                }
                Ok(Typed {
                    ty: target,
                    typmod: target_typmod,
                    form: Form::Other,
                    location,
                    returns_set: false,
                })
            }
            Expr::IsDocument(e, _) => {
                let e = self.get(e);
                let t = self.expr(scope, e)?;
                let xml = self.types().builtin(Builtin::Xml);
                self.coerce_to_specific_type(e, &t, xml, "IS DOCUMENT")?;
                Ok(self.bool_result(location))
            }
            // transformGroupingFunc: like an aggregate of this level.
            Expr::Grouping(g) => {
                let args = self.refs(&self.get(g).args);
                if args.len() > 31 {
                    return Err(Diagnostic::new(
                        "54023",
                        "GROUPING must have fewer than 32 arguments",
                    )
                    .at(location)
                    .into());
                }
                let outer_before = self.outer_vars.len();
                let agg_before = self.agg_refs.len();
                let cte_before = self.cte_refs.len();
                for &a in &args {
                    self.expr(scope, a)?;
                }
                // check_agglevels_and_constraints: the level of the
                // columns in the arguments.
                let level = self.level();
                let agg_level = self.check_agg_arguments(
                    &[],
                    &args,
                    outer_before,
                    agg_before,
                    cte_before,
                    location,
                )?;
                if agg_level < level {
                    let outer_args: Vec<(&'a Expr<'a>, Option<Var>)> = args
                        .iter()
                        .map(|&a| {
                            let at = self.span(&a).start;
                            let var = self.outer_vars[outer_before..]
                                .iter()
                                .find(|r| r.level == agg_level && r.location == at)
                                .map(|r| r.var);
                            (a, var)
                        })
                        .collect();
                    self.outer_grouping_calls.push(OuterGrouping {
                        level: agg_level,
                        levelsup: level - agg_level,
                        args: outer_args,
                    });
                }
                let kept: Vec<OuterRef> = self.outer_vars[outer_before..]
                    .iter()
                    .filter(|r| r.level != agg_level)
                    .copied()
                    .collect();
                self.outer_vars.truncate(outer_before);
                self.outer_vars.extend(kept);
                self.agg_level = (agg_level < level).then_some(agg_level);
                let registered = self.register_aggregate(location, true);
                self.agg_level = None;
                registered?;
                self.agg_refs.push(AggRef {
                    level: agg_level,
                    location,
                });
                if agg_level == level {
                    self.grouping_calls.push((handle, args));
                }
                Ok(Typed {
                    ty: self.types().builtin(Builtin::Int4),
                    typmod: -1,
                    form: Form::Other,
                    location,
                    returns_set: false,
                })
            }
            // gram.y: `a SIMILAR TO b [ESCAPE e]` is `a ~ similar_to_escape(b[, e])`.
            Expr::SimilarTo(a, b)
            | Expr::NotSimilarTo(a, b)
            | Expr::SimilarToEscape(a, b, _)
            | Expr::NotSimilarToEscape(a, b, _) => {
                let negated = matches!(node, Expr::NotSimilarTo(..) | Expr::NotSimilarToEscape(..));
                let esc = match node {
                    Expr::SimilarToEscape(_, _, esc) | Expr::NotSimilarToEscape(_, _, esc) => {
                        Some(self.get(esc))
                    }
                    _ => None,
                };
                let (a, b) = (self.get(a), self.get(b));
                let at = self.expr(scope, a)?;
                let mut handles: Vec<&'a Expr<'a>> = vec![b];
                handles.extend(esc);
                let mut args = Vec::with_capacity(handles.len());
                for &h in &handles {
                    args.push(self.expr(scope, h)?);
                }
                let (_, op_location) = self.operator_text(self.span(&a).end, self.span(&b).start);
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "similar_to_escape".to_owned(),
                };
                let pattern =
                    self.resolve_call(handle, name, &handles, &args, op_location, None)?;
                let op = ObjectName {
                    schema: None,
                    name: if negated { "!~" } else { "~" }.to_owned(),
                };
                let resolved = self
                    .resolver
                    .make_op(&op, Some(&at), &pattern, op_location)?;
                self.record_coercions(a, resolved.left_coercions);
                Ok(Typed {
                    location: at.location,
                    ..resolved.result
                })
            }
            // gram.y: `row OVERLAPS row` is the function overlaps(l1, l2, r1, r2).
            Expr::Overlaps(l, r) => {
                let (l, r) = (l, r);
                let left = self.overlaps_row_values(l);
                let right = self.overlaps_row_values(r);
                if left.len() != 2 {
                    return Err(Diagnostic::new(
                        "42601",
                        "wrong number of parameters on left side of OVERLAPS expression",
                    )
                    .at(self.span(&l).start)
                    .into());
                }
                if right.len() != 2 {
                    return Err(Diagnostic::new(
                        "42601",
                        "wrong number of parameters on right side of OVERLAPS expression",
                    )
                    .at(self.span(&r).start)
                    .into());
                }
                let handles: [&'a Expr<'a>; 4] = [left[0], left[1], right[0], right[1]];
                let mut args = Vec::with_capacity(4);
                for &h in &handles {
                    args.push(self.expr(scope, h)?);
                }
                let (_, op_location) = self.operator_text(self.span(&l).end, self.span(&r).start);
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "overlaps".to_owned(),
                };
                self.resolve_call(handle, name, &handles, &args, op_location, None)
            }
            Expr::Isnull(inner) | Expr::Notnull(inner) => {
                let inner = self.get(inner);
                let t = self.expr(scope, inner)?;
                if t.returns_set {
                    return Err(unsupported(
                        "set-returning NullTest argument",
                        Some(location..location),
                    ));
                }
                Ok(self.bool_result(location))
            }
            Expr::BoolTest(inner, kind) => {
                let (inner, kind) = (inner, kind);
                let t = self.expr(scope, inner)?;
                let construct = match self.get(kind) {
                    BoolTestKind::IsTrue => "IS TRUE",
                    BoolTestKind::IsNotTrue => "IS NOT TRUE",
                    BoolTestKind::IsFalse => "IS FALSE",
                    BoolTestKind::IsNotFalse => "IS NOT FALSE",
                    BoolTestKind::IsUnknown => "IS UNKNOWN",
                    BoolTestKind::IsNotUnknown => "IS NOT UNKNOWN",
                    BoolTestKind::IsNull | BoolTestKind::IsNotNull => {
                        return Ok(self.bool_result(location));
                    }
                };
                let (_, steps) = self.coercer().coerce_to_boolean(&t, construct)?;
                self.record_coercions(inner, steps);
                Ok(self.bool_result(location))
            }
            Expr::Like(l, r)
            | Expr::Ilike(l, r)
            | Expr::NotLike(l, r)
            | Expr::NotIlike(l, r)
            | Expr::LikeEscape(l, r, _)
            | Expr::IlikeEscape(l, r, _)
            | Expr::NotLikeEscape(l, r, _)
            | Expr::NotIlikeEscape(l, r, _) => {
                let op = match node {
                    Expr::Like(..) | Expr::LikeEscape(..) => "~~",
                    Expr::Ilike(..) | Expr::IlikeEscape(..) => "~~*",
                    Expr::NotLike(..) | Expr::NotLikeEscape(..) => "!~~",
                    _ => "!~~*",
                };
                let esc = match node {
                    Expr::LikeEscape(_, _, esc)
                    | Expr::IlikeEscape(_, _, esc)
                    | Expr::NotLikeEscape(_, _, esc)
                    | Expr::NotIlikeEscape(_, _, esc) => Some(esc),
                    _ => None,
                };
                let lt = self.expr(scope, l)?;
                let rt = self.expr(scope, r)?;
                let op_location = self.next_token_start(self.span(&l).end);
                let rt = match esc {
                    None => rt,
                    Some(esc) => {
                        // gram.y: the pattern becomes like_escape(pattern, escape).
                        let et = self.expr(scope, esc)?;
                        let name = ObjectName {
                            schema: Some("pg_catalog".to_owned()),
                            name: "like_escape".to_owned(),
                        };
                        let escaped =
                            self.resolve_call(r, name, &[r, esc], &[rt, et], op_location, None)?;
                        Typed {
                            location: escaped.location,
                            ..escaped
                        }
                    }
                };
                self.infix_op(
                    handle,
                    ObjectName {
                        schema: None,
                        name: op.to_owned(),
                    },
                    op_location,
                    l,
                    &lt,
                    r,
                    &rt,
                )
            }
            Expr::IsDistinctFrom(l, r) | Expr::IsNotDistinctFrom(l, r) => {
                let (l, r) = (l, r);
                let lt = self.expr(scope, l)?;
                let rt = self.expr(scope, r)?;
                let op_location = self.next_token_start(self.span(&l).end);
                // make_distinct_op: the "=" operator, result forced to boolean.
                let resolved = self.resolver.make_op(
                    &ObjectName {
                        schema: None,
                        name: "=".to_owned(),
                    },
                    Some(&lt),
                    &rt,
                    op_location,
                )?;
                if !self.types().is(resolved.result.ty, Builtin::Bool) {
                    return Err(Diagnostic::new(
                        "42804",
                        "IS DISTINCT FROM requires = operator to yield boolean",
                    )
                    .at(op_location)
                    .into());
                }
                self.analysis.operators.insert(handle, resolved.operator);
                self.record_coercions(l, resolved.left_coercions);
                self.record_coercions(r, resolved.right_coercions);
                Ok(self.bool_result(location))
            }
            Expr::CustomInfix(l, op, r) => {
                let lt = self.expr(scope, l)?;
                let rt = self.expr(scope, r)?;
                let op_span = self.text_span(op);
                let name = ObjectName {
                    schema: None,
                    name: self.text(op).to_owned(),
                };
                self.infix_op(handle, name, op_span.start, l, &lt, r, &rt)
            }
            Expr::CustomPrefix(op, inner) => {
                let arg = self.expr(scope, inner)?;
                let op_span = self.text_span(op);
                let name = self.text(op).to_owned();
                self.prefix_op(handle, &name, op_span.start, inner, &arg)
            }
            // The Nodes for the operators hold no text, so read it.
            Expr::OperatorInfix(l, op, r) => {
                let lt = self.expr(scope, l)?;
                let rt = self.expr(scope, r)?;
                let span = self.span(op);
                let name = ObjectName {
                    schema: None,
                    name: self.source[span.clone()].to_owned(),
                };
                self.infix_op(handle, name, span.start, l, &lt, r, &rt)
            }
            Expr::OperatorPrefix(op, inner) => {
                let arg = self.expr(scope, inner)?;
                let span = self.span(op);
                self.prefix_op(handle, &self.source[span.clone()], span.start, inner, &arg)
            }
            Expr::DecoratedInfix(l, op, r) => {
                let (l, r, op) = (l, r, op);
                let lt = self.expr(scope, l)?;
                let rt = self.expr(scope, r)?;
                let (name, op_location) = self.decorated_operator(op)?;
                self.infix_op(handle, name, op_location, l, &lt, r, &rt)
            }
            Expr::DecoratedPrefix(op, inner) => {
                let (op, inner) = (op, inner);
                let arg = self.expr(scope, inner)?;
                let (name, op_location) = self.decorated_operator(op)?;
                self.prefix_op_named(handle, name, op_location, inner, &arg)
            }
            Expr::AtTimeZone(l, r) => {
                // gram.y: timezone(rhs, lhs), located at AT.
                let (l, r) = (l, r);
                let lt = self.expr(scope, l)?;
                let rt = self.expr(scope, r)?;
                let at = self.next_token_start(self.span(&l).end);
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "timezone".to_owned(),
                };
                let typed =
                    self.resolve_call(handle, name, &[r, l], &[rt, lt.clone()], at, None)?;
                Ok(Typed {
                    location: lt.location,
                    ..typed
                })
            }
            #[cfg(feature = "since-pg17")]
            Expr::AtLocal(l) => {
                let l = self.get(l);
                let lt = self.expr(scope, l)?;
                let at = self.next_token_start(self.span(&l).end);
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "timezone".to_owned(),
                };
                let typed =
                    self.resolve_call(handle, name, &[l], std::slice::from_ref(&lt), at, None)?;
                Ok(Typed {
                    location: lt.location,
                    ..typed
                })
            }
            Expr::XmlConcat(x) => {
                // transformXmlExpr for IS_XMLCONCAT: every argument becomes xml.
                let args = self.refs(&self.get(x).args);
                let xml = self.types().builtin(Builtin::Xml);
                for a in args {
                    let t = self.expr(scope, a)?;
                    if t.ty != xml {
                        let coerced = self.coercer().coerce_to_target_type(
                            &t,
                            xml,
                            -1,
                            CoercionContext::Assignment,
                        )?;
                        match coerced {
                            Some((_, steps)) => self.record_coercions(a, steps),
                            None => {
                                return Err(Diagnostic::new(
                                    "42804",
                                    format!(
                                        "argument of XMLCONCAT must be type xml, not type {}",
                                        self.types().format(t.ty)
                                    ),
                                )
                                .at(t.location)
                                .into());
                            }
                        }
                    }
                }
                Ok(Typed {
                    ty: xml,
                    typmod: -1,
                    form: Form::Other,
                    location,
                    returns_set: false,
                })
            }
            Expr::Normalize(n) => {
                // gram.y: pg_catalog.normalize(arg [, 'FORM']) as a FuncCall.
                let n = self.get(n);
                let arg_handle = &n.arg;
                let arg = self.expr(scope, arg_handle)?;
                let mut args = vec![arg];
                let mut handles: Vec<&'a Expr<'a>> = vec![&arg_handle];
                if let Some(form) = &n.form {
                    let form = match self.get(form) {
                        pgtk_sql::ast::shared::expr::UnicodeNormalForm::Nfc => "NFC",
                        pgtk_sql::ast::shared::expr::UnicodeNormalForm::Nfd => "NFD",
                        pgtk_sql::ast::shared::expr::UnicodeNormalForm::Nfkc => "NFKC",
                        pgtk_sql::ast::shared::expr::UnicodeNormalForm::Nfkd => "NFKD",
                    };
                    args.push(make_const(
                        self.types(),
                        LiteralKind::String,
                        form,
                        location,
                    ));
                    // The form is a constant with no node of its own; its
                    // coercion is recorded on the expression itself.
                    handles.push(handle);
                }
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "normalize".to_owned(),
                };
                self.resolve_call(handle, name, &handles, &args, location, None)
            }
            Expr::CollationFor(c) => {
                // gram.y: pg_catalog.pg_collation_for(arg) as a FuncCall.
                let arg_handle = &self.get(c).arg;
                let arg = self.expr(scope, arg_handle)?;
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "pg_collation_for".to_owned(),
                };
                self.resolve_call(handle, name, &[arg_handle], &[arg], location, None)
            }
            Expr::IsNormalized(e, tail) => {
                // gram.y: pg_catalog.is_normalized(arg [, 'FORM']) as a
                // FuncCall located at IS, under NOT for IS NOT NORMALIZED.
                let arg_handle = e;
                let arg = self.expr(scope, arg_handle)?;
                let location = self.next_token_start(self.span(&arg_handle).end);
                let mut args = vec![arg];
                let mut handles: Vec<&'a Expr<'a>> = vec![&arg_handle];
                let form = match self.get(tail) {
                    IsNormalizedTail::Plain | IsNormalizedTail::Not => None,
                    IsNormalizedTail::Form(f) => Some(&self.get(f).form),
                    IsNormalizedTail::NotForm(f) => Some(&self.get(f).form),
                };
                if let Some(form) = form {
                    let form = match self.get(form) {
                        pgtk_sql::ast::shared::expr::UnicodeNormalForm::Nfc => "NFC",
                        pgtk_sql::ast::shared::expr::UnicodeNormalForm::Nfd => "NFD",
                        pgtk_sql::ast::shared::expr::UnicodeNormalForm::Nfkc => "NFKC",
                        pgtk_sql::ast::shared::expr::UnicodeNormalForm::Nfkd => "NFKD",
                    };
                    args.push(make_const(
                        self.types(),
                        LiteralKind::String,
                        form,
                        location,
                    ));
                    handles.push(handle);
                }
                let name = ObjectName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "is_normalized".to_owned(),
                };
                let t = self.resolve_call(handle, name, &handles, &args, location, None)?;
                Ok(Typed {
                    ty: self.types().builtin(Builtin::Bool),
                    typmod: -1,
                    form: Form::Other,
                    location: t.location,
                    returns_set: t.returns_set,
                })
            }
            Expr::Collate(arg, name) => {
                // transformCollateClause: a collatable argument and a
                // collation the Search Path finds for the encoding.
                let t = self.expr(scope, arg)?;
                let at = self.next_token_start(self.span(arg).end);
                if !self.types().is_unknown(t.ty) && self.type_collation(t.ty).is_none() {
                    return Err(Diagnostic::new(
                        "42804",
                        format!(
                            "collations are not supported by type {}",
                            self.types().format(t.ty)
                        ),
                    )
                    .at(at)
                    .into());
                }
                let c = self.lookup_collation(name, at)?;
                self.collate_exprs.insert(handle, (c, at));
                // coerce_type looks through a CollateExpr to its argument,
                // so an unknown literal under COLLATE still reads as one.
                Ok(Typed {
                    ty: t.ty,
                    typmod: t.typmod,
                    form: t.form,
                    location: t.location,
                    returns_set: t.returns_set,
                })
            }
            Expr::Coalesce(c) => {
                let args = self.refs(&self.get(c).args);
                self.common_type_call(scope, handle, &args, "COALESCE", location)
            }
            Expr::Greatest(c) => {
                let args = self.refs(&self.get(c).args);
                self.common_type_call(scope, handle, &args, "GREATEST", location)
            }
            Expr::Least(c) => {
                let args = self.refs(&self.get(c).args);
                self.common_type_call(scope, handle, &args, "LEAST", location)
            }
            Expr::NullIf(n) => {
                let n = self.get(n);
                let (l, r) = (&n.left, &n.right);
                let lt = self.expr(scope, l)?;
                let rt = self.expr(scope, r)?;
                let resolved = self.resolver.make_op(
                    &ObjectName {
                        schema: None,
                        name: "=".to_owned(),
                    },
                    Some(&lt),
                    &rt,
                    location,
                )?;
                if !self.types().is(resolved.result.ty, Builtin::Bool) {
                    return Err(Diagnostic::new(
                        "42804",
                        "NULLIF requires = operator to yield boolean",
                    )
                    .at(location)
                    .into());
                }
                if resolved.result.returns_set {
                    return Err(Diagnostic::new(
                        "42804",
                        "NULLIF requires = operator not to return a set",
                    )
                    .at(location)
                    .into());
                }
                self.analysis.operators.insert(handle, resolved.operator);
                // The result has the type of the (coerced) first argument.
                let left_type = resolved
                    .left_coercions
                    .last()
                    .map_or((lt.ty, lt.typmod), |c| (c.target, c.typmod));
                self.record_coercions(l, resolved.left_coercions);
                self.record_coercions(r, resolved.right_coercions);
                Ok(Typed {
                    ty: left_type.0,
                    typmod: left_type.1,
                    form: Form::Other,
                    location,
                    returns_set: false,
                })
            }
            // Every remaining variant with two operand handles and no other
            // payload is a fixed-spelling operator; its text is read from
            // the source between the operands.
            _ => self.fixed_operator(scope, handle, location),
        }
    }

    /// Binary and prefix operators with fixed spellings, read from the
    /// source text between or before their operands.
    fn fixed_operator(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        location: usize,
    ) -> Result<Typed> {
        let node = self.get(handle);
        let operands = fixed_operands(node);
        // An `if let` chain, not an `if let` guard on the match below: the guards need a Rust
        // newer than the rust-version of the crate.
        if let Some((Some(l), r)) = operands
            && self.row_elements(l).is_some()
            && let Expr::SubSelect(q) = self.get(r)
        {
            // transformAExprOp: "row op subselect" is a ROWCOMPARE sublink.
            let sub = &self.get(q).inner;
            let (name, op_location) = self.operator_text(self.span(l).end, self.span(r).start);
            return self.sublink_comparison(
                scope,
                handle,
                l,
                ObjectName { schema: None, name },
                op_location,
                sub,
            );
        }
        match operands {
            Some((Some(l), r)) => {
                let lt = self.expr(scope, l)?;
                let rt = self.expr(scope, r)?;
                let (name, op_location) = self.operator_text(self.span(l).end, self.span(r).start);
                self.infix_op(
                    handle,
                    ObjectName { schema: None, name },
                    op_location,
                    l,
                    &lt,
                    r,
                    &rt,
                )
            }
            Some((None, r)) => {
                let arg = self.expr(scope, r)?;
                let (name, op_location) = self.operator_text(location, self.span(r).start);
                self.prefix_op(handle, &name, op_location, r, &arg)
            }
            None => Err(unsupported(
                format!("expression {}", variant_name(node)),
                Some(location..location),
            )),
        }
    }

    /// The operator token in `source[from..to]`: the first non-blank,
    /// non-comment run of characters. `!=` is `<>` to PostgreSQL's scanner.
    fn operator_text(&self, from: usize, to: usize) -> (String, usize) {
        let mut i = from;
        let bytes = self.source.as_bytes();
        while i < to {
            if bytes[i].is_ascii_whitespace() {
                i += 1;
            } else if self.source[i..].starts_with("--") {
                while i < to && bytes[i] != b'\n' {
                    i += 1;
                }
            } else if self.source[i..].starts_with("/*") {
                let mut depth = 0;
                while i < to {
                    if self.source[i..].starts_with("/*") {
                        depth += 1;
                        i += 2;
                    } else if self.source[i..].starts_with("*/") {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
            } else {
                break;
            }
        }
        let start = i;
        while i < to
            && !bytes[i].is_ascii_whitespace()
            && !self.source[i..].starts_with("--")
            && !self.source[i..].starts_with("/*")
        {
            i += 1;
        }
        let text = &self.source[start..i];
        let text = if text == "!=" { "<>" } else { text };
        (text.to_owned(), start)
    }

    /// The start of the next token at or after `from`, skipping blanks and
    /// comments.
    fn next_token_start(&self, from: usize) -> usize {
        self.operator_text(from, self.source.len()).1
    }

    fn decorated_operator(&self, op: &'a DecoratedOperator<'a>) -> Result<(ObjectName, usize)> {
        let location = self.span(op).start;
        let name = match self.get(&self.get(op).name) {
            QualifiedOperatorName::Plain(n) => {
                let span = self.span(n);
                ObjectName {
                    schema: None,
                    name: self.source[span].trim().to_owned(),
                }
            }
            QualifiedOperatorName::Qualified(q) => {
                let q = self.get(q);
                let mut parts = Vec::new();
                for prefix in std::iter::once(&q.first).chain(self.refs(&q.rest)) {
                    let prefix = self.get(prefix);
                    let word = self.col_id_word(&prefix.name);
                    parts.push(self.fold_word(word, word.start)?);
                }
                if parts.len() > 1 {
                    return Err(unsupported(
                        "catalog-qualified operator",
                        Some(location..location),
                    ));
                }
                let span = self.span(&q.name);
                ObjectName {
                    schema: parts.pop(),
                    name: self.source[span].trim().to_owned(),
                }
            }
        };
        let name = ObjectName {
            name: if name.name == "!=" {
                "<>".to_owned()
            } else {
                name.name
            },
            ..name
        };
        Ok((name, location))
    }

    fn bool_result(&self, location: usize) -> Typed {
        Typed {
            ty: self.types().builtin(Builtin::Bool),
            typmod: -1,
            form: Form::Other,
            location,
            returns_set: false,
        }
    }

    /// A literal that `doNegate` folds a minus sign into, looking through
    /// parentheses as `gram.y` has no node for them.
    fn negatable_literal(&self, handle: &'a Expr<'a>) -> Option<(LiteralKind, String)> {
        match self.get(handle) {
            Expr::IntegerLit(t) => Some((LiteralKind::Integer, self.text(t).to_owned())),
            Expr::NumericLit(t) => Some((LiteralKind::Float, self.text(t).to_owned())),
            Expr::Parenthesized(p) => {
                let p = self.get(p);
                if !p.indirection.is_none() {
                    return None;
                }
                self.negatable_literal(&p.expr)
            }
            _ => None,
        }
    }

    fn infix_op(
        &mut self,
        handle: &'a Expr<'a>,
        name: ObjectName,
        op_location: usize,
        l: &'a Expr<'a>,
        lt: &Typed,
        r: &'a Expr<'a>,
        rt: &Typed,
    ) -> Result<Typed> {
        if self.settings.transform_null_equals
            && name.schema.is_none()
            && name.name == "="
            && (lt.is_null_const() || rt.is_null_const())
        {
            return Ok(self.bool_result(lt.location));
        }
        // Two row constructors compare element by element.
        if let (Some(left), Some(right)) = (self.row_elements(l), self.row_elements(r)) {
            let scope_less = Scope::new();
            let result = self.row_comparison(&scope_less, &name, &left, &right, op_location)?;
            let _ = &scope_less;
            return Ok(Typed {
                location: lt.location,
                ..result
            });
        }
        let srf_before = self.last_srf;
        let resolved = self.resolver.make_op(&name, Some(lt), rt, op_location)?;
        if resolved.result.returns_set {
            self.check_srf_placement(op_location, srf_before)?;
        }
        self.analysis.operators.insert(handle, resolved.operator);
        self.record_coercions(l, resolved.left_coercions);
        self.record_coercions(r, resolved.right_coercions);
        Ok(Typed {
            location: lt.location,
            ..resolved.result
        })
    }

    fn prefix_op(
        &mut self,
        handle: &'a Expr<'a>,
        name: &str,
        op_location: usize,
        r: &'a Expr<'a>,
        rt: &Typed,
    ) -> Result<Typed> {
        self.prefix_op_named(
            handle,
            ObjectName {
                schema: None,
                name: name.to_owned(),
            },
            op_location,
            r,
            rt,
        )
    }

    fn prefix_op_named(
        &mut self,
        handle: &'a Expr<'a>,
        name: ObjectName,
        op_location: usize,
        r: &'a Expr<'a>,
        rt: &Typed,
    ) -> Result<Typed> {
        let resolved = self.resolver.make_op(&name, None, rt, op_location)?;
        self.analysis.operators.insert(handle, resolved.operator);
        self.record_coercions(r, resolved.right_coercions);
        Ok(Typed {
            location: op_location,
            ..resolved.result
        })
    }

    /// `transformColumnRef`.
    fn column_ref(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        names: &[String],
        location: usize,
    ) -> Result<Typed> {
        let var = match names {
            [colname] => {
                match self
                    .relations
                    .col_name_to_var(scope, &self.outer, colname, location)?
                {
                    Some(var) => var,
                    None => {
                        // A whole-row reference to a table of that name.
                        let item = self.relations.refname_namespace_item(
                            scope,
                            &self.outer,
                            None,
                            colname,
                            location,
                        )?;
                        let Some((levelsup, item)) = item else {
                            return Err(self
                                .relations
                                .error_missing_column(scope, &self.outer, colname, location)
                                .into());
                        };
                        return self.whole_row(scope, levelsup, &item, Some(handle), location);
                    }
                }
            }
            [relname, colname] => {
                return self.item_column(scope, handle, None, relname, colname, location);
            }
            [nspname, relname, colname] => {
                return self.item_column(scope, handle, Some(nspname), relname, colname, location);
            }
            [catname, nspname, relname, colname] => {
                if catname != self.catalog().metadata().database.as_str() {
                    return Err(Diagnostic::new(
                        "0A000",
                        format!(
                            "cross-database references are not implemented: {}",
                            names.join(".")
                        ),
                    )
                    .at(location)
                    .into());
                }
                return self.item_column(scope, handle, Some(nspname), relname, colname, location);
            }
            _ => {
                return Err(Diagnostic::new(
                    "42601",
                    format!(
                        "improper qualified name (too many dotted names): {}",
                        names.join(".")
                    ),
                )
                .at(location)
                .into());
            }
        };
        if self.expr_kind == ExprKind::MergeWhen && var.varattno < 0 && var.varattno != -6 {
            return Err(Diagnostic::new(
                "42P10",
                format!(
                    "cannot use system column \"{}\" in MERGE WHEN condition",
                    names.last().expect("a name")
                ),
            )
            .at(location)
            .into());
        }
        self.analysis.vars.insert(handle, var);
        if var.levelsup > 0 {
            let level = self.level() - var.levelsup;
            self.outer_vars.push(OuterRef {
                level,
                kind: self.outer_kinds[level],
                var: Var { levelsup: 0, ..var },
                levelsup: var.levelsup,
                location,
            });
        }
        Ok(Typed {
            ty: var.ty,
            typmod: var.typmod,
            form: Form::Var,
            location,
            returns_set: false,
        })
    }

    /// The non-junk target entries of a `SubLink`'s subquery.
    fn sublink_columns(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        sub: &'a Subquery<'a>,
    ) -> Result<Vec<TargetEntry>> {
        self.subquery_depth += 1;
        // The subquery of a LATERAL item's expression still sees the items
        // before it.
        let target_list = self.subquery(scope, sub, scope.lateral_active);
        self.subquery_depth -= 1;
        let columns: Vec<TargetEntry> = target_list?.into_iter().filter(|t| !t.junk).collect();
        self.sublink_info.insert(
            handle,
            SublinkInfo {
                span: self.span(sub),
                first: columns.first().and_then(|c| c.collation),
            },
        );
        Ok(columns)
    }

    /// `expr op ANY/SOME/ALL (...)` with the operator read from the
    /// source: a `SubLink`, or `make_scalar_array_op` over an array.
    fn quantified(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        left: &'a Expr<'a>,
        operator: std::ops::Range<usize>,
        tail: &'a QuantifiedComparisonTail<'a>,
        location: usize,
    ) -> Result<Typed> {
        let _ = location;
        let text = self.source[operator.clone()].trim();
        let name = if let Some(inner) = text
            .strip_prefix("OPERATOR(")
            .or_else(|| text.strip_prefix("operator("))
            .and_then(|t| t.strip_suffix(')'))
        {
            let inner = inner.trim();
            match inner.rsplit_once('.') {
                Some((schema, op)) => ObjectName {
                    schema: Some(self.fold(schema.trim(), operator.start)?),
                    name: op.trim().to_owned(),
                },
                None => ObjectName {
                    schema: None,
                    name: inner.to_owned(),
                },
            }
        } else {
            ObjectName {
                schema: None,
                name: match text {
                    "!=" => "<>".to_owned(),
                    other => other.to_owned(),
                },
            }
        };
        self.quantified_op(scope, handle, left, name, operator.start, tail)
    }

    fn quantified_op(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        left: &'a Expr<'a>,
        name: ObjectName,
        op_location: usize,
        tail: &'a QuantifiedComparisonTail<'a>,
    ) -> Result<Typed> {
        let tail = self.get(tail);
        match self.get(&tail.operand) {
            QuantifiedComparisonOperand::Subquery(sub) => {
                self.sublink_comparison(scope, handle, left, name, op_location, sub)
            }
            QuantifiedComparisonOperand::Expr(right) => {
                self.scalar_array_op(scope, handle, left, right, name, op_location)
            }
        }
    }

    /// `transformSubLink` for ANY and ALL: the left side is compared with
    /// each column of the subquery by the operator, as
    /// `make_row_comparison_op` does.
    fn sublink_comparison(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        left: &'a Expr<'a>,
        name: ObjectName,
        location: usize,
        sub: &'a Subquery<'a>,
    ) -> Result<Typed> {
        self.sublinks.insert(handle);
        let columns = self.sublink_columns(scope, handle, sub)?;
        let lt = self.expr(scope, left)?;
        // A row constructor on the left compares element by element.
        let left_list: Vec<(Option<&'a Expr<'a>>, Typed)> = match self.row_elements(left) {
            Some(elements) => elements
                .iter()
                .map(|e| {
                    let t = self
                        .element_typed
                        .get(e)
                        .cloned()
                        .unwrap_or_else(|| lt.clone());
                    (Some(*e), t)
                })
                .collect(),
            None => vec![(Some(left), lt.clone())],
        };
        if left_list.len() < columns.len() {
            return Err(Diagnostic::new("42601", "subquery has too many columns")
                .at(location)
                .into());
        }
        if left_list.len() > columns.len() {
            return Err(Diagnostic::new("42601", "subquery has too few columns")
                .at(location)
                .into());
        }
        // make_row_comparison_op over PARAM_SUBLINK outputs.
        let bool_type = self.types().builtin(Builtin::Bool);
        let mut operators = Vec::with_capacity(columns.len());
        for ((l_handle, l), column) in left_list.iter().zip(&columns) {
            let right = Typed {
                ty: column.ty,
                typmod: column.typmod,
                form: Form::Other,
                location: NO_LOCATION,
                returns_set: false,
            };
            let resolved = self.resolver.make_op(&name, Some(l), &right, location)?;
            if resolved.result.ty != bool_type {
                return Err(Diagnostic::new(
                    "42804",
                    format!(
                        "row comparison operator must yield type boolean, not type {}",
                        self.types().format(resolved.result.ty)
                    ),
                )
                .at(location)
                .into());
            }
            if resolved.result.returns_set {
                return Err(Diagnostic::new(
                    "42804",
                    "row comparison operator must not return a set",
                )
                .at(location)
                .into());
            }
            operators.push(resolved.operator);
            if left_list.len() == 1 {
                self.analysis.operators.insert(handle, resolved.operator);
            }
            if let Some(h) = l_handle {
                self.record_coercions(h, resolved.left_coercions);
            }
        }
        self.row_comparison_strategy(&name, &operators, location)?;
        Ok(Typed {
            ty: bool_type,
            typmod: -1,
            form: Form::Other,
            // The comparison holds the elements of a row and not the row.
            location: left_list
                .iter()
                .map(|(_, l)| l.location)
                .min()
                .unwrap_or(lt.location),
            returns_set: false,
        })
    }

    /// `make_scalar_array_op`: `expr op ANY/ALL (array)`.
    fn scalar_array_op(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        left: &'a Expr<'a>,
        right: &'a Expr<'a>,
        name: ObjectName,
        location: usize,
    ) -> Result<Typed> {
        let lt = self.expr(scope, left)?;
        let rt = self.expr(scope, right)?;
        let types = self.types();
        let rtype = if types.is_unknown(rt.ty) {
            rt.ty
        } else {
            let Some(elem) = types.element_type(types.base_type(rt.ty)) else {
                return Err(Diagnostic::new(
                    "42809",
                    "op ANY/ALL (array) requires array on right side",
                )
                .at(location)
                .into());
            };
            elem
        };
        let operator = self.resolver.oper(&name, lt.ty, rtype, location)?;
        let op = &self.catalog()[operator];
        let bool_type = types.builtin(Builtin::Bool);
        if op.result != bool_type {
            return Err(Diagnostic::new(
                "42809",
                "op ANY/ALL (array) requires operator to yield boolean",
            )
            .at(location)
            .into());
        }
        if self.catalog()[op.function].returns_set {
            return Err(Diagnostic::new(
                "42809",
                "op ANY/ALL (array) requires operator not to return a set",
            )
            .at(location)
            .into());
        }
        let actual = [lt.ty, rtype];
        let declared = [op.left.expect("binary operator"), op.right];
        let (_, declared) = self
            .coercer()
            .enforce_generic_type_consistency(&actual, &declared, op.result, false)?;
        let res_atype = if types.is_polymorphic(declared[1]) {
            rt.ty
        } else {
            let Some(a) = types.array_type(declared[1]) else {
                return Err(Diagnostic::new(
                    "42704",
                    format!(
                        "could not find array type for data type {}",
                        types.format(declared[1])
                    ),
                )
                .at(location)
                .into());
            };
            a
        };
        if actual[0] != declared[0] {
            let (_, steps) =
                self.coercer()
                    .coerce_type(&lt, declared[0], -1, CoercionContext::Implicit)?;
            self.record_coercions(left, steps);
        }
        if actual[1] != res_atype {
            let (_, steps) =
                self.coercer()
                    .coerce_type(&rt, res_atype, -1, CoercionContext::Implicit)?;
            self.record_coercions(right, steps);
        }
        self.analysis.operators.insert(handle, operator);
        Ok(Typed {
            ty: bool_type,
            typmod: -1,
            form: Form::Other,
            location: lt.location,
            returns_set: false,
        })
    }

    /// `transformFuncCall` plus `ParseFuncOrColumn` for a plain call.
    fn func_call(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        name: ObjectName,
        tail: &'a FunctionCallTail<'a>,
        location: usize,
    ) -> Result<Typed> {
        let suffix = match self.get(tail) {
            FunctionCallTail::Call(s) => self.get(s),
            FunctionCallTail::TypedLiteral(tl) => {
                // gram.y: `func_name '(' args ')' Sconst` is a typed literal
                // whose type name takes the arguments as modifiers.
                let tl = self.get(tl);
                let mut typmods = Vec::new();
                for arg in self.refs(&self.get(&tl.args).args) {
                    let e = match self.get(arg) {
                        FuncArg::Named(_) => {
                            return Err(Diagnostic::new(
                                "42601",
                                "type modifier cannot have parameter name",
                            )
                            .at(self.span(&arg).start)
                            .into());
                        }
                        FuncArg::Plain(e) => e,
                    };
                    typmods.push(self.typmod_of_expr(e)?);
                }
                let tn = TypeName {
                    schema: name.schema,
                    name: name.name,
                    typmods,
                    array_dims: 0,
                    location,
                };
                return self.string_const_cast(handle, tn, &tl.value, location);
            }
        };
        #[cfg(feature = "since-pg19")]
        let null_treatment = suffix.null_treatment.is_some();
        #[cfg(not(feature = "since-pg19"))]
        let null_treatment = false;
        self.call(
            scope,
            CallSite::Expr(handle),
            name,
            &suffix.application,
            suffix.within_group.as_ref(),
            suffix.filter.as_ref(),
            suffix.window.as_deref(),
            null_treatment,
            location,
        )
    }

    /// The resolution recorded for a call site.
    fn resolved_function(&self, site: CallSite<'a>) -> Option<&FunctionResolution> {
        match site {
            CallSite::Expr(h) => self.analysis.functions.get(h),
            CallSite::From(h) => self.analysis.from_functions.get(h),
            CallSite::Statement => self.statement_function.as_ref(),
        }
    }

    fn record_function(&mut self, site: CallSite<'a>, resolution: FunctionResolution) {
        match site {
            CallSite::Expr(h) => {
                self.analysis.functions.insert(h, resolution);
            }
            CallSite::From(h) => {
                self.analysis.from_functions.insert(h, resolution);
            }
            CallSite::Statement => {
                self.statement_function = Some(resolution);
            }
        }
    }

    fn site_span(&self, site: CallSite<'a>) -> std::ops::Range<usize> {
        match site {
            CallSite::Expr(h) => self.span(h),
            CallSite::From(h) => self.span(h),
            CallSite::Statement => 0..self.source.len(),
        }
    }

    /// The values of a call's arguments, and the names of its named ones.
    fn func_args(&self, items: Vec<&'a FuncArg<'a>>) -> Result<(Vec<&'a Expr<'a>>, Vec<String>)> {
        let mut arg_handles: Vec<&'a Expr<'a>> = Vec::new();
        let mut arg_names: Vec<Option<(String, usize)>> = Vec::new();
        for item in items {
            match self.get(item) {
                FuncArg::Plain(e) => {
                    arg_handles.push(e);
                    arg_names.push(None);
                }
                FuncArg::Named(n) => {
                    let n = self.get(n);
                    let word = self.type_function_word(&n.name);
                    arg_handles.push(&n.value);
                    arg_names.push(Some((self.fold_word(word, word.start)?, word.start)));
                }
            }
        }
        // Named arguments: each name once, and none before a positional one.
        let mut argnames: Vec<String> = Vec::new();
        for (i, entry) in arg_names.iter().enumerate() {
            match entry {
                Some((name, at)) => {
                    if argnames.contains(name) {
                        return Err(Diagnostic::new(
                            "42601",
                            format!("argument name \"{name}\" used more than once"),
                        )
                        .at(*at)
                        .into());
                    }
                    argnames.push(name.clone());
                }
                None => {
                    if !argnames.is_empty() {
                        return Err(Diagnostic::new(
                            "42601",
                            "positional argument cannot follow named argument",
                        )
                        .at(self.span(arg_handles[i]).start)
                        .into());
                    }
                }
            }
        }
        Ok((arg_handles, argnames))
    }

    /// `OVERLAY(...)` or `SUBSTRING(...)` with ordinary arguments: gram.y
    /// calls the function of that name on the search path.
    fn special_name_call(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        name: &str,
        args: Option<&'a FunctionArgumentList<'a>>,
    ) -> Result<Typed> {
        let location = self.span(handle).start;
        let srf_before = self.last_srf;
        let items = args.map_or_else(Vec::new, |list| self.refs(&self.get(list).0));
        let (handles, argnames) = self.func_args(items)?;
        let mut args = Vec::with_capacity(handles.len());
        for &h in &handles {
            args.push(self.expr(scope, h)?);
        }
        self.resolve_call_decorated(
            CallSite::Expr(handle),
            ObjectName {
                schema: None,
                name: name.to_owned(),
            },
            &handles,
            &args,
            &argnames,
            location,
            None,
            Decoration::default(),
            srf_before,
        )
    }

    /// `transformFuncCall` plus `ParseFuncOrColumn` for the parts of a call.
    #[allow(clippy::too_many_arguments)]
    fn call(
        &mut self,
        scope: &Scope,
        site: CallSite<'a>,
        name: ObjectName,
        application: &'a FunctionCallApplication<'a>,
        within_group: Option<&'a WithinGroupClause<'a>>,
        filter: Option<&'a pgtk_sql::ast::shared::expr::FilterClause<'a>>,
        window: Option<&'a WindowSpec<'a>>,
        null_treatment: bool,
        location: usize,
    ) -> Result<Typed> {
        let srf_before = self.last_srf;
        let mut deco = Decoration {
            within_group: within_group.is_some(),
            filter: filter.is_some(),
            over: window.is_some(),
            null_treatment,
            proc_call: matches!(site, CallSite::Statement),
            ..Decoration::default()
        };
        let (items, order_by, (star, distinct, variadic)) = self.call_items(application);
        let (mut arg_handles, argnames) = self.func_args(items)?;
        deco.star = star;
        deco.distinct = distinct;
        deco.variadic = variadic;
        deco.order_by = order_by.is_some();
        // MERGE_ACTION() is a keyword form that only a MERGE may use.
        if name.schema.is_none()
            && name.name == "merge_action"
            && arg_handles.is_empty()
            && self.settings.target_version() >= TargetVersion::Pg17
        {
            return self.merge_action(location);
        }
        // CURRENT_TIME(p) and kin are SQLValueFunction nodes with a typmod.
        if name.schema.is_none()
            && arg_handles.len() == 1
            && matches!(
                name.name.as_str(),
                "current_time" | "current_timestamp" | "localtime" | "localtimestamp"
            )
            && let Some(ty) = self.sql_value_function(&name.name)
            && let Expr::IntegerLit(t) = self.get(arg_handles[0])
        {
            let text = self.text(t);
            let precision = crate::consts::integer_value(text).unwrap_or(0);
            if precision < 0 {
                let label = match name.name.as_str() {
                    "current_time" => format!("TIME({precision}) WITH TIME ZONE"),
                    "current_timestamp" => format!("TIMESTAMP({precision}) WITH TIME ZONE"),
                    "localtime" => format!("TIME({precision})"),
                    _ => format!("TIMESTAMP({precision})"),
                };
                return Err(Diagnostic::new(
                    "22023",
                    format!("{label} precision must not be negative"),
                )
                .at(location)
                .into());
            }
            return Ok(Typed {
                ty,
                typmod: precision.min(6) as i32,
                form: Form::Other,
                location,
                returns_set: false,
            });
        }
        let outer_before = self.outer_vars.len();
        let agg_before = self.agg_refs.len();
        let cte_before = self.cte_refs.len();
        let mut args = Vec::with_capacity(arg_handles.len());
        for &a in &arg_handles {
            args.push(self.expr(scope, a)?);
        }
        // WITHIN GROUP (ORDER BY ...) expressions are appended to the
        // arguments of an ordered-set aggregate.
        let mut within_exprs: Vec<(&'a Expr<'a>, Option<&'a UsingClause<'a>>)> = Vec::new();
        if let Some(wg) = within_group {
            let clause = self.get(&self.get(wg).order_by);
            for item in self.list(&clause.items) {
                let item = self.get(item);
                let using = match item.order.as_ref().map(|o| self.get(o)) {
                    Some(SortOrder::Using(u)) => Some(u),
                    _ => None,
                };
                within_exprs.push((&item.expr, using));
            }
            for &(e, using) in &within_exprs {
                arg_handles.push(e);
                let t = self.expr(scope, e)?;
                // addTargetToSortList: an ordering operator written with
                // USING must be a btree ordering operator.
                if let Some(using) = using {
                    self.using_operator(using, t.ty, self.span(e).start)?;
                }
                args.push(t);
            }
            deco.aggregated = within_exprs.len();
        }
        // ParseComplexProjection: f(composite) may be the field f.
        let projection = if name.schema.is_none()
            && args.len() == 1
            && !matches!(self.get(application), FunctionCallApplication::Empty)
            && !deco.star
            && !deco.distinct
            && !deco.variadic
            && argnames.is_empty()
        {
            self.projection_field(self.types().base_type(args[0].ty), &name.name)
        } else {
            None
        };
        let is_projection = projection.is_some();
        let projected_name = name.name.clone();
        let typed = self.resolve_call_decorated(
            site,
            name,
            &arg_handles,
            &args,
            &argnames,
            location,
            projection,
            deco,
            srf_before,
        )?;
        // ParseComplexProjection on a whole-row reference gives the column
        // itself, with its origin.
        if is_projection
            && self.resolved_function(site).is_none()
            && let CallSite::Expr(h) = site
            && let Some((levelsup, item)) = self.whole_rows.get(arg_handles[0]).cloned()
        {
            let level = self.scope_at(scope, levelsup);
            if let Some(var) = self.relations.scan_ns_item_for_column(
                level,
                &item,
                levelsup,
                &projected_name,
                location,
            )? {
                self.analysis.vars.insert(h, var);
                return Ok(Typed {
                    form: Form::Var,
                    ..typed
                });
            }
        }
        // A window function call: its window, and for an aggregate its
        // FILTER.
        if let Some(over) = window
            && self.resolved_function(site).is_some_and(|f| f.window)
        {
            let is_aggregate = self
                .resolved_function(site)
                .is_some_and(|f| self.catalog()[f.function].aggregate.is_some());
            self.window_call(
                scope,
                over,
                &arg_handles,
                order_by,
                filter,
                deco,
                is_aggregate,
                location,
            )?;
            return Ok(typed);
        }
        // An aggregate's ORDER BY, DISTINCT and FILTER.
        if self
            .resolved_function(site)
            .is_some_and(|f| self.catalog()[f.function].aggregate.is_some())
        {
            let level = self.level();
            let (order_exprs, filter_expr) =
                self.aggregate_clauses(scope, &arg_handles, &args, order_by, filter, deco)?;
            // check_agg_arguments: the direct arguments of an ordered-set
            // aggregate do not set its level.
            let direct: Vec<&'a Expr<'a>> = if within_group.is_some() {
                arg_handles[..arg_handles.len() - deco.aggregated].to_vec()
            } else {
                Vec::new()
            };
            let aggregated: Vec<&'a Expr<'a>> = arg_handles[direct.len()..]
                .iter()
                .copied()
                .chain(order_exprs)
                .chain(filter_expr)
                .collect();
            let agg_level = self.check_agg_arguments(
                &direct,
                &aggregated,
                outer_before,
                agg_before,
                cte_before,
                location,
            )?;
            // Columns inside an aggregate's arguments are not subject to
            // the ungrouped-column check of the aggregate's level, outer
            // references from subqueries in them included. The direct
            // arguments of an ordered-set aggregate are.
            let direct_spans: Vec<std::ops::Range<usize>> =
                direct.iter().map(|h| self.span(h)).collect();
            let kept: Vec<OuterRef> = self.outer_vars[outer_before..]
                .iter()
                .filter(|r| {
                    r.level != agg_level || direct_spans.iter().any(|s| s.contains(&r.location))
                })
                .copied()
                .collect();
            self.outer_vars.truncate(outer_before);
            self.outer_vars.extend(kept);
            self.agg_level = (agg_level < level).then_some(agg_level);
            let registered = self.register_aggregate(location, false);
            self.agg_level = None;
            registered?;
            self.agg_refs.push(AggRef {
                level: agg_level,
                location,
            });
        }
        Ok(typed)
    }

    /// `transformWindowFuncCall`: the FILTER of an aggregate over a window,
    /// the placement rule, and the window the call names or defines.
    #[allow(clippy::too_many_arguments)]
    fn window_call(
        &mut self,
        scope: &Scope,
        over: &'a WindowSpec<'a>,
        arg_handles: &[&'a Expr<'a>],
        order_by: Option<&'a OrderByClause<'a>>,
        filter: Option<&'a pgtk_sql::ast::shared::expr::FilterClause<'a>>,
        deco: Decoration,
        is_aggregate: bool,
        location: usize,
    ) -> Result<()> {
        let _ = (arg_handles, order_by, deco);
        if is_aggregate && let Some(f) = filter {
            let expr = &self.get(&self.get(f).body).condition;
            let saved = self.expr_kind;
            self.expr_kind = ExprKind::Filter;
            let t = self.expr(scope, expr)?;
            let (_, steps) = self.coercer().coerce_to_boolean(&t, "FILTER")?;
            self.record_coercions(expr, steps);
            self.expr_kind = saved;
        }
        if let Some(message) = self.expr_kind.window_refusal() {
            return Err(Diagnostic::new("42P20", message).at(location).into());
        }
        match self.get(&self.get(over).body) {
            WindowSpecBody::Named(n) => {
                let (name, at) = self.col_id(n)?;
                if !self
                    .windows
                    .iter()
                    .any(|w| w.name.as_deref() == Some(name.as_str()))
                {
                    return Err(Diagnostic::new(
                        "42704",
                        format!("window \"{name}\" does not exist"),
                    )
                    .at(at)
                    .into());
                }
            }
            WindowSpecBody::Inline(spec) => {
                let from = self.span(over).start;
                let wd = self.window_spec(spec, from)?;
                self.windows.push(wd);
            }
        }
        self.has_window_funcs = true;
        self.window_locations.push(location);
        Ok(())
    }

    /// A `window_specification` as written. `from` is where the clause
    /// around it starts, for an empty specification that has no span.
    fn window_spec(&self, spec: &'a InlineWindowSpec<'a>, from: usize) -> Result<WindowDef<'a>> {
        // gram.y locates a window_specification at its opening parenthesis.
        let inner = self.span(spec).start;
        let location = if inner > self.source.len() {
            self.source[from..].find('(').map_or(from, |i| from + i)
        } else {
            let before = self.source[..inner].trim_end();
            if before.ends_with('(') {
                before.len() - 1
            } else {
                inner
            }
        };
        let s = self.get(spec);
        let refname = match s.ref_name {
            Some(ref r) => {
                let word = match self.get(r) {
                    WindowRefNameIdent::Text(t) => self.plain_word(t),
                    WindowRefNameIdent::Unicode(u) => self.unicode_word(u),
                };
                Some(self.fold_word(word, word.start)?)
            }
            None => None,
        };
        let partition = match s.partition_by {
            Some(ref p) => self.refs(&self.get(p).exprs),
            None => Vec::new(),
        };
        Ok(WindowDef {
            name: None,
            refname,
            partition,
            order_by: s.order_by.as_ref(),
            frame: s.frame.as_ref(),
            location,
        })
    }

    /// The start and end bounds of a frame as written; `None` for the end of
    /// a frame without `BETWEEN`. The grammar admits only the combinations
    /// that gram.y's `frame_extent` keeps.
    fn frame_bounds(
        &self,
        body: &'a WindowFrameBody<'a>,
    ) -> (FrameBound<'a>, usize, Option<FrameBound<'a>>, usize) {
        use pgtk_sql::ast::shared::expr::{
            WindowFrameBetweenExtent as Extent, WindowFrameEnd as End,
            WindowFrameEndAfterCurrentRow as AfterCurrent,
            WindowFrameEndAfterFollowing as AfterFollowing,
            WindowFrameEndAfterUnboundedFollowing as AfterUnboundedFollowing,
            WindowFrameSingleBound as Single,
        };
        let preceding = |h: &'a pgtk_sql::ast::shared::expr::WindowFramePreceding<'a>| {
            FrameBound::OffsetPreceding(&self.get(h).offset)
        };
        let following = |h: &'a pgtk_sql::ast::shared::expr::WindowFrameFollowing<'a>| {
            FrameBound::OffsetFollowing(&self.get(h).offset)
        };
        let end = |h: &'a End<'a>| match h {
            End::CurrentRow => FrameBound::CurrentRow,
            End::UnboundedPreceding => FrameBound::UnboundedPreceding,
            End::UnboundedFollowing => FrameBound::UnboundedFollowing,
            End::Preceding(p) => preceding(p),
            End::Following(f) => following(f),
        };
        match self.get(body) {
            WindowFrameBody::Single(single) => {
                let start = match self.get(&self.get(single).bound) {
                    Single::CurrentRow => FrameBound::CurrentRow,
                    Single::UnboundedPreceding => FrameBound::UnboundedPreceding,
                    // A declared rule refuses it when it is reduced.
                    Single::UnboundedFollowing => FrameBound::UnboundedFollowing,
                    Single::Preceding(p) => preceding(p),
                };
                (start, self.span(body).start, None, NO_LOCATION)
            }
            WindowFrameBody::Between(between) => {
                let extent = &self.get(between).extent;
                let start_at = self.span(&extent).start;
                match self.get(extent) {
                    // A declared rule refuses it when it is reduced.
                    Extent::FromUnboundedFollowing(e) => (
                        FrameBound::UnboundedFollowing,
                        start_at,
                        Some(match self.get(e) {
                            AfterUnboundedFollowing::CurrentRow => FrameBound::CurrentRow,
                            AfterUnboundedFollowing::UnboundedPreceding => {
                                FrameBound::UnboundedPreceding
                            }
                            AfterUnboundedFollowing::UnboundedFollowing => {
                                FrameBound::UnboundedFollowing
                            }
                            AfterUnboundedFollowing::Preceding(p) => preceding(p),
                            AfterUnboundedFollowing::Following(f) => following(f),
                        }),
                        self.span(e).start,
                    ),
                    Extent::FromUnboundedPreceding(e) => (
                        FrameBound::UnboundedPreceding,
                        start_at,
                        Some(end(e)),
                        self.span(e).start,
                    ),
                    Extent::FromPreceding(f) => {
                        let f = self.get(f);
                        (
                            preceding(&f.start),
                            start_at,
                            Some(end(&f.end)),
                            self.span(&f.end).start,
                        )
                    }
                    Extent::FromCurrentRow(e) => {
                        let bound = match self.get(e) {
                            AfterCurrent::CurrentRow => FrameBound::CurrentRow,
                            // A declared rule refuses it when it is reduced.
                            AfterCurrent::UnboundedPreceding => FrameBound::UnboundedPreceding,
                            AfterCurrent::UnboundedFollowing => FrameBound::UnboundedFollowing,
                            AfterCurrent::Following(f) => following(f),
                        };
                        (FrameBound::CurrentRow, start_at, Some(bound), NO_LOCATION)
                    }
                    Extent::FromFollowing(f) => {
                        let f = self.get(f);
                        let bound = match self.get(&f.end) {
                            // A declared rule refuses it when it is reduced.
                            AfterFollowing::UnboundedPreceding => FrameBound::UnboundedPreceding,
                            AfterFollowing::UnboundedFollowing => FrameBound::UnboundedFollowing,
                            AfterFollowing::Following(h) => following(h),
                        };
                        (following(&f.start), start_at, Some(bound), NO_LOCATION)
                    }
                }
            }
        }
    }

    /// `transformWindowDefinitions` over the query level's windows.
    fn window_definitions(
        &mut self,
        scope: &Scope,
        target_list: &mut Vec<TargetEntry>,
        target_exprs: &mut Vec<Option<&'a Expr<'a>>>,
    ) -> Result<()> {
        let defs = std::mem::take(&mut self.windows);
        // Each definition once transformed: its name, whether it has an
        // ORDER BY, and whether it has a frame clause.
        // Each definition once transformed: its name, its ORDER BY count,
        // whether it has a frame, and the type of its first ORDER BY key.
        let mut done: Vec<(Option<String>, usize, bool, Option<TypeRef>)> = Vec::new();
        for def in &defs {
            if let Some(name) = &def.name
                && done
                    .iter()
                    .any(|(n, _, _, _)| n.as_deref() == Some(name.as_str()))
            {
                return Err(Diagnostic::new(
                    "42P20",
                    format!("window \"{name}\" is already defined"),
                )
                .at(def.location)
                .into());
            }
            let refwc = match &def.refname {
                Some(r) => {
                    let Some(found) = done
                        .iter()
                        .find(|(n, _, _, _)| n.as_deref() == Some(r.as_str()))
                    else {
                        return Err(Diagnostic::new(
                            "42704",
                            format!("window \"{r}\" does not exist"),
                        )
                        .at(def.location)
                        .into());
                    };
                    Some(found.clone())
                }
                None => None,
            };
            // ORDER BY with the SQL99 rules, then PARTITION BY.
            let mut order_count = 0;
            let mut first_order_type: Option<TypeRef> = None;
            if let Some(ob) = def.order_by {
                let clause = self.get(ob);
                self.expr_kind = ExprKind::WindowOrder;
                for item in self.list(&clause.items) {
                    let item = self.get(item);
                    let index = self.find_targetlist_entry_sql99(
                        scope,
                        &item.expr,
                        target_list,
                        target_exprs,
                    )?;
                    self.extra_sortgroup_refs.push(index);
                    let entry = &mut target_list[index];
                    if self.types().is_unknown(entry.ty) {
                        entry.ty = self.types().builtin(Builtin::Text);
                        entry.typmod = -1;
                    }
                    let ty = entry.ty;
                    if let Some(SortOrder::Using(using)) = item.order.as_ref().map(|o| self.get(o))
                    {
                        self.using_operator(using, ty, self.span(&item.expr).start)?;
                        if first_order_type.is_none() {
                            first_order_type = Some(ty);
                        }
                        order_count += 1;
                        continue;
                    }
                    if self.types().btree_ordering(ty).is_none() {
                        return Err(Diagnostic::new(
                            "42883",
                            format!(
                                "could not identify an ordering operator for type {}",
                                self.types().format(ty)
                            ),
                        )
                        .hint("Use an explicit ordering operator or modify the query.")
                        .at(self.span(&item.expr).start)
                        .into());
                    }
                    if first_order_type.is_none() {
                        first_order_type = Some(ty);
                    }
                    order_count += 1;
                }
            }
            self.expr_kind = ExprKind::WindowPartition;
            for &expr in &def.partition {
                let index =
                    self.find_targetlist_entry_sql99(scope, expr, target_list, target_exprs)?;
                self.extra_sortgroup_refs.push(index);
                let entry = &mut target_list[index];
                if self.types().is_unknown(entry.ty) {
                    entry.ty = self.types().builtin(Builtin::Text);
                    entry.typmod = -1;
                }
                let ty = entry.ty;
                if self.types().equality_operator(ty).is_none() {
                    return Err(Diagnostic::new(
                        "42883",
                        format!(
                            "could not identify an equality operator for type {}",
                            self.types().format(ty)
                        ),
                    )
                    .at(self.span(expr).start)
                    .into());
                }
            }
            let mut order_type = first_order_type;
            if let Some((refname, ref_order_count, ref_has_frame, ref_order_type)) = &refwc {
                let refname = refname.clone().unwrap_or_default();
                let ref_has_order = &(*ref_order_count > 0);
                if !def.partition.is_empty() {
                    return Err(Diagnostic::new(
                        "42P20",
                        format!("cannot override PARTITION BY clause of window \"{refname}\""),
                    )
                    .at(def.location)
                    .into());
                }
                if order_count > 0 && *ref_has_order {
                    return Err(Diagnostic::new(
                        "42P20",
                        format!("cannot override ORDER BY clause of window \"{refname}\""),
                    )
                    .at(def.location)
                    .into());
                }
                if order_count == 0 {
                    order_count = *ref_order_count;
                    order_type = *ref_order_type;
                }
                if *ref_has_frame {
                    return Err(Diagnostic::new(
                        "42P20",
                        format!("cannot copy window \"{refname}\" because it has a frame clause"),
                    )
                    .at(def.location)
                    .into());
                }
            }
            let has_frame = def.frame.is_some();
            if let Some(frame) = def.frame {
                self.window_frame(scope, frame, order_count, order_type, def.location)?;
            }
            done.push((def.name.clone(), order_count, has_frame, order_type));
        }
        Ok(())
    }

    /// A frame clause: gram.y's bound rules, then the offsets typed as
    /// `transformFrameOffset` does.
    fn window_frame(
        &mut self,
        scope: &Scope,
        frame: &'a WindowFrameClause<'a>,
        order_count: usize,
        order_type: Option<TypeRef>,
        location: usize,
    ) -> Result<()> {
        let has_order = order_count > 0;
        let f = self.get(frame);
        let unit = self.get(&f.unit);
        let (start, start_at, end, end_at) = self.frame_bounds(&f.body);
        // gram.y's frame_extent rules that the grammar does not state (see
        // `WindowFrameBetween`), at the offending bound.
        let err = |m: &str, at: usize| -> crate::diagnostic::AnalyzeError {
            Diagnostic::new("42P20", m.to_owned()).at(at).into()
        };
        if start == FrameBound::UnboundedFollowing {
            return Err(err("frame start cannot be UNBOUNDED FOLLOWING", start_at));
        }
        if end == Some(FrameBound::UnboundedPreceding) {
            return Err(err("frame end cannot be UNBOUNDED PRECEDING", end_at));
        }
        let offsets: Vec<&'a Expr<'a>> = [Some(start), end]
            .into_iter()
            .flatten()
            .filter_map(|b| match b {
                FrameBound::OffsetPreceding(e) | FrameBound::OffsetFollowing(e) => Some(e),
                _ => None,
            })
            .collect();
        match unit {
            WindowFrameUnit::Range => {
                if !offsets.is_empty() && order_count != 1 {
                    return Err(Diagnostic::new(
                        "42P20",
                        "RANGE with offset PRECEDING/FOLLOWING requires exactly one ORDER BY column",
                    )
                    .at(location)
                    .into());
                }
            }
            WindowFrameUnit::Groups => {
                if !has_order {
                    return Err(Diagnostic::new(
                        "42P20",
                        "GROUPS mode requires an ORDER BY clause",
                    )
                    .at(location)
                    .into());
                }
            }
            WindowFrameUnit::Rows => {}
        }
        let (kind, construct) = match unit {
            WindowFrameUnit::Rows => (ExprKind::WindowFrameRows, "ROWS"),
            WindowFrameUnit::Groups => (ExprKind::WindowFrameGroups, "GROUPS"),
            WindowFrameUnit::Range => (ExprKind::WindowFrameRange, "RANGE"),
        };
        for e in offsets {
            self.expr_kind = kind;
            let typed = self.expr(scope, e)?;
            if matches!(unit, WindowFrameUnit::Range) {
                let order_type = order_type.expect("one ORDER BY column");
                self.range_offset(e, &typed, order_type)?;
            } else {
                let int8 = self.types().builtin(Builtin::Int8);
                self.coerce_to_specific_type(e, &typed, int8, construct)?;
            }
            if let Some(at) = self.locate_var(e) {
                return Err(Diagnostic::new(
                    "42P10",
                    format!("argument of {construct} must not contain variables"),
                )
                .at(at)
                .into());
            }
        }
        Ok(())
    }

    /// `ORDER BY ... USING op`: the operator over the sort type must be
    /// a btree `<` or `>` member.
    fn using_operator(
        &mut self,
        using: &'a UsingClause<'a>,
        ty: TypeRef,
        location: usize,
    ) -> Result<()> {
        // The operator as written, `!=` read as `<>` by the scanner.
        let name = match self.get(&self.get(using).op) {
            UsingOp::Plain(n) => {
                let span = self.span(n);
                let written = self.source[span].trim();
                ObjectName {
                    schema: None,
                    name: if written == "!=" { "<>" } else { written }.to_owned(),
                }
            }
            UsingOp::Decorated(d) => self.decorated_operator(d)?.0,
        };
        let at = self.span(&self.get(using).op).start;
        let op = name.name.clone();
        let operand = Typed {
            ty,
            typmod: -1,
            form: Form::Other,
            location,
            returns_set: false,
        };
        let resolved = self.resolver.make_op(&name, Some(&operand), &operand, at)?;
        // compatible_oper
        let coerced = resolved
            .left_coercions
            .iter()
            .chain(&resolved.right_coercions)
            .any(|step| step.path != crate::value::CoercionPath::RelabelType);
        if coerced {
            return Err(Diagnostic::new(
                "42883",
                format!(
                    "operator requires run-time type coercion: {}",
                    self.resolver.op_signature_string(&name, Some(ty), ty)
                ),
            )
            .at(at)
            .into());
        }
        // get_ordering_op_properties: "<" or ">" of any btree operator family
        // whose two input types are the same.
        let operator = &self.catalog()[resolved.operator];
        let valid = operator.left == Some(operator.right)
            && operator
                .btree_strategies
                .iter()
                .any(|s| matches!(s, BtreeStrategy::Less | BtreeStrategy::Greater));
        if !valid {
            return Err(Diagnostic::new(
                "42809",
                format!("operator {op} is not a valid ordering operator"),
            )
            .hint("Ordering operators must be \"<\" or \">\" members of btree operator families.")
            .at(at)
            .into());
        }
        Ok(())
    }

    /// `transformFrameOffset` for RANGE: the offset takes the type of the
    /// btree `in_range` support function for the ORDER BY key's type.
    /// The support functions are PostgreSQL's built-in ones, the same in
    /// versions 14 to 17.
    fn range_offset(&mut self, e: &'a Expr<'a>, typed: &Typed, order_type: TypeRef) -> Result<()> {
        let types = self.types();
        let opcintype = types.ordering_input_type(order_type);
        let rights: Vec<TypeRef> = [
            (
                Builtin::Int2,
                &[Builtin::Int8, Builtin::Int4, Builtin::Int2][..],
            ),
            (
                Builtin::Int4,
                &[Builtin::Int8, Builtin::Int4, Builtin::Int2][..],
            ),
            (Builtin::Int8, &[Builtin::Int8][..]),
            (Builtin::Float4, &[Builtin::Float8][..]),
            (Builtin::Float8, &[Builtin::Float8][..]),
            (Builtin::Numeric, &[Builtin::Numeric][..]),
            (Builtin::Date, &[Builtin::Interval][..]),
            (Builtin::Timestamp, &[Builtin::Interval][..]),
            (Builtin::Timestamptz, &[Builtin::Interval][..]),
            (Builtin::Time, &[Builtin::Interval][..]),
            (Builtin::Timetz, &[Builtin::Interval][..]),
            (Builtin::Interval, &[Builtin::Interval][..]),
        ]
        .into_iter()
        .find(|(left, _)| types.is(opcintype, *left))
        .map_or_else(Vec::new, |(_, rights)| {
            rights.iter().map(|b| types.builtin(*b)).collect()
        });
        if rights.is_empty() {
            return Err(Diagnostic::new(
                "0A000",
                format!(
                    "RANGE with offset PRECEDING/FOLLOWING is not supported for column type {}",
                    types.format(opcintype)
                ),
            )
            .at(typed.location)
            .into());
        }
        let node_type = typed.ty;
        let preferred = if types.is_unknown(node_type) {
            opcintype
        } else {
            node_type
        };
        let mut nmatches = 0;
        let mut selected: Option<TypeRef> = None;
        for right in rights {
            if !self
                .coercer()
                .can_coerce_type(&[node_type], &[right], CoercionContext::Implicit)
            {
                continue;
            }
            nmatches += 1;
            if selected != Some(preferred) {
                selected = Some(right);
            }
        }
        if nmatches == 0 {
            return Err(Diagnostic::new(
                "0A000",
                format!(
                    "RANGE with offset PRECEDING/FOLLOWING is not supported for column type {} and offset type {}",
                    types.format(opcintype),
                    types.format(node_type)
                ),
            )
            .hint("Cast the offset value to an appropriate type.")
            .at(typed.location)
            .into());
        }
        if nmatches != 1 && selected != Some(preferred) {
            return Err(Diagnostic::new(
                "0A000",
                format!(
                    "RANGE with offset PRECEDING/FOLLOWING has multiple interpretations for column type {} and offset type {}",
                    types.format(opcintype),
                    types.format(node_type)
                ),
            )
            .hint("Cast the offset value to the exact intended type.")
            .at(typed.location)
            .into());
        }
        let target = selected.expect("a match");
        self.coerce_to_specific_type(e, typed, target, "RANGE")
    }

    /// `findTargetlistEntrySQL99`: an expression, reusing an equal target
    /// entry or adding a resjunk one.
    fn find_targetlist_entry_sql99(
        &mut self,
        scope: &Scope,
        expr: &'a Expr<'a>,
        target_list: &mut Vec<TargetEntry>,
        target_exprs: &mut Vec<Option<&'a Expr<'a>>>,
    ) -> Result<usize> {
        let outer_before = self.outer_vars.len();
        let typed = self.expr(scope, expr)?;
        for (i, e) in target_exprs.iter().enumerate() {
            if let Some(e) = e
                && self.expr_equal(e, expr)
            {
                // The query keeps the entry and not this copy of it, so the
                // columns that a subquery in the copy refers to do not count.
                self.outer_vars.truncate(outer_before);
                return Ok(i);
            }
        }
        target_list.push(TargetEntry {
            collation_state: CollContext::new(),
            collation: None,
            name: String::new(),
            ty: typed.ty,
            typmod: typed.typmod,
            origin: None,
            junk: true,
            location: self.span(expr).start,
            fields: None,
            literal: None,
        });
        target_exprs.push(Some(expr));
        Ok(target_list.len() - 1)
    }

    /// `transformAggregateCall` and `check_agglevels_and_constraints` for a
    /// resolved aggregate.
    fn aggregate_clauses(
        &mut self,
        scope: &Scope,
        arg_handles: &[&'a Expr<'a>],
        args: &[Typed],
        order_by: Option<&'a OrderByClause<'a>>,
        filter: Option<&'a pgtk_sql::ast::shared::expr::FilterClause<'a>>,
        deco: Decoration,
    ) -> Result<AggregateClauses<'a>> {
        // Argument ORDER BY: SQL99 rules; a new expression is a junk entry.
        let mut order_exprs: Vec<&'a Expr<'a>> = Vec::new();
        if let Some(ob) = order_by {
            let clause = self.get(ob);
            let saved = self.expr_kind;
            self.expr_kind = ExprKind::OrderBy;
            for item in self.list(&clause.items) {
                let item = self.get(item);
                let mut t = self.expr(scope, &item.expr)?;
                if self.types().is_unknown(t.ty) {
                    let text = self.types().builtin(Builtin::Text);
                    let steps = self.coercer().coerce_to_common_type(&t, text, "ORDER BY")?;
                    self.record_coercions(&item.expr, steps);
                    t.ty = text;
                }
                if let Some(SortOrder::Using(using)) = item.order.as_ref().map(|o| self.get(o)) {
                    self.using_operator(using, t.ty, self.span(&item.expr).start)?;
                } else if self.types().btree_ordering(t.ty).is_none() {
                    return Err(Diagnostic::new(
                        "42883",
                        format!(
                            "could not identify an ordering operator for type {}",
                            self.types().format(t.ty)
                        ),
                    )
                    .hint("Use an explicit ordering operator or modify the query.")
                    .at(self.span(&item.expr).start)
                    .into());
                }
                order_exprs.push(&item.expr);
            }
            self.expr_kind = saved;
        }
        if deco.distinct {
            // transformDistinctClause(is_agg): ORDER BY items must be
            // arguments, and each argument needs an ordering operator.
            for &oe in &order_exprs {
                if !arg_handles.iter().any(|&a| self.expr_equal(a, oe)) {
                    return Err(Diagnostic::new(
                        "42P10",
                        "in an aggregate with DISTINCT, ORDER BY expressions must appear in argument list",
                    )
                    .at(self.span(oe).start)
                    .into());
                }
            }
            for (a, t) in arg_handles.iter().zip(args) {
                let ty = if self.types().is_unknown(t.ty) {
                    self.types().builtin(Builtin::Text)
                } else {
                    t.ty
                };
                if self.types().btree_ordering(ty).is_none() {
                    return Err(Diagnostic::new(
                        "42883",
                        format!(
                            "could not identify an ordering operator for type {}",
                            self.types().format(ty)
                        ),
                    )
                    .detail("Aggregates with DISTINCT must be able to sort their inputs.")
                    .at(self.span(a).start)
                    .into());
                }
            }
            if args.is_empty() {
                return Err(Diagnostic::new(
                    "42601",
                    "an aggregate with DISTINCT must have at least one argument",
                )
                .into());
            }
        }
        let mut filter_expr = None;
        if let Some(f) = filter {
            let expr = &self.get(&self.get(f).body).condition;
            let saved = self.expr_kind;
            self.expr_kind = ExprKind::Filter;
            let t = self.expr(scope, expr)?;
            let (_, steps) = self.coercer().coerce_to_boolean(&t, "FILTER")?;
            self.record_coercions(expr, steps);
            self.expr_kind = saved;
            filter_expr = Some(expr);
        }
        Ok((order_exprs, filter_expr))
    }

    /// `check_agg_arguments`: the level an aggregate belongs to, the
    /// nearest level of the columns and aggregates in its aggregated
    /// arguments and FILTER, and the checks on what its arguments hold.
    /// The references found since the given marks are the ones inside the
    /// call. Returns the level, 0 being the statement.
    fn check_agg_arguments(
        &self,
        direct: &[&'a Expr<'a>],
        aggregated: &[&'a Expr<'a>],
        outer_before: usize,
        agg_before: usize,
        cte_before: usize,
        location: usize,
    ) -> Result<usize> {
        let level = self.level();
        let direct_spans: Vec<std::ops::Range<usize>> =
            direct.iter().map(|h| self.span(h)).collect();
        let in_direct = |at: usize| direct_spans.iter().any(|s| at >= s.start && at < s.end);
        // Levels relative to this query: 0 is this level, 1 its parent.
        let min_var = |w: &Self, want_direct: bool, exprs: &[&'a Expr<'a>]| -> Option<usize> {
            let local = exprs.iter().any(|&h| w.contains_var(h));
            w.outer_vars[outer_before..]
                .iter()
                .filter(|r| r.level <= level && in_direct(r.location) == want_direct)
                .map(|r| level - r.level)
                .chain(local.then_some(0))
                .min()
        };
        let min_agg = |w: &Self, want_direct: bool| -> Option<(usize, usize)> {
            w.agg_refs[agg_before..]
                .iter()
                .filter(|r| r.level <= level && in_direct(r.location) == want_direct)
                .map(|r| (level - r.level, r.location))
                .min_by_key(|(l, _)| *l)
        };
        let min_cte = |w: &Self, want_direct: bool| -> Option<(usize, String)> {
            w.cte_refs[cte_before..]
                .iter()
                .filter(|r| r.level <= level && in_direct(r.location) == want_direct)
                .map(|r| (level - r.level, r.name.clone()))
                .min_by_key(|(l, _)| *l)
        };
        let nested = |at: usize| -> Diagnostic {
            Diagnostic::new("42803", "aggregate function calls cannot be nested").at(at)
        };
        let nested_cte = |name: &str| -> Diagnostic {
            Diagnostic::new("0A000", "outer-level aggregate cannot use a nested CTE")
                .detail(format!(
                    "CTE \"{name}\" is below the aggregate's semantic level."
                ))
                .at(location)
        };
        let var_level = min_var(self, false, aggregated);
        let agg_ref = min_agg(self, false);
        let agglevel = match (var_level, agg_ref) {
            (None, None) => 0,
            (None, Some((a, _))) => a,
            (Some(v), None) => v,
            (Some(v), Some((a, _))) => v.min(a),
        };
        if let Some((a, at)) = agg_ref
            && a == agglevel
        {
            return Err(nested(at).into());
        }
        if let Some((c, cte)) = min_cte(self, false)
            && c < agglevel
        {
            return Err(nested_cte(&cte).into());
        }
        if !direct.is_empty() {
            if let Some(v) = min_var(self, true, direct)
                && v < agglevel
            {
                let at = self
                    .locate_var_of_level(direct, level - v, outer_before)
                    .unwrap_or(location);
                return Err(Diagnostic::new(
                    "42803",
                    "outer-level aggregate cannot contain a lower-level variable in its direct arguments",
                )
                .at(at)
                .into());
            }
            if let Some((a, at)) = min_agg(self, true)
                && a <= agglevel
            {
                return Err(nested(at).into());
            }
            if let Some((c, cte)) = min_cte(self, true)
                && c < agglevel
            {
                return Err(nested_cte(&cte).into());
            }
        }
        Ok(level - agglevel)
    }

    /// `locate_var_of_level`: the first column reference of the given
    /// level (0 being the statement) inside the expressions.
    fn locate_var_of_level(
        &self,
        exprs: &[&'a Expr<'a>],
        wanted: usize,
        outer_before: usize,
    ) -> Option<usize> {
        let spans: Vec<std::ops::Range<usize>> = exprs.iter().map(|h| self.span(h)).collect();
        let inside = |at: usize| spans.iter().any(|s| at >= s.start && at < s.end);
        let mut best: Option<usize> = self.outer_vars[outer_before..]
            .iter()
            .filter(|r| r.level == wanted && inside(r.location))
            .map(|r| r.location)
            .min();
        if wanted == self.level() {
            let local = self.locate_direct_var(exprs);
            best = match (best, local) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        best
    }

    /// The first column of this query level inside the expressions, without
    /// those that a subquery refers to.
    fn locate_direct_var(&self, exprs: &[&'a Expr<'a>]) -> Option<usize> {
        let spans: Vec<std::ops::Range<usize>> = exprs.iter().map(|h| self.span(h)).collect();
        let inside = |at: usize| spans.iter().any(|s| at >= s.start && at < s.end);
        // The columns of a subquery are of its own level. The left side of
        // `x IN (SELECT ...)` is not in the subquery.
        let subqueries: Vec<&std::ops::Range<usize>> = self
            .sublink_info
            .iter()
            .map(|(_, info)| &info.span)
            .filter(|s| inside(s.start))
            .collect();
        self.analysis
            .vars
            .iter()
            .filter(|(h, v)| {
                let s = self.key_span(*h);
                v.levelsup == 0
                    && inside(s.start)
                    && !subqueries
                        .iter()
                        .any(|sl| s.start >= sl.start && s.end <= sl.end)
            })
            .map(|(h, _)| self.key_span(h).start)
            .min()
    }

    /// `check_agglevels_and_constraints`: the aggregate is placed at its
    /// own level, which must allow one.
    fn register_aggregate(&mut self, location: usize, grouping: bool) -> Result<()> {
        let refusal = |kind: ExprKind| {
            let message = kind.aggregate_refusal();
            if grouping {
                message.replace("aggregate functions", "grouping operations")
            } else {
                message
            }
        };
        if let Some(outer) = self.agg_level {
            let kind = self.outer_kinds[outer];
            if kind.refuses_aggregate() {
                return Err(Diagnostic::new("42803", refusal(kind)).at(location).into());
            }
            self.outer_agg_levels.push(outer);
            return Ok(());
        }
        if self.expr_kind.refuses_aggregate() {
            return Err(Diagnostic::new("42803", refusal(self.expr_kind))
                .at(location)
                .into());
        }
        self.has_aggs = true;
        self.agg_locations.push(location);
        Ok(())
    }

    /// The field `name` of a composite type, for function-call syntax.
    fn projection_field(&self, ty: TypeRef, name: &str) -> Option<Projection> {
        match &self.catalog()[ty].kind {
            pgtk_catalog::TypeKind::Composite(detail) => detail
                .fields
                .iter()
                .find(|f| f.name.as_str() == name)
                .map(|f| Projection {
                    ty: f.ty,
                    typmod: f.typmod.0,
                }),
            _ => None,
        }
    }

    /// `ParseFuncOrColumn` for arguments already transformed.
    fn resolve_call(
        &mut self,
        handle: &'a Expr<'a>,
        name: ObjectName,
        arg_handles: &[&'a Expr<'a>],
        args: &[Typed],
        location: usize,
        projection: Option<Projection>,
    ) -> Result<Typed> {
        let srf_before = self.last_srf;
        self.resolve_call_decorated(
            CallSite::Expr(handle),
            name,
            arg_handles,
            args,
            &[],
            location,
            projection,
            Decoration::default(),
            srf_before,
        )
    }

    /// `check_srf_call_placement` and the aggregate-argument rule for a
    /// call or operator that returns a set.
    fn check_srf_placement(&mut self, location: usize, srf_before: Option<usize>) -> Result<()> {
        if self.expr_kind == ExprKind::FromFunction && self.last_srf != srf_before {
            // A set-returning function inside the arguments of one in FROM.
            return Err(Diagnostic::new(
                "0A000",
                "set-returning functions must appear at top level of FROM",
            )
            .at(self.last_srf.unwrap_or(location))
            .into());
        }
        self.last_srf = Some(location);
        if matches!(
            self.expr_kind,
            ExprKind::SelectTarget
                | ExprKind::GroupBy
                | ExprKind::OrderBy
                | ExprKind::DistinctOn
                | ExprKind::ValuesSingle
                | ExprKind::WindowPartition
                | ExprKind::WindowOrder
        ) {
            self.has_target_srfs = true;
        }
        if self.in_agg_args > 0 {
            return Err(Diagnostic::new(
                "0A000",
                "aggregate function calls cannot contain set-returning function calls",
            )
            .hint("You might be able to move the set-returning function into a LATERAL FROM item.")
            .at(location)
            .into());
        }
        if matches!(self.expr_kind, ExprKind::JoinOn | ExprKind::JoinUsing) {
            return Err(Diagnostic::new(
                "0A000",
                "set-returning functions are not allowed in JOIN conditions",
            )
            .at(location)
            .into());
        }
        if matches!(
            self.expr_kind,
            ExprKind::WindowFrameRows | ExprKind::WindowFrameRange | ExprKind::WindowFrameGroups
        ) {
            return Err(Diagnostic::new(
                "0A000",
                "set-returning functions are not allowed in window definitions",
            )
            .at(location)
            .into());
        }
        // PostgreSQL 19 refuses them in PARTITION BY and ORDER BY as well.
        if matches!(
            self.expr_kind,
            ExprKind::WindowPartition | ExprKind::WindowOrder
        ) && self.settings.target_version() >= TargetVersion::Pg19
        {
            return Err(Diagnostic::new(
                "0A000",
                "set-returning functions are not allowed in window definitions",
            )
            .at(location)
            .into());
        }
        if self.expr_kind == ExprKind::MergeWhen {
            return Err(Diagnostic::new(
                "0A000",
                "set-returning functions are not allowed in MERGE WHEN conditions",
            )
            .at(location)
            .into());
        }
        if self.expr_kind == ExprKind::CallArgument {
            return Err(Diagnostic::new(
                "0A000",
                "set-returning functions are not allowed in CALL arguments",
            )
            .at(location)
            .into());
        }
        if matches!(
            self.expr_kind,
            ExprKind::IndexExpression | ExprKind::IndexPredicate
        ) {
            let what = if self.expr_kind == ExprKind::IndexExpression {
                "index expressions"
            } else {
                "index predicates"
            };
            return Err(Diagnostic::new(
                "0A000",
                format!("set-returning functions are not allowed in {what}"),
            )
            .at(location)
            .into());
        }
        if self.expr_kind.refuses_srf() {
            return Err(Diagnostic::new(
                "0A000",
                format!(
                    "set-returning functions are not allowed in {}",
                    self.expr_kind.name()
                ),
            )
            .at(location)
            .into());
        }
        Ok(())
    }

    /// The Diagnostic with a label on each argument of a call, with the
    /// argument's type: what the call gave a function that takes no such
    /// types.
    fn label_arguments(
        &self,
        mut d: Diagnostic,
        arg_handles: &[&'a Expr<'a>],
        args: &[Typed],
    ) -> Diagnostic {
        if arg_handles.len() != args.len() {
            return d;
        }
        for (&handle, arg) in arg_handles.iter().zip(args) {
            d = d.label_span(self.span(handle), self.has_type(arg.ty), false);
        }
        d
    }

    /// The text of a label on an expression of the type `ty`.
    fn has_type(&self, ty: TypeRef) -> String {
        format!("has type `{}`", self.types().format(ty))
    }

    /// The Diagnostic of two expressions whose types `select_common_type`
    /// cannot match, with a label on each: `first`, whose type the others
    /// were matched to, and `offender`, the first that does not match it.
    /// Each side is the expression's span, or else its location, and its
    /// type.
    fn explain_mismatch(
        &self,
        d: Diagnostic,
        first: (Option<std::ops::Range<usize>>, usize, TypeRef),
        offender: (Option<std::ops::Range<usize>>, usize, TypeRef),
    ) -> Diagnostic {
        let types = self.types();
        let (p, n) = (first.2, offender.2);
        let mut d = d;
        for ((span, location, ty), primary) in [(offender, true), (first, false)] {
            let text = self.has_type(ty);
            d = match span.filter(|span| *span != (0..0)) {
                Some(span) => d.label_span(span, text, primary),
                None => d.label_token_at(location, text, primary),
            };
        }
        let pc = category_name(types.category(types.base_type(p)));
        let nc = category_name(types.category(types.base_type(n)));
        d.explained(
            crate::Explanation::default()
                .with_note(format!(
                    "`{}` is {pc} and `{}` is {nc}, and a common type must be of one category",
                    types.format(p),
                    types.format(n)
                ))
                .with_help("cast one of them to the type of the other"),
        )
    }

    /// The Diagnostic of a cast that the Catalog has no way to make, with
    /// a label on the operand and its type, `operand` as
    /// [`Self::explain_mismatch`] takes a side, and on the target type
    /// name, when it is written.
    fn explain_cast(
        &self,
        d: Diagnostic,
        operand: (Option<std::ops::Range<usize>>, usize, TypeRef),
        target_span: Option<std::ops::Range<usize>>,
        target: TypeRef,
    ) -> Diagnostic {
        let (span, location, ty) = operand;
        let text = self.has_type(ty);
        let mut d = match span.filter(|span| *span != (0..0)) {
            Some(span) => d.label_span(span, text, true),
            None => d.label_token_at(location, text, true),
        };
        let source = self.types().format(ty);
        let target = self.types().format(target);
        if let Some(span) = target_span {
            d = d.label_span(span, format!("is the type `{target}`"), false);
        }
        d.explained(crate::Explanation::default().with_note(format!(
            "no cast from `{source}` to `{target}` is in the catalog"
        )))
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_call_decorated(
        &mut self,
        site: CallSite<'a>,
        name: ObjectName,
        arg_handles: &[&'a Expr<'a>],
        args: &[Typed],
        argnames: &[String],
        location: usize,
        projection: Option<Projection>,
        deco: Decoration,
        srf_before: Option<usize>,
    ) -> Result<Typed> {
        let resolved = match self
            .resolver
            .parse_func(&name, args, argnames, location, projection, deco)
        {
            Ok(resolved) => resolved,
            Err(AnalyzeError::Diagnostic(d)) if d.sqlstate == "42883" => {
                return Err(self.label_arguments(*d, arg_handles, args).into());
            }
            Err(error) => return Err(error),
        };
        match resolved {
            ResolvedFunc::Window {
                func,
                rettype,
                retset,
                declared,
                is_aggregate,
            } => {
                // ParseFuncOrColumn's checks on a WindowFunc.
                let span = self.site_span(site);
                if self.has_window_funcs
                    && let Some(&inner) = self
                        .window_locations
                        .iter()
                        .find(|&&l| l > span.start && l < span.end)
                {
                    return Err(
                        Diagnostic::new("42P20", "window function calls cannot be nested")
                            .at(inner)
                            .into(),
                    );
                }
                if deco.distinct {
                    return Err(Diagnostic::new(
                        "0A000",
                        "DISTINCT is not implemented for window functions",
                    )
                    .at(location)
                    .into());
                }
                if is_aggregate && args.is_empty() && !deco.star {
                    return Err(Diagnostic::new(
                        "42809",
                        format!(
                            "{}(*) must be used to call a parameterless aggregate function",
                            name.display()
                        ),
                    )
                    .at(location)
                    .into());
                }
                if deco.order_by {
                    return Err(Diagnostic::new(
                        "0A000",
                        "aggregate ORDER BY is not implemented for window functions",
                    )
                    .at(location)
                    .into());
                }
                if !is_aggregate && deco.filter {
                    return Err(Diagnostic::new(
                        "0A000",
                        "FILTER is not implemented for non-aggregate window functions",
                    )
                    .at(location)
                    .into());
                }
                if self.last_srf != srf_before {
                    return Err(Diagnostic::new(
                        "0A000",
                        "window function calls cannot contain set-returning function calls",
                    )
                    .hint("You might be able to move the set-returning function into a LATERAL FROM item.")
                    .at(self.last_srf.unwrap_or(location))
                    .into());
                }
                if retset {
                    return Err(
                        Diagnostic::new("42P13", "window functions cannot return sets")
                            .at(location)
                            .into(),
                    );
                }
                for (i, (&a, arg)) in arg_handles.iter().zip(args).enumerate() {
                    if i < declared.len() && arg.ty != declared[i] {
                        let (_, steps) = self.coercer().coerce_type(
                            arg,
                            declared[i],
                            -1,
                            CoercionContext::Implicit,
                        )?;
                        self.record_coercions(a, steps);
                    }
                }
                self.record_function(
                    site,
                    FunctionResolution {
                        function: func,
                        declared,
                        returns_set: false,
                        window: true,
                    },
                );
                Ok(Typed {
                    ty: rettype,
                    typmod: -1,
                    form: Form::Other,
                    location,
                    returns_set: false,
                })
            }
            ResolvedFunc::Aggregate {
                func,
                rettype,
                declared,
                kind,
                direct_args,
            } => {
                // unify_hypothetical_args: each hypothetical direct
                // argument and its ordering column take a common type.
                let mut args: Vec<Typed> = args.to_vec();
                if kind == pgtk_catalog::AggregateKind::HypotheticalSet {
                    let aggregated = arg_handles.len() - direct_args;
                    let non_hypothetical = direct_args - aggregated;
                    let any = self.types().builtin(Builtin::Any);
                    for hargpos in non_hypothetical..direct_args {
                        let aargpos = direct_args + (hargpos - non_hypothetical);
                        if declared[hargpos] != any {
                            continue;
                        }
                        let (aarg, harg) = (args[aargpos].clone(), args[hargpos].clone());
                        let common = match self.coercer().common_type(&[aarg.ty, harg.ty]) {
                            Ok(t) => t,
                            Err((p, n)) => {
                                let types = self.types();
                                return Err(Diagnostic::new(
                                    "42804",
                                    format!(
                                        "WITHIN GROUP types {} and {} cannot be matched",
                                        types.format(p),
                                        types.format(n)
                                    ),
                                )
                                .at(harg.location)
                                .into());
                            }
                        };
                        for pos in [hargpos, aargpos] {
                            let steps = self.coercer().coerce_to_common_type(
                                &args[pos],
                                common,
                                "WITHIN GROUP",
                            )?;
                            self.record_coercions(arg_handles[pos], steps);
                            args[pos].ty = common;
                        }
                    }
                }
                let args = &args;
                for (i, (&a, arg)) in arg_handles.iter().zip(args).enumerate() {
                    if arg.returns_set {
                        return Err(Diagnostic::new(
                            "0A000",
                            "aggregate function calls cannot contain set-returning function calls",
                        )
                        .hint("You might be able to move the set-returning function into a LATERAL FROM item.")
                        .at(arg.location)
                        .into());
                    }
                    if i < declared.len() && arg.ty != declared[i] {
                        let (_, steps) = self.coercer().coerce_type(
                            arg,
                            declared[i],
                            -1,
                            CoercionContext::Implicit,
                        )?;
                        self.record_coercions(a, steps);
                    }
                }
                self.record_function(
                    site,
                    FunctionResolution {
                        function: func,
                        declared,
                        returns_set: false,
                        window: false,
                    },
                );
                Ok(Typed {
                    ty: rettype,
                    typmod: -1,
                    form: Form::Other,
                    location,
                    returns_set: false,
                })
            }
            ResolvedFunc::Projection(p) => Ok(Typed {
                ty: p.ty,
                typmod: p.typmod,
                form: Form::Other,
                location,
                returns_set: false,
            }),
            ResolvedFunc::Coercion { target } => {
                let (result, steps) =
                    self.coercer()
                        .coerce_type(&args[0], target, -1, CoercionContext::Explicit)?;
                self.record_coercions(arg_handles[0], steps);
                Ok(Typed { location, ..result })
            }
            ResolvedFunc::Function {
                func,
                rettype,
                retset,
                declared,
            } => {
                for (i, (&a, arg)) in arg_handles.iter().zip(args).enumerate() {
                    if arg.ty != declared[i] {
                        let (_, steps) = self.coercer().coerce_type(
                            arg,
                            declared[i],
                            -1,
                            CoercionContext::Implicit,
                        )?;
                        self.record_coercions(a, steps);
                    }
                }
                if retset {
                    self.check_srf_placement(location, srf_before)?;
                }
                self.record_function(
                    site,
                    FunctionResolution {
                        function: func,
                        declared,
                        returns_set: retset,
                        window: false,
                    },
                );
                Ok(Typed {
                    ty: rettype,
                    typmod: -1,
                    form: Form::Other,
                    location,
                    returns_set: retset,
                })
            }
        }
    }

    /// The operand of a cast: `ARRAY[...]` learns its element type from the
    /// cast's target, as `transformTypeCast` arranges.
    fn cast_operand(
        &mut self,
        scope: &Scope,
        inner: &'a Expr<'a>,
        cast_type: &'a pgtk_sql::ast::shared::expr::CastType<'a>,
    ) -> Result<Typed> {
        if let Expr::Array(a) = self.get(inner)
            && let ArrayExpr::Bracket(b) = self.get(a)
        {
            let tn = self.type_name(cast_type)?;
            let (target, target_typmod) = self.typenames.resolve(&tn)?;
            let (base, base_typmod) = self.types().base_type_and_typmod(target, target_typmod);
            if let Some(element) = self.types().element_type(base) {
                let elements = self.array_items(self.get(b).elements.as_ref());
                let location = self.span(inner).start;
                let typed = self.array_expr(
                    scope,
                    &elements,
                    location,
                    Some((base, element, base_typmod)),
                )?;
                self.record_type(inner, &typed);
                return Ok(typed);
            }
        }
        self.expr(scope, inner)
    }

    /// `transformTypeCast`.
    fn type_cast(
        &mut self,
        handle: &'a Expr<'a>,
        inner: &'a Expr<'a>,
        arg: &Typed,
        cast_type: &'a pgtk_sql::ast::shared::expr::CastType<'a>,
        cast_location: usize,
    ) -> Result<Typed> {
        let tn = self.type_name(cast_type)?;
        let (target, target_typmod) = self.typenames.resolve(&tn)?;
        let _ = handle;
        match self.coercer().coerce_to_target_type(
            arg,
            target,
            target_typmod,
            CoercionContext::Explicit,
        )? {
            Some((result, steps)) => {
                self.record_coercions(inner, steps);
                Ok(Typed {
                    location: arg.location,
                    ..result
                })
            }
            None => {
                // typeInheritsFrom / typeIsOfTypedTable: inheritance is not
                // in the Catalog, so a cast between two relation row types
                // may be one PostgreSQL allows.
                let types = self.types();
                if types.is_complex(types.base_type(arg.ty))
                    && types.is_complex(types.base_type(target))
                {
                    return Err(unsupported(
                        "row type conversion",
                        Some(cast_location..cast_location),
                    ));
                }
                let d = Diagnostic::new(
                    "42846",
                    format!(
                        "cannot cast type {} to {}",
                        types.format(arg.ty),
                        types.format(target)
                    ),
                )
                .at(cast_location);
                let operand = self.span(inner);
                let target_span = self.span(cast_type);
                Err(self
                    .explain_cast(
                        d,
                        (Some(operand), arg.location, arg.ty),
                        Some(target_span),
                        target,
                    )
                    .into())
            }
        }
    }

    /// A typed literal, `int4 '1'`: a cast of an unknown constant whose
    /// location is the string's.
    fn typed_literal(
        &mut self,
        handle: &'a Expr<'a>,
        f: &'a TypeCastFunc<'a>,
        location: usize,
    ) -> Result<Typed> {
        let (tn, value) = match self.get(f) {
            TypeCastFunc::Fixed(fixed) => {
                let fixed = self.get(fixed);
                let (name, typmods) = self.fixed_type(&fixed.type_name)?;
                (
                    TypeName {
                        schema: Some("pg_catalog".to_owned()),
                        name: name.to_owned(),
                        typmods,
                        array_dims: 0,
                        location,
                    },
                    &fixed.value,
                )
            }
            #[cfg(feature = "since-pg17")]
            TypeCastFunc::Json(j) => (
                TypeName {
                    schema: Some("pg_catalog".to_owned()),
                    name: "json".to_owned(),
                    typmods: Vec::new(),
                    array_dims: 0,
                    location,
                },
                &self.get(j).value,
            ),
            TypeCastFunc::Named(named) => {
                let named = self.get(named);
                let word = self.type_function_word(&named.type_name);
                let name = self.fold_word(word, location)?;
                (
                    TypeName {
                        schema: None,
                        name,
                        typmods: Vec::new(),
                        array_dims: 0,
                        location,
                    },
                    &named.value,
                )
            }
        };
        let (text, string_span) = self.sconst(value);
        let arg = make_const(self.types(), LiteralKind::String, &text, string_span.start);
        let (target, target_typmod) = self.typenames.resolve(&tn)?;
        match self.coercer().coerce_to_target_type(
            &arg,
            target,
            target_typmod,
            CoercionContext::Explicit,
        )? {
            Some((result, steps)) => {
                self.record_coercions(handle, steps);
                Ok(result)
            }
            None => Err(Diagnostic::new(
                "42846",
                format!(
                    "cannot cast type {} to {}",
                    self.types().format(arg.ty),
                    self.types().format(target)
                ),
            )
            .at(location)
            .into()),
        }
    }

    /// `makeStringConstCast`: an unknown string constant cast to a type,
    /// located at the string.
    fn string_const_cast(
        &mut self,
        handle: &'a Expr<'a>,
        tn: TypeName,
        value: &'a Sconst<'a>,
        cast_location: usize,
    ) -> Result<Typed> {
        let (text, string_span) = self.sconst(value);
        let arg = make_const(self.types(), LiteralKind::String, &text, string_span.start);
        let (target, target_typmod) = self.typenames.resolve(&tn)?;
        match self.coercer().coerce_to_target_type(
            &arg,
            target,
            target_typmod,
            CoercionContext::Explicit,
        )? {
            Some((result, steps)) => {
                self.record_coercions(handle, steps);
                Ok(result)
            }
            None => Err(Diagnostic::new(
                "42846",
                format!(
                    "cannot cast type {} to {}",
                    self.types().format(arg.ty),
                    self.types().format(target)
                ),
            )
            .at(cast_location)
            .into()),
        }
    }

    /// The elements of an `ARRAY[...]` or of one of its sub-lists.
    fn array_items(&self, elements: Option<&'a ArrayElements<'a>>) -> Vec<ArrayItem<'a>> {
        match elements.map(|e| self.get(e)) {
            None => Vec::new(),
            Some(ArrayElements::Nested(n)) => {
                self.refs(n).into_iter().map(ArrayItem::Nested).collect()
            }
            Some(ArrayElements::Exprs(x)) => {
                self.refs(x).into_iter().map(ArrayItem::Expr).collect()
            }
        }
    }

    /// `transformArrayExpr` without a target type: the elements share a
    /// common type and the result is its array type.
    fn array_expr(
        &mut self,
        scope: &Scope,
        elements: &[ArrayItem<'a>],
        location: usize,
        target: Option<(TypeRef, TypeRef, crate::types::Typmod)>,
    ) -> Result<Typed> {
        let mut multidims = false;
        let mut typed: Vec<(Option<&'a Expr<'a>>, Typed)> = Vec::new();
        for &e in elements {
            match e {
                ArrayItem::Nested(n) => {
                    let inner = self.array_items(self.get(n).elements.as_ref());
                    let t = self.array_expr(scope, &inner, location, target)?;
                    multidims = true;
                    typed.push((None, t));
                }
                ArrayItem::Expr(x) => {
                    let t = self.expr(scope, x)?;
                    if !multidims
                        && !self.types().is(t.ty, Builtin::Int2vector)
                        && !self.types().is(t.ty, Builtin::Oidvector)
                        && self.types().is_array(t.ty)
                    {
                        multidims = true;
                    }
                    typed.push((Some(x), t));
                }
            }
        }
        let (array_type, coerce_type, coerce_hard, typmod) =
            if let Some((array, element, typmod)) = target {
                (array, if multidims { array } else { element }, true, typmod)
            } else {
                if typed.is_empty() {
                    return Err(Diagnostic::new("42P18", "cannot determine type of empty array")
                    .hint("Explicitly cast to the desired type, for example ARRAY[]::integer[].")
                    .at(location)
                    .into());
                }
                let type_list: Vec<TypeRef> = typed.iter().map(|(_, t)| t.ty).collect();
                let coerce_type = match self.coercer().common_type(&type_list) {
                    Ok(t) => t,
                    Err((p, n)) => {
                        let offender = typed
                            .iter()
                            .find(|(_, t)| self.types().base_type(t.ty) == n)
                            .map_or(location, |(_, t)| t.location);
                        let d = Diagnostic::new(
                            "42804",
                            format!(
                                "ARRAY types {} and {} cannot be matched",
                                self.types().format(p),
                                self.types().format(n)
                            ),
                        )
                        .at(offender);
                        let side = |ty: TypeRef| {
                            typed
                                .iter()
                                .find(|(_, t)| self.types().base_type(t.ty) == ty)
                                .map(|(e, t)| (e.map(|e| self.span(e)), t.location, t.ty))
                        };
                        let d = match (side(p), side(n)) {
                            (Some(first), Some(offender)) => {
                                self.explain_mismatch(d, first, offender)
                            }
                            _ => d,
                        };
                        return Err(d.into());
                    }
                };
                let array_type = if multidims {
                    if self.types().element_type(coerce_type).is_none() {
                        return Err(Diagnostic::new(
                            "42704",
                            format!(
                                "could not find element type for data type {}",
                                self.types().format(coerce_type)
                            ),
                        )
                        .at(location)
                        .into());
                    }
                    coerce_type
                } else {
                    let Some(array) = self.types().array_type(coerce_type) else {
                        return Err(Diagnostic::new(
                            "42704",
                            format!(
                                "could not find array type for data type {}",
                                self.types().format(coerce_type)
                            ),
                        )
                        .at(location)
                        .into());
                    };
                    array
                };
                (array_type, coerce_type, false, -1)
            };
        for (h, t) in &typed {
            if coerce_hard {
                let coerced = self.coercer().coerce_to_target_type(
                    t,
                    coerce_type,
                    typmod,
                    CoercionContext::Explicit,
                )?;
                match coerced {
                    Some((_, steps)) => {
                        if let Some(h) = h {
                            self.record_coercions(h, steps);
                        }
                    }
                    None => {
                        let d = Diagnostic::new(
                            "42846",
                            format!(
                                "cannot cast type {} to {}",
                                self.types().format(t.ty),
                                self.types().format(coerce_type)
                            ),
                        )
                        .at(t.location);
                        return Err(self
                            .explain_cast(
                                d,
                                (h.map(|h| self.span(h)), t.location, t.ty),
                                None,
                                coerce_type,
                            )
                            .into());
                    }
                }
            } else if t.ty != coerce_type {
                let steps = self
                    .coercer()
                    .coerce_to_common_type(t, coerce_type, "ARRAY")?;
                if let Some(h) = h {
                    self.record_coercions(h, steps);
                }
            }
        }
        Ok(Typed {
            ty: array_type,
            typmod: -1,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// `transformCaseExpr`.
    fn case_expr(
        &mut self,
        scope: &Scope,
        body: &'a CaseBody<'a>,
        location: usize,
    ) -> Result<Typed> {
        let (operand, first, rest, else_clause) = match self.get(body) {
            CaseBody::Searched(s) => {
                let s = self.get(s);
                (None, &s.first_arm, &s.rest_arms, s.else_clause.as_ref())
            }
            CaseBody::Simple(s) => {
                let s = self.get(s);
                (
                    Some(&s.operand),
                    &s.first_arm,
                    &s.rest_arms,
                    s.else_clause.as_ref(),
                )
            }
        };
        let srf_before = self.last_srf;
        // The operand: an unknown one becomes text.
        let placeholder = match operand {
            None => None,
            Some(o) => {
                let mut t = self.expr(scope, o)?;
                if self.types().is_unknown(t.ty) {
                    let text = self.types().builtin(Builtin::Text);
                    let steps = self.coercer().coerce_to_common_type(&t, text, "CASE")?;
                    self.record_coercions(o, steps);
                    t.ty = text;
                }
                Some(t)
            }
        };
        let mut arms: Vec<&'a pgtk_sql::ast::shared::expr::CaseWhenArm<'a>> = vec![self.get(first)];
        arms.extend(self.refs(rest));
        let mut results: Vec<(Option<&'a Expr<'a>>, Typed)> = Vec::new();
        for arm in arms {
            let arm = self.get(arm);
            let cond = self.expr(scope, &arm.condition)?;
            match &placeholder {
                None => {
                    let (_, steps) = self.coercer().coerce_to_boolean(&cond, "CASE/WHEN")?;
                    self.record_coercions(&arm.condition, steps);
                }
                Some(p) => {
                    // placeholder = value, then coerced to boolean.
                    let when_location = self.span(&arm.condition).start;
                    let resolved = self.resolver.make_op(
                        &ObjectName {
                            schema: None,
                            name: "=".to_owned(),
                        },
                        Some(p),
                        &cond,
                        when_location,
                    )?;
                    self.record_coercions(&arm.condition, resolved.right_coercions);
                    let (_, steps) = self
                        .coercer()
                        .coerce_to_boolean(&resolved.result, "CASE/WHEN")?;
                    let _ = steps;
                }
            }
            let r = self.expr(scope, &arm.result)?;
            results.push((Some(&arm.result), r));
        }
        let default = match else_clause {
            Some(e) => {
                let e = self.get(&self.get(e).result);
                (Some(e), self.expr(scope, e)?)
            }
            None => (
                None,
                make_const(self.types(), LiteralKind::Null, "", location),
            ),
        };
        // select_common_type over [default, results...].
        let mut all = vec![default];
        all.extend(results);
        let type_list: Vec<TypeRef> = all.iter().map(|(_, t)| t.ty).collect();
        let ptype = match self.coercer().common_type(&type_list) {
            Ok(t) => t,
            Err((p, n)) => {
                let offender = all
                    .iter()
                    .find(|(_, t)| self.types().base_type(t.ty) == n)
                    .map_or(location, |(_, t)| t.location);
                let d = Diagnostic::new(
                    "42804",
                    format!(
                        "CASE types {} and {} cannot be matched",
                        self.types().format(p),
                        self.types().format(n)
                    ),
                )
                .at(offender);
                let side = |ty: TypeRef| {
                    all.iter()
                        .find(|(_, t)| self.types().base_type(t.ty) == ty)
                        .map(|(e, t)| (e.as_ref().map(|e| self.span(e)), t.location, t.ty))
                };
                let d = match (side(p), side(n)) {
                    (Some(first), Some(offender)) => self.explain_mismatch(d, first, offender),
                    _ => d,
                };
                return Err(d.into());
            }
        };
        for (i, (h, t)) in all.iter().enumerate() {
            if t.ty != ptype {
                let construct = if i == 0 { "CASE/ELSE" } else { "CASE/WHEN" };
                let steps = self.coercer().coerce_to_common_type(t, ptype, construct)?;
                if let Some(h) = h {
                    self.record_coercions(h, steps);
                }
            }
        }
        self.no_srf_since(srf_before, "CASE")?;
        let typmod = {
            let first = all[0].1.typmod;
            if all.iter().all(|(_, t)| t.ty == ptype && t.typmod == first) {
                first
            } else {
                -1
            }
        };
        Ok(Typed {
            ty: ptype,
            typmod,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }

    /// Refuses a set-returning call among the arguments of `construct`:
    /// `before` is [`Self::last_srf`] from before their analysis.
    fn no_srf_since(&self, before: Option<usize>, construct: &str) -> Result<()> {
        match self.last_srf {
            Some(location) if self.last_srf != before => Err(Diagnostic::new(
                "0A000",
                format!("set-returning functions are not allowed in {construct}"),
            )
            .hint("You might be able to move the set-returning function into a LATERAL FROM item.")
            .at(location)
            .into()),
            _ => Ok(()),
        }
    }

    /// `transformAExprIn` for a value list: the non-variable items share a
    /// common type and the test becomes `= ANY (array)`; anything else
    /// becomes a chain of comparisons.
    fn in_list(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        left: &'a Expr<'a>,
        items: &[&'a Expr<'a>],
        negated: bool,
        op_location: usize,
    ) -> Result<Typed> {
        let lt = self.expr(scope, left)?;
        let mut typed = Vec::with_capacity(items.len());
        for &i in items {
            typed.push(self.expr(scope, i)?);
        }
        let op = ObjectName {
            schema: None,
            name: if negated { "<>" } else { "=" }.to_owned(),
        };
        // Items containing a column reference are compared one by one.
        let mut nonvars = Vec::new();
        let mut vars = Vec::new();
        for (h, t) in items.iter().zip(&typed) {
            if self.contains_var(h) {
                vars.push((*h, t.clone()));
            } else {
                nonvars.push((*h, t.clone()));
            }
        }
        let mut remaining: Vec<(&'a Expr<'a>, Typed)> = Vec::new();
        remaining.extend(vars.iter().cloned());
        let mut array_done = false;
        if nonvars.len() > 1 {
            let mut all_types = vec![lt.ty];
            all_types.extend(nonvars.iter().map(|(_, t)| t.ty));
            let scalar = self.coercer().common_type(&all_types).ok().filter(|&s| {
                all_types.iter().all(|&t| {
                    self.coercer()
                        .can_coerce_type(&[t], &[s], CoercionContext::Implicit)
                })
            });
            let array = scalar
                .filter(|&s| !self.types().is_record(s))
                .and_then(|s| self.types().array_type(s).map(|a| (s, a)));
            if let Some((scalar, array)) = array {
                for (h, t) in &nonvars {
                    if t.ty != scalar {
                        let steps = self.coercer().coerce_to_common_type(t, scalar, "IN")?;
                        self.record_coercions(h, steps);
                    }
                }
                // make_scalar_array_op: the operator over (left, scalar).
                let elem_typed = Typed {
                    ty: scalar,
                    typmod: -1,
                    form: Form::Other,
                    location: op_location,
                    returns_set: false,
                };
                let resolved = self
                    .resolver
                    .make_op(&op, Some(&lt), &elem_typed, op_location)?;
                if !self.types().is(resolved.result.ty, Builtin::Bool) {
                    return Err(Diagnostic::new(
                        "42809",
                        "op ANY/ALL (array) requires operator to yield boolean",
                    )
                    .at(op_location)
                    .into());
                }
                let _ = array;
                self.analysis.operators.insert(handle, resolved.operator);
                self.record_coercions(left, resolved.left_coercions);
                array_done = true;
            } else {
                remaining = vars
                    .iter()
                    .cloned()
                    .chain(nonvars.iter().cloned())
                    .collect();
            }
        } else {
            remaining = vars
                .iter()
                .cloned()
                .chain(nonvars.iter().cloned())
                .collect();
        }
        for (h, t) in &remaining {
            let resolved = self.resolver.make_op(&op, Some(&lt), t, op_location)?;
            let (_, _) = self.coercer().coerce_to_boolean(&resolved.result, "IN")?;
            if !array_done {
                self.analysis.operators.insert(handle, resolved.operator);
            }
            self.record_coercions(h, resolved.right_coercions);
        }
        Ok(self.bool_result(lt.location))
    }

    /// COALESCE, GREATEST and LEAST: `select_common_type` over the
    /// arguments, then each coerced to it.
    fn common_type_call(
        &mut self,
        scope: &Scope,
        handle: &'a Expr<'a>,
        args: &[&'a Expr<'a>],
        construct: &str,
        location: usize,
    ) -> Result<Typed> {
        let _ = handle;
        let srf_before = self.last_srf;
        let mut typed = Vec::with_capacity(args.len());
        for &a in args {
            typed.push(self.expr(scope, a)?);
        }
        let types: Vec<TypeRef> = typed.iter().map(|t| t.ty).collect();
        let common = match self.coercer().common_type(&types) {
            Ok(t) => t,
            Err((p, n)) => {
                // The offending expression is the first whose base type is n.
                let offender = typed
                    .iter()
                    .find(|t| self.types().base_type(t.ty) == n)
                    .map_or(location, |t| t.location);
                let d = Diagnostic::new(
                    "42804",
                    format!(
                        "{construct} types {} and {} cannot be matched",
                        self.types().format(p),
                        self.types().format(n)
                    ),
                )
                .at(offender);
                let side = |ty: TypeRef| {
                    args.iter()
                        .zip(&typed)
                        .find(|(_, t)| self.types().base_type(t.ty) == ty)
                        .map(|(e, t)| (Some(self.span(e)), t.location, t.ty))
                };
                let d = match (side(p), side(n)) {
                    (Some(first), Some(offender)) => self.explain_mismatch(d, first, offender),
                    _ => d,
                };
                return Err(d.into());
            }
        };
        for (&a, t) in args.iter().zip(&typed) {
            if t.ty != common {
                let steps = self.coercer().coerce_to_common_type(t, common, construct)?;
                self.record_coercions(a, steps);
            }
        }
        // GREATEST and LEAST, which also come here, take such a call.
        if construct == "COALESCE" {
            self.no_srf_since(srf_before, construct)?;
        }
        // select_common_typmod: shared only when every argument has it.
        let typmod = {
            let first = typed.first().map_or(-1, |t| t.typmod);
            if typed.iter().all(|t| t.ty == common && t.typmod == first) {
                first
            } else {
                -1
            }
        };
        Ok(Typed {
            ty: common,
            typmod,
            form: Form::Other,
            location,
            returns_set: false,
        })
    }
}

/// One element of an indirection chain, from any of the AST forms that
/// hold one.
#[derive(Clone, Copy)]
enum IndirPart<'a> {
    Field(&'a pgtk_sql::ast::shared::expr::IndirectionField<'a>),
    Subscript(&'a BracketSubscript<'a>),
    Star,
}

/// The two operand handles of a fixed-spelling operator variant: `(left,
/// right)` for infix, `(None, operand)` for prefix; `None` for anything
/// else.
fn fixed_operands<'a>(node: &'a Expr<'a>) -> Option<(Option<&'a Expr<'a>>, &'a Expr<'a>)> {
    use Expr::*;
    match node {
        GeomCenter(a) | BitNot(a) | PathLength(a) | AtHashAtPrefix(a) | PointCount(a) | Abs(a)
        | BangEqMinusPrefix(a) | Sqrt(a) | Cbrt(a) | IsHorizontal(a) | IsVertical(a) => {
            Some((None, a))
        }
        TildeLeqTilde(a, b)
        | TildeGeqTilde(a, b)
        | TildeLtTilde(a, b)
        | TildeGtTilde(a, b)
        | RegexNotIMatch(a, b)
        | RegexIMatch(a, b)
        | RegexNotMatch(a, b)
        | GeomSame(a, b)
        | RegexMatch(a, b)
        | LikeOpINeg(a, b)
        | LikeOpI(a, b)
        | LikeOpNeg(a, b)
        | LikeOp(a, b)
        | RecordLte(a, b)
        | RecordGte(a, b)
        | RecordNeq(a, b)
        | RecordLt(a, b)
        | RecordGt(a, b)
        | RecordEq(a, b)
        | JsonPathText(a, b)
        | JsonPath(a, b)
        | JsonFieldText(a, b)
        | JsonField(a, b)
        | Parallel(a, b)
        | JsonAnyKey(a, b)
        | JsonAllKeys(a, b)
        | Intersect(a, b)
        | Perpendicular(a, b)
        | Horizontal(a, b)
        | Below(a, b)
        | Above(a, b)
        | JsonKey(a, b)
        | JsonContains(a, b)
        | JsonContainedBy(a, b)
        | TsMatch3(a, b)
        | TripleLt(a, b)
        | StrictlyBelow(a, b)
        | SubsetEq(a, b)
        | Distance(a, b)
        | TripleGt(a, b)
        | SupersetEq(a, b)
        | Adjacent(a, b)
        | StrictlyAbove(a, b)
        | NoExtendBelow(a, b)
        | NoExtendAbove(a, b)
        | TsMatch(a, b)
        | JsonPathExists(a, b)
        | Overlap(a, b)
        | NoExtendRight(a, b)
        | NoExtendLeft(a, b)
        | StrictlyLeft(a, b)
        | StrictlyRight(a, b)
        | TripleEq(a, b)
        | BangEqEq(a, b)
        | GeomClosest(a, b)
        | BangEq(a, b)
        | Neq(a, b)
        | Lte(a, b)
        | Gte(a, b)
        | Eq(a, b)
        | StartsWith(a, b)
        | JsonDeletePath(a, b)
        | Lt(a, b)
        | Gt(a, b)
        | Concat(a, b)
        | BitOr(a, b)
        | BitAnd(a, b)
        | BitXor(a, b)
        | Add(a, b)
        | Sub(a, b)
        | Mul(a, b)
        | Div(a, b)
        | Mod(a, b)
        | Pow(a, b)
        | AtTimeZone(a, b) => Some((Some(a), b)),
        _ => None,
    }
}

fn variant_name(node: &Expr) -> String {
    let full = format!("{node:?}");
    full.split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("")
        .to_owned()
}

fn span_range(span: Span) -> std::ops::Range<usize> {
    span.range()
}

/// A `Typed` for a `Var` that no node of the statement carries.
fn typed_var(var: &Var) -> Typed {
    Typed {
        ty: var.ty,
        typmod: var.typmod,
        form: Form::Var,
        location: NO_LOCATION,
        returns_set: false,
    }
}

/// The 1-based position of a `USING` column on one side of a join.
fn find_using_column(colnames: &[String], name: &str, side: &str) -> Result<usize> {
    let mut found: Option<usize> = None;
    for (i, c) in colnames.iter().enumerate() {
        if c == name {
            if found.is_some() {
                return Err(Diagnostic::new(
                    "42702",
                    format!("common column name \"{name}\" appears more than once in {side} table"),
                )
                .into());
            }
            found = Some(i + 1);
        }
    }
    found.ok_or_else(|| {
        Diagnostic::new(
            "42703",
            format!("column \"{name}\" specified in USING clause does not exist in {side} table"),
        )
        .into()
    })
}

/// The result columns a target list describes: the entries that are not
/// resjunk, in the terms a Describe message uses.
fn result_columns(target_list: &[TargetEntry]) -> Vec<ResultColumn> {
    target_list
        .iter()
        .filter(|t| !t.junk)
        .map(|t| ResultColumn {
            name: t.name.clone(),
            ty: t.ty,
            typmod: t.typmod,
            origin: t.origin,
        })
        .collect()
}

/// One identifier as the analyzer reads it: the source text of its token,
/// where the token starts, and the `UESCAPE` clause of a `U&"..."` name.
#[derive(Clone, Copy)]
struct Word<'a> {
    /// The source text of the identifier token.
    raw: &'a str,
    /// The offset where the token starts.
    start: usize,
    /// The `UESCAPE` clause of a `U&"..."` name, if it has one.
    uescape: Option<&'a UescapeSuffix<'a>>,
}

/// A type category in words, with its article: `a numeric type`.
fn category_name(category: TypeCategory) -> String {
    match category {
        TypeCategory::Array => "an array type",
        TypeCategory::Boolean => "a boolean type",
        TypeCategory::Composite => "a composite type",
        TypeCategory::DateTime => "a date/time type",
        TypeCategory::Enum => "an enum type",
        TypeCategory::Geometric => "a geometric type",
        TypeCategory::Network => "a network address type",
        TypeCategory::Numeric => "a numeric type",
        TypeCategory::Pseudo => "a pseudo-type",
        TypeCategory::Range => "a range type",
        TypeCategory::String => "a string type",
        TypeCategory::Timespan => "a timespan type",
        TypeCategory::BitString => "a bit-string type",
        _ => "a type of its own category",
    }
    .to_owned()
}
