//! `rowsecurity.c`, and the part of `fireRIRrules` that finds each table a
//! statement reads: which row-level security policies apply, and the two
//! errors that the rewriter raises for them.
//!
//! Analysis records each query level as a [`QueryNode`] while it goes. The
//! rewriter's walk needs no more of a query than its range table, its WITH
//! queries and its sublinks. A view and a policy are text in the Catalog, and
//! each becomes a `QueryNode` of its own when the walk gets to it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use pgtk_catalog::{Catalog, Handle, Policy, PolicyCommand, Relation, RelationKind, Role};

use crate::analyzer::Analyzer;
use crate::diagnostic::{Diagnostic, Explanation, Result};
use crate::relation::FIRST_NORMAL_OID;

/// The command of a data-modifying statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DmlEvent {
    Insert,
    Update,
    Delete,
    #[cfg_attr(not(feature = "since-pg15"), allow(dead_code))]
    Merge,
}

/// The part of a query that a sublink is in, in the order `query_tree_walker`
/// visits the parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SublinkPlace {
    /// The target list, which holds the GROUP BY and the ORDER BY too.
    Targets,
    OnConflict,
    MergeAction,
    Returning,
    Join,
    Where,
    Having,
    Offset,
    Limit,
    WindowFrame,
    /// A function or a VALUES list of the range table.
    RangeTable,
}

/// One query level, as the rewriter's walk sees it.
#[derive(Clone, Debug, Default)]
pub(crate) struct QueryNode {
    entries: Vec<Entry>,
    ctes: Vec<QueryNode>,
    sublinks: Vec<(SublinkPlace, QueryNode)>,
    target: Option<Target>,
    returning: bool,
    /// An unconditional INSTEAD rule takes the place of the statement.
    replaced: bool,
}

/// A range table entry that the walk visits.
#[derive(Clone, Debug)]
struct Entry {
    /// The 1-based range table index, or 0 for an entry that no locking
    /// clause gets to.
    rt_index: usize,
    kind: EntryKind,
}

#[derive(Clone, Debug)]
enum EntryKind {
    Relation {
        relation: Handle<Relation>,
        /// A locking clause applies, so `requiredPerms` has `ACL_UPDATE`.
        locked: bool,
        /// Byte offset of the reference.
        location: usize,
    },
    Subquery(Box<QueryNode>),
}

/// The target of a data-modifying statement.
#[derive(Clone, Debug)]
struct Target {
    rt_index: usize,
    /// The entries for OLD and NEW, which are the target too.
    aliases: Vec<usize>,
    event: DmlEvent,
    location: usize,
    /// The relation that is written: the target, or the base relation of the
    /// automatically updatable views in `views`.
    relation: Handle<Relation>,
    views: Vec<Handle<Relation>>,
    /// `requiredPerms` has `ACL_SELECT`.
    reads: bool,
    conflict: Option<Conflict>,
}

/// The action of ON CONFLICT, other than DO NOTHING.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Conflict {
    Update,
    /// DO SELECT, with a locking clause or without.
    #[cfg_attr(not(feature = "since-pg19"), allow(dead_code))]
    Select {
        locks: bool,
    },
}

/// The query levels that Analysis is in, the current one last.
#[derive(Debug)]
pub(crate) struct QueryStack(RefCell<Vec<QueryNode>>);

impl Default for QueryStack {
    fn default() -> Self {
        Self(RefCell::new(vec![QueryNode::default()]))
    }
}

impl QueryStack {
    fn current<T>(&self, f: impl FnOnce(&mut QueryNode) -> T) -> T {
        f(self.0.borrow_mut().last_mut().expect("a query level"))
    }

    /// Start a level below the current one.
    pub fn enter(&self) {
        self.0.borrow_mut().push(QueryNode::default());
    }

    /// End the current level. A level that was analysed is a sublink of the
    /// level above, until [`Self::sublink_is_entry`] or
    /// [`Self::sublink_is_cte`] says what else it is.
    pub fn leave(&self, place: SublinkPlace, analysed: bool) {
        let node = self.0.borrow_mut().pop().expect("a query level");
        if analysed {
            self.current(|query| query.sublinks.push((place, node)));
        }
    }

