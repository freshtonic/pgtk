// Finds one AST node of a given type inside a parsed `Statement` or `Expr`.
//
// pgtk-sql-grammar declares only `Statement` and `Expr` as parse entry points (and the document
// framing island), so a test that checks one node type parses the statement or expression that
// holds it and takes the first node of that type, in source order. `parse_node::<T>` stands in for
// the `T::parse` that the grammar no longer generates.
//
// A type that a test finds must be in the `dispatch` list of `NodeFinder` below. A type missing
// from the list fails the test with a message that says so.

/// The entry point that a node type is parsed through.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Wrapper {
    Statement,
    Expr,
}

/// The node types that parse as part of an expression. Every other type parses as part of a
/// statement.
const EXPR_WRAPPED: &[&str] = &[
    "AExpr",
    "ColId",
    "ColLabel",
    "BareColLabel",
    "Ident",
    "WindowRefNameIdent",
    "FuncCall",
    "Typename",
];

/// The entry point that `T` parses through.
pub fn wrapper_of<T: ?Sized>() -> Wrapper {
    let name = short_type_name::<T>();
    if EXPR_WRAPPED.contains(&name) {
        Wrapper::Expr
    } else {
        Wrapper::Statement
    }
}

/// The name of `T` without its module path and generic arguments.
fn short_type_name<T: ?Sized>() -> &'static str {
    let full = std::any::type_name::<T>();
    let base = full.split('<').next().unwrap_or(full);
    base.rsplit("::").next().unwrap_or(base)
}

/// A node found inside a parse. It keeps the parse alive, so the node stays valid.
pub struct Found<'input, T> {
    _parsed: Box<dyn Keep + 'input>,
    node: *const T,
}

trait Keep {}
impl<X> Keep for X {}

impl<T> Found<'_, T> {
    /// The node.
    pub fn ast(&self) -> &T {
        // SAFETY: the node lives in the arena of `_parsed`, which `self` owns and which is boxed,
        // so it neither moves nor drops while `self` lives.
        unsafe { &*self.node }
    }
}