    /// The last sublink is a subquery in the range table.
    pub fn sublink_is_entry(&self, rt_index: usize) {
        self.current(|query| {
            if let Some((_, node)) = query.sublinks.pop() {
                query.entries.push(Entry {
                    rt_index,
                    kind: EntryKind::Subquery(Box::new(node)),
                });
            }
        });
    }

    /// The last sublink is a WITH query.
    pub fn sublink_is_cte(&self) {
        self.current(|query| {
            if let Some((_, node)) = query.sublinks.pop() {
                query.ctes.push(node);
            }
        });
    }

    /// A relation joins the range table.
    pub fn relation(&self, rt_index: usize, relation: Handle<Relation>, location: usize) {
        self.current(|query| {
            query.entries.push(Entry {
                rt_index,
                kind: EntryKind::Relation {
                    relation,
                    locked: false,
                    location,
                },
            });
        });
    }

    /// The last relation is the `excluded` pseudo-relation, which has the
    /// relkind of a composite type.
    pub fn relation_is_excluded(&self) {
        self.current(|query| query.entries.pop());
    }

    /// The last relation is the target of a data-modifying statement.
    pub fn relation_is_target(&self, event: DmlEvent) {
        self.current(|query| {
            if let Some(Entry {
                rt_index,
                kind:
                    EntryKind::Relation {
                        relation, location, ..
                    },
            }) = query.entries.last()
            {
                query.target = Some(Target {
                    rt_index: *rt_index,
                    aliases: Vec::new(),
                    event,
                    location: *location,
                    relation: *relation,
                    views: Vec::new(),
                    reads: false,
                    conflict: None,
                });
            }
        });
    }

    fn target(&self, f: impl FnOnce(&mut Target)) {
        self.current(|query| {
            if let Some(target) = &mut query.target {
                f(target);
            }
        });
    }

    /// One more entry of the range table is the target: OLD or NEW.
    pub fn target_alias(&self, rt_index: usize) {
        self.target(|target| target.aliases.push(rt_index));
    }

    /// `markRTEForSelectPriv`: the statement reads a range table entry.
    pub fn reads(&self, levelsup: usize, rt_index: usize) {
        let mut levels = self.0.borrow_mut();
        let level = levels
            .len()
            .checked_sub(levelsup + 1)
            .and_then(|i| levels.get_mut(i));
        if let Some(target) = level.and_then(|query| query.target.as_mut())
            && (target.rt_index == rt_index || target.aliases.contains(&rt_index))
        {
            target.reads = true;
        }
    }

    /// The statement needs the right to read its target.
    pub fn reads_target(&self) {
        self.target(|target| target.reads = true);
    }

    pub fn on_conflict(&self, conflict: Conflict) {
        self.target(|target| target.conflict = Some(conflict));
    }

    /// `rewriteTargetView`: the base relation takes the place of the view.
    pub fn target_is_view_of(&self, base: Handle<Relation>) {
        self.target(|target| {
            let view = std::mem::replace(&mut target.relation, base);
            target.views.push(view);
        });
    }

    pub fn has_returning(&self) {
        self.current(|query| query.returning = true);
    }

    pub fn is_replaced(&self) {
        self.current(|query| query.replaced = true);
    }

    /// A locking clause on one entry, or on each.
    pub fn lock(&self, rt_index: Option<usize>) {
        self.current(|query| query.lock(rt_index));
    }

    /// The outermost level.
    pub fn root(&self) -> QueryNode {
        self.0.borrow().first().cloned().unwrap_or_default()
    }
}

impl QueryNode {
    /// `transformLockingClause` and `markQueryForLocking`, which push the
    /// clause down into each subquery.
    fn lock(&mut self, rt_index: Option<usize>) {
        for entry in &mut self.entries {
            if entry.rt_index == 0 || rt_index.is_some_and(|only| only != entry.rt_index) {
                continue;
            }
            match &mut entry.kind {
                EntryKind::Relation { locked, .. } => *locked = true,
                EntryKind::Subquery(query) => query.lock(None),
            }
        }
    }

    /// The sublinks, in the order of `query_tree_walker`.
    fn ordered_sublinks(&self) -> Vec<&QueryNode> {
        let mut sublinks: Vec<_> = self.sublinks.iter().collect();
        sublinks.sort_by_key(|(place, _)| *place);
        sublinks.into_iter().map(|(_, query)| query).collect()
    }
}

/// The sublinks of the two expressions of a policy.
struct PolicyTree {
    using: Vec<QueryNode>,
    with_check: Vec<QueryNode>,
}

/// The rewriter's walk over one statement.
struct Walk<'a, 'c> {
    analyzer: &'a Analyzer<'c>,
    /// The role that runs the statement.
    role: Handle<Role>,
    /// `activeRIRs`: the views and the tables with policies that the walk is
    /// inside.
    active: Vec<Handle<Relation>>,
    views: HashMap<Handle<Relation>, Option<Rc<QueryNode>>>,
    policies: HashMap<(Handle<Relation>, usize), Rc<PolicyTree>>,
}

/// One table that the walk checks: `get_row_security_policies` for a range
/// table entry.
struct Table<'q> {
    relation: Handle<Relation>,
    /// `checkAsUser`. `None` is the role that runs the statement.
    user: Option<Handle<Role>>,
    /// The target, when the table is one, and if the query has RETURNING.
    target: Option<(&'q Target, bool)>,
    locked: bool,
    location: usize,
}

/// Raise the error that the rewriter raises for the row-level security of a
/// table that the statement reads or writes, directly or through a view or a
/// policy.
///
/// The Catalog can lack what this needs: the role of the session, the owner
/// of a relation, or the text of a view. The check then raises nothing.
pub(crate) fn check(analyzer: &Analyzer<'_>, query: &QueryNode) -> Result<()> {
    let Some(role) = analyzer.settings().role else {
        return Ok(());
    };
    let mut catalog_relations = analyzer.catalog().relations();
    if !catalog_relations.any(|(_, relation)| has_row_security(relation)) {
        return Ok(());
    }
    Walk {
        analyzer,
        role,
        active: Vec::new(),
        views: HashMap::new(),
        policies: HashMap::new(),
    }
    .query(query, None, None)
}

/// PostgreSQL never applies row-level security to a relation of its own.
fn has_row_security(relation: &Relation) -> bool {
    relation.row_security
        && relation.oid.0 >= FIRST_NORMAL_OID
        && matches!(
            relation.kind,
            RelationKind::Table | RelationKind::PartitionedTable
        )
}