/// Declares `NodeFinder`. The argument is the types that PostgreSQL 14 does not have, because the
/// `dispatch` list takes no `#[cfg]`.
macro_rules! node_finder {
    ($($since_pg15:tt)*) => {
        #[derive(recursa::TotalVisitor)]
        #[total_visitor(
            dispatch = [
                pgtk_sql::ast::ddl::table::PartitionOfBody<'a>,
                pgtk_sql::ast::shared::expr::InlineWindowSpec<'a>,
                pgtk_sql::ast::Statement<'a>,
                pgtk_sql::ast::shared::expr::Expr<'a>,
                pgtk_sql::ast::dml::values::Subquery<'a>,
                pgtk_sql::ast::ddl::table::CreatePartitionedTableStmt<'a>,
                pgtk_sql::ast::ddl::table::CreatePartitionOfStmt<'a>,
                pgtk_sql::ast::ddl::rule::RuleQuery<'a>,
                pgtk_sql::ast::tcl::transaction::AbortStmt,
                pgtk_sql::ast::ddl::aggregate::AlterAggregateStmt<'a>,
                pgtk_sql::ast::ddl::collation::AlterCollationStmt<'a>,
                pgtk_sql::ast::ddl::conversion::AlterConversionStmt<'a>,
                pgtk_sql::ast::utility::grant::AlterDefaultPrivilegesStmt<'a>,
                pgtk_sql::ast::ddl::domain::AlterDomainStmt<'a>,
                pgtk_sql::ast::ddl::extension::AlterExtensionStmt<'a>,
                pgtk_sql::ast::ddl::foreign::AlterForeignStmt<'a>,
                pgtk_sql::ast::ddl::function::AlterFunctionStmt<'a>,
                pgtk_sql::ast::ddl::role::AlterGroupStmt<'a>,
                pgtk_sql::ast::ddl::language::AlterLanguageStmt<'a>,
                pgtk_sql::ast::ddl::large_object::AlterLargeObjectStmt<'a>,
                pgtk_sql::ast::ddl::operator::AlterOperatorFamilyStmt<'a>,
                pgtk_sql::ast::ddl::operator::AlterOperatorStmt<'a>,
                pgtk_sql::ast::ddl::procedure::AlterProcedureStmt<'a>,
                pgtk_sql::ast::ddl::publication::AlterPublicationStmt<'a>,
                pgtk_sql::ast::ddl::function::AlterRoutineStmt<'a>,
                pgtk_sql::ast::ddl::rule::AlterRuleStmt<'a>,
                pgtk_sql::ast::ddl::schema::AlterSchemaStmt<'a>,
                pgtk_sql::ast::ddl::foreign::AlterServerStmt<'a>,
                pgtk_sql::ast::ddl::statistics::AlterStatisticsStmt<'a>,
                pgtk_sql::ast::ddl::subscription::AlterSubscriptionStmt<'a>,
                pgtk_sql::ast::session::alter_system::AlterSystemStmt<'a>,
                pgtk_sql::ast::ddl::table::AlterTableStmt<'a>,
                pgtk_sql::ast::ddl::tablespace::AlterTablespaceStmt<'a>,
                pgtk_sql::ast::ddl::text_search::AlterTextSearchStmt<'a>,
                pgtk_sql::ast::ddl::trigger::AlterTriggerStmt<'a>,
                pgtk_sql::ast::ddl::r#type::AlterTypeStmt<'a>,
                pgtk_sql::ast::utility::analyze::AnalyzeStmt<'a>,
                pgtk_sql::tokens::BareColLabel<'a>,
                pgtk_sql::ast::tcl::transaction::BeginStmt<'a>,
                pgtk_sql::ast::ddl::procedure::CallStmt<'a>,
                pgtk_sql::ast::shared::expr::CastType<'a>,
                pgtk_sql::ast::cursor::fetch::CloseStmt<'a>,
                pgtk_sql::ast::utility::cluster::ClusterStmt<'a>,
                pgtk_sql::tokens::ColId<'a>,
                pgtk_sql::tokens::ColLabel<'a>,
                pgtk_sql::ast::utility::comment::CommentStmt<'a>,
                pgtk_sql::ast::tcl::transaction::CommitStmt<'a>,
                pgtk_sql::ast::utility::copy::CopyStmt<'a>,
                pgtk_sql::ast::ddl::access_method::CreateAccessMethodStmt<'a>,
                pgtk_sql::ast::ddl::aggregate::CreateAggregateStmt<'a>,
                pgtk_sql::ast::ddl::cast::CreateCastStmt<'a>,
                pgtk_sql::ast::ddl::collation::CreateCollationStmt<'a>,
                pgtk_sql::ast::ddl::trigger::CreateConstraintTriggerStmt<'a>,
                pgtk_sql::ast::ddl::conversion::CreateConversionStmt<'a>,
                pgtk_sql::ast::ddl::database::CreateDatabaseStmt<'a>,
                pgtk_sql::ast::ddl::domain::CreateDomainStmt<'a>,
                pgtk_sql::ast::ddl::trigger::CreateEventTriggerStmt<'a>,
                pgtk_sql::ast::ddl::extension::CreateExtensionStmt<'a>,
                pgtk_sql::ast::ddl::foreign::CreateForeignStmt<'a>,
                pgtk_sql::ast::ddl::function::CreateFunctionStmt<'a>,
                pgtk_sql::ast::ddl::role::CreateGroupStmt<'a>,
                pgtk_sql::ast::ddl::index::CreateIndexStmt<'a>,
                pgtk_sql::ast::ddl::language::CreateLanguageStmt<'a>,
                pgtk_sql::ast::ddl::materialized_view::CreateMaterializedViewStmt<'a>,
                pgtk_sql::ast::ddl::operator::CreateOperatorClassStmt<'a>,
                pgtk_sql::ast::ddl::operator::CreateOperatorFamilyStmt<'a>,
                pgtk_sql::ast::ddl::operator::CreateOperatorStmt<'a>,
                pgtk_sql::ast::ddl::policy::CreatePolicyStmt<'a>,
                pgtk_sql::ast::ddl::procedure::CreateProcedureStmt<'a>,
                pgtk_sql::ast::ddl::publication::CreatePublicationStmt<'a>,
                pgtk_sql::ast::ddl::role::CreateRoleStmt<'a>,
                pgtk_sql::ast::ddl::rule::CreateRuleStmt<'a>,
                pgtk_sql::ast::ddl::schema::CreateSchemaStmt<'a>,
                pgtk_sql::ast::ddl::sequence::CreateSequenceStmt<'a>,
                pgtk_sql::ast::ddl::foreign::CreateServerStmt<'a>,
                pgtk_sql::ast::ddl::statistics::CreateStatisticsStmt<'a>,
                pgtk_sql::ast::ddl::subscription::CreateSubscriptionStmt<'a>,
                pgtk_sql::ast::ddl::table::CreateTableStmt<'a>,
                pgtk_sql::ast::ddl::tablespace::CreateTablespaceStmt<'a>,
                pgtk_sql::ast::ddl::text_search::CreateTextSearchStmt<'a>,
                pgtk_sql::ast::ddl::transform::CreateTransformStmt<'a>,
                pgtk_sql::ast::ddl::trigger::CreateTriggerStmt<'a>,
                pgtk_sql::ast::ddl::r#type::CreateTypeStmt<'a>,
                pgtk_sql::ast::ddl::role::CreateUserStmt<'a>,
                pgtk_sql::ast::ddl::view::CreateViewStmt<'a>,
                pgtk_sql::ast::tcl::prepared::DeallocateStmt<'a>,
                pgtk_sql::ast::cursor::declare::DeclareStmt<'a>,
                pgtk_sql::ast::ddl::role::DefArg<'a>,
                pgtk_sql::ast::dml::delete::DeleteStmt<'a>,
                pgtk_sql::ast::session::discard::DiscardStmt,
                pgtk_sql::ast::ddl::aggregate::DropAggregateStmt<'a>,
                pgtk_sql::ast::ddl::cast::DropCastStmt<'a>,
                pgtk_sql::ast::ddl::database::DropDatabaseStmt<'a>,
                pgtk_sql::ast::ddl::trigger::DropEventTriggerStmt<'a>,
                pgtk_sql::ast::ddl::foreign::DropForeignStmt<'a>,
                pgtk_sql::ast::ddl::function::DropFunctionStmt<'a>,
                pgtk_sql::ast::ddl::role::DropGroupStmt<'a>,
                pgtk_sql::ast::ddl::index::DropIndexStmt<'a>,
                pgtk_sql::ast::ddl::language::DropLanguageStmt<'a>,
                pgtk_sql::ast::ddl::operator::DropOperatorClassStmt<'a>,
                pgtk_sql::ast::ddl::operator::DropOperatorFamilyStmt<'a>,
                pgtk_sql::ast::ddl::operator::DropOperatorStmt<'a>,
                pgtk_sql::ast::utility::ownership::DropOwnedStmt<'a>,
                pgtk_sql::ast::ddl::policy::DropPolicyStmt<'a>,
                pgtk_sql::ast::ddl::procedure::DropProcedureStmt<'a>,
                pgtk_sql::ast::ddl::role::DropRoleStmt<'a>,
                pgtk_sql::ast::ddl::schema::DropSchemaStmt<'a>,
                pgtk_sql::ast::ddl::subscription::DropSubscriptionStmt<'a>,
                pgtk_sql::ast::ddl::table::DropTableStmt<'a>,
                pgtk_sql::ast::ddl::tablespace::DropTablespaceStmt<'a>,
                pgtk_sql::ast::ddl::text_search::DropTextSearchStmt<'a>,
                pgtk_sql::ast::ddl::transform::DropTransformStmt<'a>,
                pgtk_sql::ast::ddl::trigger::DropTriggerStmt<'a>,
                pgtk_sql::ast::ddl::r#type::DropTypeStmt<'a>,
                pgtk_sql::ast::ddl::view::DropViewStmt<'a>,
                pgtk_sql::ast::tcl::transaction::EndStmt,
                pgtk_sql::ast::tcl::prepared::ExecuteStmt<'a>,
                pgtk_sql::ast::utility::explain::ExplainStmt<'a>,
                pgtk_sql::ast::cursor::fetch::FetchStmt<'a>,
                pgtk_sql::ast::utility::grant::GrantStmt<'a>,
                pgtk_sql::tokens::literal::Ident<'a>,
                pgtk_sql::ast::ddl::foreign::ImportForeignSchemaStmt<'a>,
                pgtk_sql::ast::dml::insert::InsertStmt<'a>,
                pgtk_sql::ast::session::notify::ListenStmt<'a>,
                pgtk_sql::ast::utility::lock::LockStmt<'a>,
                pgtk_sql::ast::cursor::fetch::MoveStmt<'a>,
                pgtk_sql::tokens::NonReservedWord<'a>,
                pgtk_sql::tokens::type_function_name<'a>,
                pgtk_sql::ast::session::notify::NotifyStmt<'a>,
                pgtk_sql::ast::tcl::prepared::PrepareStmt<'a>,
                pgtk_sql::ast::dml::values::QueryBody<'a>,
                pgtk_sql::ast::utility::ownership::ReassignStmt<'a>,
                pgtk_sql::ast::utility::refresh::RefreshStmt<'a>,
                pgtk_sql::ast::utility::reindex::ReindexStmt<'a>,
                pgtk_sql::ast::shared::names::RelationExpr<'a>,
                pgtk_sql::ast::tcl::savepoint::ReleaseStmt<'a>,
                pgtk_sql::ast::session::set_reset::ResetStmt<'a>,
                pgtk_sql::ast::utility::grant::RevokeStmt<'a>,
                pgtk_sql::ast::tcl::transaction::RollbackStmt<'a>,
                pgtk_sql::ast::tcl::savepoint::SavepointStmt<'a>,
                pgtk_sql::ast::utility::comment::SecurityLabelStmt<'a>,
                pgtk_sql::ast::dml::values::SelectClause<'a>,
                pgtk_sql::ast::dml::select::SelectItem<'a>,
                pgtk_sql::ast::dml::select::SelectStmt<'a>,
                pgtk_sql::ast::tcl::transaction::SetConstraintsStmt<'a>,
                pgtk_sql::ast::session::set_reset::ShowStmt<'a>,
                pgtk_sql::ast::tcl::transaction::StartTransactionStmt<'a>,
                pgtk_sql::ast::dml::values::TableStmt<'a>,
                pgtk_sql::ast::utility::truncate::TruncateStmt<'a>,
                pgtk_sql::ast::shared::expr::TypeName<'a>,
                pgtk_sql::ast::dml::update::UpdateStmt<'a>,
                pgtk_sql::ast::utility::vacuum::VacuumStmt<'a>,
                pgtk_sql::ast::session::set_reset::VariableSetStmt<'a>,
                pgtk_sql::ast::dml::select::WindowClause<'a>,
                pgtk_sql::ast::shared::expr::WindowFrameClause<'a>,
                pgtk_sql::tokens::literal::WindowRefNameIdent<'a>,
                pgtk_sql::ast::shared::with_clause::WithStatement<'a>,
                $($since_pg15)*
            ],
            error = std::convert::Infallible,
            event = pgtk_sql::__RecursaVisitEvent,
        )]
        struct NodeFinder {
            target: &'static str,
            found: Option<*const ()>,
        }
    };
}