impl<'c> Walk<'_, 'c> {
    fn catalog(&self) -> &'c Catalog {
        self.analyzer.catalog()
    }

    /// `fireRIRrules`. `user` is the role whose rights apply to the relations
    /// of the query. `within` is the location of the reference in the
    /// statement that led here, when the query is not in the statement's own
    /// text.
    fn query(
        &mut self,
        query: &QueryNode,
        user: Option<Handle<Role>>,
        within: Option<usize>,
    ) -> Result<()> {
        if query.replaced {
            return Ok(());
        }
        let mut tables: Vec<Table<'_>> = Vec::new();
        for entry in &query.entries {
            match &entry.kind {
                EntryKind::Subquery(sub) => self.query(sub, user, within)?,
                EntryKind::Relation {
                    relation,
                    locked,
                    location,
                } => {
                    let target = query
                        .target
                        .as_ref()
                        .filter(|target| target.rt_index == entry.rt_index);
                    // Nothing refers to a view whose base relation took its
                    // place.
                    if target.is_some_and(|target| !target.views.is_empty()) {
                        continue;
                    }
                    tables.push(Table {
                        relation: *relation,
                        user,
                        target: target.map(|target| (target, query.returning)),
                        locked: *locked,
                        location: within.unwrap_or(*location),
                    });
                    self.view(tables.last().expect("a table"))?;
                }
            }
        }
        if let Some(target) = &query.target
            && let Some(view) = target.views.last()
        {
            tables.push(Table {
                relation: target.relation,
                user: self.view_user(*view),
                target: Some((target, query.returning)),
                locked: false,
                location: within.unwrap_or(target.location),
            });
            self.view(tables.last().expect("a table"))?;
        }
        for cte in &query.ctes {
            self.query(cte, user, within)?;
        }
        for sublink in query.ordered_sublinks() {
            self.query(sublink, user, within)?;
        }
        if let Some(target) = &query.target
            && target.event != DmlEvent::Insert
        {
            // rewriteTargetView adds the WHERE clause of the view.
            for view in &target.views {
                let Some(tree) = self.view_tree(*view) else {
                    continue;
                };
                let user = self.view_user(*view);
                let within = within.unwrap_or(target.location);
                for (place, sublink) in &tree.sublinks {
                    if *place == SublinkPlace::Where {
                        self.query(sublink, user, Some(within))?;
                    }
                }
            }
        }
        for table in &tables {
            self.table(table)?;
        }
        Ok(())
    }

    /// The `checkAsUser` of the relations of a view.
    fn view_user(&self, view: Handle<Relation>) -> Option<Handle<Role>> {
        let view = &self.catalog()[view];
        if view.security_invoker {
            None
        } else {
            view.owner
        }
    }

    /// The query of a view, or `None` when it cannot be analysed.
    fn view_tree(&mut self, view: Handle<Relation>) -> Option<Rc<QueryNode>> {
        let (analyzer, catalog) = (self.analyzer, self.catalog());
        self.views
            .entry(view)
            .or_insert_with(|| {
                let relation = &catalog[view];
                // Without an owner, the rights that apply are not known.
                if relation.owner.is_none() && !relation.security_invoker {
                    return None;
                }
                let text = relation.view_definition.as_deref()?;
                analyzer.definition_query(text).map(Rc::new)
            })
            .clone()
    }

    /// `ApplyRetrieveRule`: walk the query of a view. Any other relation has
    /// none.
    fn view(&mut self, table: &Table<'_>) -> Result<()> {
        let relation = &self.catalog()[table.relation];
        // PostgreSQL's own views read no table with policies. An INSERT into
        // a view with a trigger does not read the view.
        if relation.kind != RelationKind::View
            || relation.oid.0 < FIRST_NORMAL_OID
            || table
                .target
                .is_some_and(|(target, _)| target.event == DmlEvent::Insert)
        {
            return Ok(());
        }
        let Some(mut tree) = self.view_tree(table.relation) else {
            return Ok(());
        };
        if self.active.contains(&table.relation) {
            return Err(self.recursion(table, "rules", "this view leads back to itself"));
        }
        if table.locked {
            Rc::make_mut(&mut tree).lock(None);
        }
        self.active.push(table.relation);
        self.query(&tree, self.view_user(table.relation), Some(table.location))?;
        self.active.pop();
        Ok(())
    }

    /// `check_enable_rls` and `get_row_security_policies`, then the walk of
    /// the policies that apply.
    fn table(&mut self, table: &Table<'_>) -> Result<()> {
        let catalog = self.catalog();
        let relation = &catalog[table.relation];
        let Some(owner) = relation.owner.filter(|_| has_row_security(relation)) else {
            return Ok(());
        };
        let user = table.user.unwrap_or(self.role);
        if catalog[user].bypasses_row_security() {
            return Ok(());
        }
        let is_owner = catalog.has_privileges_of(user, owner);
        if is_owner && !relation.force_row_security {
            return Ok(());
        }
        if !self.analyzer.settings().row_security {
            return Err(self.affected(table, user, is_owner));
        }

        let used = self.used_policies(table, user);
        let trees: Vec<(Rc<PolicyTree>, bool)> = used
            .iter()
            .map(|(index, with_check)| (self.policy_tree(table.relation, *index), *with_check))
            .collect();
        // `hassublinks` is for the policy and not for one expression of it.
        if trees
            .iter()
            .all(|(tree, _)| tree.using.is_empty() && tree.with_check.is_empty())
        {
            return Ok(());
        }
        if self.active.contains(&table.relation) {
            return Err(self.recursion(
                table,
                "policy",
                "a row-level security policy leads back to this table",
            ));
        }
        self.active.push(table.relation);
        for (tree, with_check) in &trees {
            let sublinks = if *with_check {
                &tree.with_check
            } else {
                &tree.using
            };
            for sublink in sublinks {
                self.query(sublink, table.user, Some(table.location))?;
            }
        }
        self.active.pop();
        Ok(())
    }

    /// The policies that `get_row_security_policies` uses: the position of
    /// each, and if it uses the WITH CHECK expression and not USING. The
    /// security quals come first.
    fn used_policies(&self, table: &Table<'_>, user: Handle<Role>) -> Vec<(usize, bool)> {
        use PolicyCommand::{Delete, Insert, Select, Update};
        let mut used = Used {
            catalog: self.catalog(),
            policies: &self.catalog()[table.relation].policies,
            user,
            list: Vec::new(),
        };
        let Some((target, returning)) = table.target else {
            if table.locked {
                used.security_quals(Update);
            }
            used.security_quals(Select);
            return used.list;
        };
        let reads = target.reads;
        match target.event {
            DmlEvent::Insert => {
                used.checks(Insert, false);
                if reads {
                    used.checks(Select, true);
                }
                match target.conflict {
                    None | Some(Conflict::Select { locks: false }) => {}
                    Some(Conflict::Update) => {
                        used.checks(Update, true);
                        used.checks(Update, false);
                    }
                    Some(Conflict::Select { locks: true }) => used.checks(Update, true),
                }
            }
            DmlEvent::Update => {
                used.security_quals(Update);
                if reads {
                    used.security_quals(Select);
                }
                used.checks(Update, false);
            }
            DmlEvent::Delete => {
                used.security_quals(Delete);
                if reads {
                    used.security_quals(Select);
                }
            }
            DmlEvent::Merge => {
                if reads {
                    used.security_quals(Select);
                }
                used.checks(Update, true);
                used.checks(Update, false);
                used.checks(Delete, true);
                used.checks(Insert, false);
                if reads && returning {
                    used.checks(Select, true);
                }
            }
        }
        used.list
    }

    /// The sublinks of a policy. A policy that cannot be analysed has none.
    fn policy_tree(&mut self, relation: Handle<Relation>, index: usize) -> Rc<PolicyTree> {
        let (analyzer, catalog) = (self.analyzer, self.catalog());
        self.policies
            .entry((relation, index))
            .or_insert_with(|| {
                let policy = &catalog[relation].policies[index];
                let name = catalog.qualified_name_of_relation(relation);
                let sublinks = |expression: Option<&String>| -> Vec<QueryNode> {
                    expression
                        .and_then(|expression| {
                            analyzer.definition_query(&format!(
                                "SELECT 1 FROM ONLY {}.{} WHERE ({expression})",
                                quoted(name.schema.as_str()),
                                quoted(name.name.as_str()),
                            ))
                        })
                        .map(|query| query.ordered_sublinks().into_iter().cloned().collect())
                        .unwrap_or_default()
                };
                Rc::new(PolicyTree {
                    using: sublinks(policy.using.as_ref()),
                    with_check: sublinks(policy.with_check.as_ref()),
                })
            })
            .clone()
    }

    /// The error for a relation that is already in `activeRIRs`.
    fn recursion(&self, table: &Table<'_>, what: &str, why: &str) -> crate::AnalyzeError {
        let name = &self.catalog()[table.relation].name;
        let mut chain: Vec<String> = self
            .active
            .iter()
            .skip_while(|relation| **relation != table.relation)
            .map(|relation| format!("`{}`", self.catalog()[*relation].name))
            .collect();
        chain.push(format!("`{name}`"));
        Diagnostic::new(
            "42P17",
            format!("infinite recursion detected in {what} for relation \"{name}\""),
        )
        .label_name_at(table.location, self.label(table, why))
        .explained(Explanation {
            notes: vec![format!(
                "PostgreSQL reads these relations in turn: {}",
                chain.join(", then ")
            )],
            ..Explanation::default()
        })
        .into()
    }

    /// The error of `check_enable_rls` when `row_security` is off.
    fn affected(
        &self,
        table: &Table<'_>,
        user: Handle<Role>,
        is_owner: bool,
    ) -> crate::AnalyzeError {
        let catalog = self.catalog();
        let name = &catalog[table.relation].name;
        let mut diagnostic = Diagnostic::new(
            "42501",
            format!("query would be affected by row-level security policy for table \"{name}\""),
        )
        .label_name_at(
            table.location,
            self.label(table, "row-level security applies to this table"),
        )
        .explained(Explanation {
            notes: vec![format!(
                "`row_security` is off, and the role `{}` does not bypass row-level security",
                catalog[user].name
            )],
            ..Explanation::default()
        });
        if is_owner {
            diagnostic = diagnostic.hint(
                "To disable the policy for the table's owner, use ALTER TABLE NO FORCE ROW LEVEL SECURITY.",
            );
        }
        diagnostic.into()
    }

    /// The label on the reference in the statement: `why` when it names the
    /// table itself, and the name of the table when a view or a policy is
    /// between them.
    fn label(&self, table: &Table<'_>, why: &str) -> String {
        if self
            .active
            .first()
            .is_none_or(|first| *first == table.relation)
        {
            why.to_owned()
        } else {
            format!(
                "PostgreSQL reads `{}` to read this relation",
                self.catalog()[table.relation].name
            )
        }
    }
}