#[cfg(feature = "since-pg15")]
node_finder! { pgtk_sql::ast::dml::merge::MergeStmt<'a>, }
#[cfg(not(feature = "since-pg15"))]
node_finder! {}

impl<N> recursa::Visitor<N> for NodeFinder {
    type Error = std::convert::Infallible;

    fn enter(
        &mut self,
        node: &N,
    ) -> std::ops::ControlFlow<recursa::VisitBreak<std::convert::Infallible>> {
        if self.found.is_none() && short_type_name::<N>() == self.target {
            self.found = Some(std::ptr::from_ref(node).cast());
            return std::ops::ControlFlow::Break(recursa::VisitBreak::Finished);
        }
        std::ops::ControlFlow::Continue(())
    }
}

/// The first node of type `T` in `root`, in source order, if there is one.
fn find<T, R: recursa::Visit>(root: &R) -> Option<*const T>
where
    NodeFinder: recursa::TotalVisitor<R::Events, Error = std::convert::Infallible>,
{
    let mut finder = NodeFinder {
        target: short_type_name::<T>(),
        found: None,
    };
    let _ = root.visit(&mut finder);
    finder.found.map(<*const ()>::cast)
}

/// Parses the statement or expression at `input` and returns its first node of type `T`, or
/// `None` when the parse holds none.
pub fn try_parse_node<'input, T>(
    input: &mut pgtk_sql::Input<'input>,
) -> Result<Option<Found<'input, T>>, recursa::ParseError> {
    try_parse_node_via(wrapper_of::<T>(), input)
}