/// The policies that apply to one table for one role, as
/// `get_row_security_policies` collects them.
struct Used<'c> {
    catalog: &'c Catalog,
    policies: &'c [Policy],
    user: Handle<Role>,
    list: Vec<(usize, bool)>,
}

impl Used<'_> {
    /// `get_policies_for_relation`, with the policies that have no expression
    /// left out: the permissive ones, then the restrictive ones.
    fn matching(&self, command: PolicyCommand, with_check: bool) -> [Vec<(usize, bool)>; 2] {
        let of_kind = |permissive: bool| {
            self.policies
                .iter()
                .enumerate()
                .filter(|(_, policy)| {
                    policy.permissive == permissive
                        && (policy.command == PolicyCommand::All || policy.command == command)
                        // check_role_for_policy
                        && policy.roles.as_ref().is_none_or(|roles| {
                            roles
                                .iter()
                                .any(|role| self.catalog.has_privileges_of(self.user, *role))
                        })
                })
                .filter_map(|(index, policy)| {
                    if with_check && policy.with_check.is_some() {
                        Some((index, true))
                    } else {
                        policy.using.as_ref().map(|_| (index, false))
                    }
                })
                .collect::<Vec<_>>()
        };
        // The relation cache builds its list of policies from the last name
        // to the first. PostgreSQL sorts only the restrictive ones.
        let mut permissive = of_kind(true);
        permissive.reverse();
        [permissive, of_kind(false)]
    }

    /// `add_security_quals`. No restrictive policy counts without a
    /// permissive one.
    fn security_quals(&mut self, command: PolicyCommand) {
        let [permissive, restrictive] = self.matching(command, false);
        if !permissive.is_empty() {
            self.list.extend(restrictive);
            self.list.extend(permissive);
        }
    }

    /// `add_with_check_options`.
    fn checks(&mut self, command: PolicyCommand, force_using: bool) {
        let [permissive, restrictive] = self.matching(command, !force_using);
        if !permissive.is_empty() {
            self.list.extend(permissive);
            self.list.extend(restrictive);
        }
    }
}

/// A name as a quoted identifier.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