/// Parses the `wrapper` at `input` and returns its first node of type `T`, or `None` when the
/// parse holds none.
pub fn try_parse_node_via<'input, T>(
    wrapper: Wrapper,
    input: &mut pgtk_sql::Input<'input>,
) -> Result<Option<Found<'input, T>>, recursa::ParseError> {
    match wrapper {
        Wrapper::Statement => {
            let parsed = Box::new(pgtk_sql::ast::Statement::parse(input)?);
            Ok(find::<T, _>(parsed.ast()).map(|node| Found {
                _parsed: parsed,
                node,
            }))
        }
        Wrapper::Expr => {
            let parsed = Box::new(pgtk_sql::ast::shared::expr::Expr::parse(input)?);
            Ok(find::<T, _>(parsed.ast()).map(|node| Found {
                _parsed: parsed,
                node,
            }))
        }
    }
}

/// Parses the statement or expression at `input` and returns its first node of type `T`.
///
/// # Panics
///
/// When the parse succeeds but holds no `T`: either the input has none, or `T` is missing from
/// the dispatch list of `NodeFinder`.
pub fn parse_node<'input, T>(
    input: &mut pgtk_sql::Input<'input>,
) -> Result<Found<'input, T>, recursa::ParseError> {
    try_parse_node(input).map(|found| {
        found.unwrap_or_else(|| {
            panic!(
                "no {} in the parse; if the parse holds one, add the type to the dispatch list \
                 of node_finder.rs",
                std::any::type_name::<T>()
            )
        })
    })
}
