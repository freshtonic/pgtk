//! The assembly policy: the loader turns query rows into a catalog here.
//!
//! The policy is section 10 of `docs/spec.md`. The steps are:
//!
//! 1. Read every query into a typed row.
//! 2. Keep every schema. Keep an extension when its schema is loaded.
//! 3. Compute the set of types to keep, to a fixpoint.
//! 4. Compute the set of relations to keep.
//! 5. Give each kept entity a handle, in OID order.
//! 6. Build every entity. A cycle closes through a handle that step 5
//!    computed, so nothing needs a patch afterwards.
//! 7. Push everything into the builder, in handle order, and finish.
//!
//! An entity that the loader cannot keep produces a
//! [`Diagnostic`](crate::Diagnostic). Only a value that makes a query wrong
//! stops the load.

use std::collections::HashMap;

use crate::builder::CatalogBuilder;
use crate::cast::{Cast, CastContext, CastMethod};
use crate::catalog::{Catalog, Metadata, ServerVersion};
use crate::collation::{Collation, CollationProvider, Encoding};
use crate::constraint::{Constraint, ConstraintKind};
use crate::diagnostic::{Diagnostic, EntityKind, SkipReason};
use crate::error::LoadError;
use crate::extension::Extension;
use crate::function::{
    AggregateDetail, AggregateKind, ArgMode, Argument, Function, FunctionKind, Volatility,
};
use crate::handle::Handle;
use crate::loader::node_tree;
use crate::loader::parse::Cells;
use crate::loader::queries::QueryId;
use crate::loader::{Loaded, Rows};
use crate::name::Name;
use crate::oid::Oid;
use crate::operator::{BtreeStrategy, Operator, OperatorKind};
use crate::operator_class::OperatorClass;
use crate::parameter::{Parameter, ParameterKind};
use crate::policy::{Policy, PolicyCommand};
use crate::relation::{Column, Generated, Identity, PrimaryKey, Relation, RelationKind};
use crate::role::Role;
use crate::rule::{FiresWhen, Rule, RuleEvent};
use crate::schema::Schema;
use crate::trigger::Trigger;
use crate::types::{
    BtreeOperators, CompositeDetail, DomainDetail, Field, PseudoType, RangeDetail, Type,
    TypeCategory, TypeKind,
};
use crate::typmod::Typmod;

// ---------------------------------------------------------------------------
// Raw rows
// ---------------------------------------------------------------------------

/// One row of [`QueryId::Schemas`].
#[derive(Debug, Clone)]
struct SchemaRow {
    /// The OID of the schema.
    oid: Oid,
    /// The name of the schema.
    name: Name,
    /// True for the temporary schema of this session.
    is_temporary: bool,
}

/// One row of [`QueryId::Extensions`].
#[derive(Debug, Clone)]
struct ExtensionRow {
    /// The OID of the extension.
    oid: Oid,
    /// The name of the extension.
    name: Name,
    /// The installed version.
    version: String,
    /// The OID of the schema that holds the extension.
    namespace: Oid,
}

/// One row of [`QueryId::ExtensionMembers`].
#[derive(Debug, Clone)]
struct MemberRow {
    /// The catalog that holds the member object.
    class: MemberClass,
    /// The OID of the member object.
    oid: Oid,
    /// The OID of the extension that owns it.
    extension: Oid,
}

/// The catalog that holds one member of an extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum MemberClass {
    /// A row of `pg_type`.
    Type,
    /// A row of `pg_class`.
    Class,
    /// A row of `pg_proc`.
    Proc,
    /// A row of `pg_operator`.
    Operator,
    /// A row of `pg_cast`.
    Cast,
    /// A row of `pg_namespace`.
    Namespace,
    /// A row of `pg_collation`.
    Collation,
    /// A row of `pg_opclass`.
    OperatorClass,
    /// A catalog that this model does not hold.
    Other,
}

impl MemberClass {
    /// Read the `class_label` of a member row.
    fn from_label(label: &str) -> Self {
        match label {
            "type" => MemberClass::Type,
            "class" => MemberClass::Class,
            "proc" => MemberClass::Proc,
            "operator" => MemberClass::Operator,
            "cast" => MemberClass::Cast,
            "namespace" => MemberClass::Namespace,
            "collation" => MemberClass::Collation,
            "opclass" => MemberClass::OperatorClass,
            _ => MemberClass::Other,
        }
    }
}

/// One row of [`QueryId::Types`].
#[derive(Debug, Clone)]
struct TypeRow {
    /// The OID of the type.
    oid: Oid,
    /// The name of the type.
    name: Name,
    /// The OID of the schema that holds the type.
    namespace: Oid,
    /// The `typtype` letter.
    typtype: char,
    /// The `typcategory` letter.
    category: char,
    /// True when the type is preferred in its category.
    is_preferred: bool,
    /// True when the type takes a collation.
    collatable: bool,
    /// The OID of the array of this type, or 0.
    typarray: Oid,
    /// The OID of the element type, or 0.
    typelem: Oid,
    /// True when the type is a true array.
    is_array: bool,
    /// The OID of the class that backs a composite, or 0.
    typrelid: Oid,
    /// The `relkind` of that class.
    relkind: Option<char>,
    /// The OID of the base type of a domain, or 0.
    typbasetype: Oid,
    /// The type modifier that a domain applies.
    typtypmod: i32,
    /// True when a domain declares `NOT NULL`.
    typnotnull: bool,
    /// The OID of the subtype of a range.
    rngsubtype: Option<Oid>,
    /// The OID of the multirange of a range.
    rngmultitypid: Option<Oid>,
    /// The OID of the range that a multirange holds.
    multirange_of: Option<Oid>,
    /// The number of `CHECK` constraints on a domain.
    check_count: u32,
    /// The OID of the collation of the type, or 0.
    typcollation: Oid,
}

/// One row of [`QueryId::Attributes`].
#[derive(Debug, Clone)]
struct AttributeRow {
    /// The OID of the relation or of the composite class.
    relid: Oid,
    /// The attribute position, which starts at 1.
    num: i16,
    /// The name of the attribute.
    name: Name,
    /// The OID of the type of the attribute.
    typid: Oid,
    /// The type modifier.
    typmod: i32,
    /// True when the attribute declares `NOT NULL`.
    not_null: bool,
    /// True when the attribute has a default.
    has_default: bool,
    /// The `attgenerated` letter, when the attribute is a generated column.
    generated: Option<char>,
    /// The `attidentity` letter, when the attribute is an identity column.
    identity: Option<char>,
    /// The OID of the collation of the attribute, or 0.
    collation: Oid,
}

/// One row of [`QueryId::Relations`].
#[derive(Debug, Clone)]
struct RelationRow {
    /// The OID of the relation.
    oid: Oid,
    /// The name of the relation.
    name: Name,
    /// The OID of the schema that holds the relation.
    namespace: Oid,
    /// The `relkind` letter.
    relkind: char,
    /// The OID of the row type.
    reltype: Oid,
    /// The OID of the composite type of a typed table, or 0.
    reloftype: Oid,
    /// The SQL text of the query of a view.
    viewdef: Option<String>,
    /// The OID of the owner.
    owner: Oid,
    /// True when the table enables row-level security.
    row_security: bool,
    /// True when row-level security applies to the owner too.
    force_row_security: bool,
    /// True for a view with the option `security_invoker`.
    security_invoker: bool,
}

/// One row of [`QueryId::Functions`].
#[derive(Debug, Clone)]
struct FunctionRow {
    /// The OID of the function.
    oid: Oid,
    /// The name of the function.
    name: Name,
    /// The OID of the schema that holds the function.
    namespace: Oid,
    /// The `prokind` letter.
    prokind: char,
    /// The OID of the variadic element type, or 0.
    variadic: Oid,
    /// The number of arguments that have a default.
    default_count: u16,
    /// The OID of the return type.
    rettype: Oid,
    /// True when the function returns a set.
    retset: bool,
    /// True when the function is strict.
    strict: bool,
    /// The `provolatile` letter.
    volatile: char,
    /// The text of `proargdefaults`, when an argument has a default.
    defaults: Option<String>,
}

/// One row of [`QueryId::FunctionArguments`].
#[derive(Debug, Clone)]
struct ArgumentRow {
    /// The OID of the function.
    function: Oid,
    /// The OID of the type of the argument.
    typid: Oid,
    /// The mode letter. `None` means an IN argument.
    mode: Option<char>,
    /// The name of the argument, when it has one.
    name: Option<Name>,
}

/// One row of [`QueryId::Aggregates`].
#[derive(Debug, Clone)]
struct AggregateRow {
    /// The `aggkind` letter.
    kind: char,
    /// The number of direct arguments.
    direct_args: u16,
}

/// One row of [`QueryId::Operators`].
#[derive(Debug, Clone)]
struct OperatorRow {
    /// The OID of the operator.
    oid: Oid,
    /// The symbol of the operator.
    name: Name,
    /// The OID of the schema that holds the operator.
    namespace: Oid,
    /// The `oprkind` letter.
    oprkind: char,
    /// The OID of the left operand type, or 0.
    left: Oid,
    /// The OID of the right operand type.
    right: Oid,
    /// The OID of the result type.
    result: Oid,
    /// The OID of the function that implements the operator, or 0.
    code: Oid,
    /// The OID of the commutator, or 0.
    commutator: Oid,
    /// The OID of the negator, or 0.
    negator: Oid,
    /// The btree strategies of the operator.
    btree_strategies: Vec<BtreeStrategy>,
}

/// One row of [`QueryId::Casts`].
#[derive(Debug, Clone)]
struct CastRow {
    /// The OID of the cast.
    oid: Oid,
    /// The OID of the source type.
    source: Oid,
    /// The OID of the target type.
    target: Oid,
    /// The OID of the cast function, or 0.
    func: Oid,
    /// The `castcontext` letter.
    context: char,
    /// The `castmethod` letter.
    method: char,
}

// ---------------------------------------------------------------------------
// Reading the rows
// ---------------------------------------------------------------------------

/// The rows of one query, or [`LoadError::MissingRows`].
fn rows_of(rows: &HashMap<QueryId, Rows>, query: QueryId) -> Result<&Rows, LoadError> {
    rows.get(&query).ok_or(LoadError::MissingRows { query })
}

/// Read every row of one query with a function that reads one row.
fn read<T, F>(rows: &Rows, query: QueryId, mut one: F) -> Result<Vec<T>, LoadError>
where
    F: FnMut(Cells<'_>) -> Result<T, LoadError>,
{
    rows.iter()
        .enumerate()
        .map(|(index, cells)| one(Cells::new(query, index, cells)))
        .collect()
}

/// The first column of every row of a query.
fn first_column(rows: &HashMap<QueryId, Rows>, query: QueryId) -> Result<Vec<Name>, LoadError> {
    read(rows_of(rows, query)?, query, |row| row.name(0))
}

/// Read [`QueryId::Schemas`].
fn schema_rows(rows: &Rows) -> Result<Vec<SchemaRow>, LoadError> {
    read(rows, QueryId::Schemas, |row| {
        Ok(SchemaRow {
            oid: row.oid(0)?,
            name: row.name(1)?,
            is_temporary: row.bool(2)?,
        })
    })
}

/// Read [`QueryId::Extensions`].
fn extension_rows(rows: &Rows) -> Result<Vec<ExtensionRow>, LoadError> {
    read(rows, QueryId::Extensions, |row| {
        Ok(ExtensionRow {
            oid: row.oid(0)?,
            name: row.name(1)?,
            version: row.text(2)?.to_owned(),
            namespace: row.oid(3)?,
        })
    })
}

/// Read [`QueryId::ExtensionMembers`].
fn member_rows(rows: &Rows) -> Result<Vec<MemberRow>, LoadError> {
    read(rows, QueryId::ExtensionMembers, |row| {
        Ok(MemberRow {
            class: MemberClass::from_label(row.text(0)?),
            oid: row.oid(1)?,
            extension: row.oid(2)?,
        })
    })
}

/// Read [`QueryId::Types`].
fn type_rows(rows: &Rows) -> Result<Vec<TypeRow>, LoadError> {
    read(rows, QueryId::Types, |row| {
        Ok(TypeRow {
            oid: row.oid(0)?,
            name: row.name(1)?,
            namespace: row.oid(2)?,
            typtype: row.char(3)?,
            category: row.char(4)?,
            is_preferred: row.bool(5)?,
            collatable: row.bool(6)?,
            typarray: row.oid(7)?,
            typelem: row.oid(8)?,
            is_array: row.bool(9)?,
            typrelid: row.oid(10)?,
            relkind: row.opt_char(11)?,
            typbasetype: row.oid(12)?,
            typtypmod: row.i32(13)?,
            typnotnull: row.bool(14)?,
            rngsubtype: row.opt_oid(15)?,
            rngmultitypid: row.opt_oid(16)?,
            multirange_of: row.opt_oid(17)?,
            check_count: row.u32(18)?,
            typcollation: row.oid(19)?,
        })
    })
}

/// Read [`QueryId::EnumLabels`] into the labels of each enum type.
///
/// The query gives the labels in `enumsortorder`, so the order of the rows
/// is the order of the labels.
fn enum_labels(rows: &Rows) -> Result<HashMap<Oid, Vec<Name>>, LoadError> {
    let mut labels: HashMap<Oid, Vec<Name>> = HashMap::new();
    for (index, cells) in rows.iter().enumerate() {
        let row = Cells::new(QueryId::EnumLabels, index, cells);
        labels.entry(row.oid(0)?).or_default().push(row.name(2)?);
    }
    Ok(labels)
}

/// Read [`QueryId::Relations`].
fn relation_rows(rows: &Rows) -> Result<Vec<RelationRow>, LoadError> {
    read(rows, QueryId::Relations, |row| {
        Ok(RelationRow {
            oid: row.oid(0)?,
            name: row.name(1)?,
            namespace: row.oid(2)?,
            relkind: row.char(3)?,
            reltype: row.oid(4)?,
            reloftype: row.oid(5)?,
            viewdef: row.opt_text(6)?.map(str::to_owned),
            owner: row.oid(7)?,
            row_security: row.bool(8)?,
            force_row_security: row.bool(9)?,
            security_invoker: row.bool(10)?,
        })
    })
}

/// Read [`QueryId::Attributes`] into the attributes of each class.
///
/// The query gives the attributes in `attnum`, so the order of the rows is
/// the order of the attributes.
fn attribute_rows(rows: &Rows) -> Result<HashMap<Oid, Vec<AttributeRow>>, LoadError> {
    let mut attributes: HashMap<Oid, Vec<AttributeRow>> = HashMap::new();
    for (index, cells) in rows.iter().enumerate() {
        let row = Cells::new(QueryId::Attributes, index, cells);
        let attribute = AttributeRow {
            relid: row.oid(0)?,
            num: row.i16(1)?,
            name: row.name(2)?,
            typid: row.oid(3)?,
            typmod: row.i32(4)?,
            not_null: row.bool(5)?,
            has_default: row.bool(6)?,
            generated: row.opt_char(7)?,
            identity: row.opt_char(8)?,
            collation: row.oid(9)?,
        };
        attributes
            .entry(attribute.relid)
            .or_default()
            .push(attribute);
    }
    Ok(attributes)
}

/// Read [`QueryId::Functions`].
fn function_rows(rows: &Rows) -> Result<Vec<FunctionRow>, LoadError> {
    read(rows, QueryId::Functions, |row| {
        Ok(FunctionRow {
            oid: row.oid(0)?,
            name: row.name(1)?,
            namespace: row.oid(2)?,
            prokind: row.char(3)?,
            variadic: row.oid(4)?,
            default_count: row.u16(5)?,
            rettype: row.oid(6)?,
            retset: row.bool(7)?,
            strict: row.bool(8)?,
            volatile: row.char(9)?,
            defaults: row.opt_text(10)?.map(str::to_owned),
        })
    })
}

/// Read [`QueryId::FunctionArguments`] into the arguments of each function.
///
/// The query gives the arguments in argument order, so the order of the rows
/// is the order of the arguments.
fn argument_rows(rows: &Rows) -> Result<HashMap<Oid, Vec<ArgumentRow>>, LoadError> {
    let mut arguments: HashMap<Oid, Vec<ArgumentRow>> = HashMap::new();
    for (index, cells) in rows.iter().enumerate() {
        let row = Cells::new(QueryId::FunctionArguments, index, cells);
        let argument = ArgumentRow {
            function: row.oid(0)?,
            typid: row.oid(2)?,
            mode: row.opt_char(3)?,
            name: row.opt_name(4)?,
        };
        arguments
            .entry(argument.function)
            .or_default()
            .push(argument);
    }
    Ok(arguments)
}

/// Read [`QueryId::Aggregates`] into the detail of each aggregate.
fn aggregate_rows(rows: &Rows) -> Result<HashMap<Oid, AggregateRow>, LoadError> {
    let mut aggregates = HashMap::new();
    for (index, cells) in rows.iter().enumerate() {
        let row = Cells::new(QueryId::Aggregates, index, cells);
        let oid = row.oid(0)?;
        aggregates.insert(
            oid,
            AggregateRow {
                kind: row.char(1)?,
                direct_args: row.u16(2)?,
            },
        );
    }
    Ok(aggregates)
}

/// Read [`QueryId::Operators`].
fn operator_rows(rows: &Rows) -> Result<Vec<OperatorRow>, LoadError> {
    read(rows, QueryId::Operators, |row| {
        Ok(OperatorRow {
            oid: row.oid(0)?,
            name: row.name(1)?,
            namespace: row.oid(2)?,
            oprkind: row.char(3)?,
            left: row.oid(4)?,
            right: row.oid(5)?,
            result: row.oid(6)?,
            code: row.oid(7)?,
            commutator: row.oid(8)?,
            negator: row.oid(9)?,
            btree_strategies: {
                let digits = row.text(10)?;
                digits
                    .chars()
                    .map(btree_strategy)
                    .collect::<Option<_>>()
                    .ok_or_else(|| row.fail(10, digits))?
            },
        })
    })
}

/// Read [`QueryId::Casts`].
fn cast_rows(rows: &Rows) -> Result<Vec<CastRow>, LoadError> {
    read(rows, QueryId::Casts, |row| {
        Ok(CastRow {
            oid: row.oid(0)?,
            source: row.oid(1)?,
            target: row.oid(2)?,
            func: row.oid(3)?,
            context: row.char(4)?,
            method: row.char(5)?,
        })
    })
}

/// One row of [`QueryId::DefaultOperatorClasses`].
#[derive(Debug, Clone)]
struct OperatorClassRow {
    /// The OID of the operator class.
    oid: Oid,
    /// The name of the operator class.
    name: Name,
    /// The name of the access method: `btree` or `hash`.
    method: String,
    /// The OID of the input type of the class.
    intype: Oid,
    /// The strategy number of the operator.
    strategy: i16,
    /// The OID of the operator.
    operator: Oid,
}

/// Read [`QueryId::DefaultOperatorClasses`].
fn operator_class_rows(rows: &Rows) -> Result<Vec<OperatorClassRow>, LoadError> {
    read(rows, QueryId::DefaultOperatorClasses, |row| {
        Ok(OperatorClassRow {
            oid: row.oid(0)?,
            name: row.name(1)?,
            method: row.text(2)?.to_owned(),
            intype: row.oid(3)?,
            strategy: row.i16(4)?,
            operator: row.oid(5)?,
        })
    })
}

/// Read [`QueryId::PrimaryKeys`] into the key of each relation.
///
/// The rows of one key are in key order after the sort.
fn primary_key_rows(rows: &Rows) -> Result<HashMap<Oid, PrimaryKey>, LoadError> {
    let mut cells: Vec<(Oid, bool, i32, i16)> = read(rows, QueryId::PrimaryKeys, |row| {
        Ok((row.oid(0)?, row.bool(1)?, row.i32(2)?, row.i16(3)?))
    })?;
    cells.sort_by_key(|(relid, _, n, _)| (*relid, *n));

    let mut keys: HashMap<Oid, PrimaryKey> = HashMap::new();
    for (relid, deferrable, _, attnum) in cells {
        keys.entry(relid)
            .or_insert_with(|| PrimaryKey {
                columns: Vec::new(),
                deferrable,
            })
            .columns
            .push(attnum);
    }
    Ok(keys)
}

/// One row of [`QueryId::Rules`].
#[derive(Debug, Clone)]
struct RuleRow {
    /// The OID of the rule.
    oid: Oid,
    /// The OID of the relation.
    relid: Oid,
    /// The name of the rule.
    name: Name,
    /// The `ev_type` digit.
    event: char,
    /// True for a `DO INSTEAD` rule.
    instead: bool,
    /// True when the rule has no condition.
    unconditional: bool,
    /// The `ev_enabled` letter.
    enabled: char,
    /// The SQL text of the rule.
    definition: String,
}

/// Read [`QueryId::Rules`].
fn rule_rows(rows: &Rows) -> Result<Vec<RuleRow>, LoadError> {
    read(rows, QueryId::Rules, |row| {
        Ok(RuleRow {
            oid: row.oid(0)?,
            relid: row.oid(1)?,
            name: row.name(2)?,
            event: row.char(3)?,
            instead: row.bool(4)?,
            unconditional: row.bool(5)?,
            enabled: row.char(6)?,
            definition: row.text(7)?.to_owned(),
        })
    })
}

/// One row of [`QueryId::Triggers`].
#[derive(Debug, Clone)]
struct TriggerRow {
    /// The OID of the trigger.
    oid: Oid,
    /// The OID of the relation.
    relid: Oid,
    /// The name of the trigger.
    name: Name,
    /// The `tgtype` bit mask.
    tgtype: i16,
    /// The `tgenabled` letter.
    enabled: char,
}

/// Read [`QueryId::Triggers`].
fn trigger_rows(rows: &Rows) -> Result<Vec<TriggerRow>, LoadError> {
    read(rows, QueryId::Triggers, |row| {
        Ok(TriggerRow {
            oid: row.oid(0)?,
            relid: row.oid(1)?,
            name: row.name(2)?,
            tgtype: row.i16(3)?,
            enabled: row.char(4)?,
        })
    })
}

/// One row of [`QueryId::Policies`].
#[derive(Debug, Clone)]
struct PolicyRow {
    /// The OID of the policy.
    oid: Oid,
    /// The OID of the relation.
    relid: Oid,
    /// The name of the policy.
    name: Name,
    /// The `polcmd` letter.
    command: char,
    /// True for a `PERMISSIVE` policy.
    permissive: bool,
    /// The OIDs of the roles. The OID 0 is `PUBLIC`.
    roles: Vec<Oid>,
    /// The SQL text of the `USING` expression.
    using: Option<String>,
    /// The SQL text of the `WITH CHECK` expression.
    with_check: Option<String>,
}

/// Read [`QueryId::Policies`].
fn policy_rows(rows: &Rows) -> Result<Vec<PolicyRow>, LoadError> {
    read(rows, QueryId::Policies, |row| {
        Ok(PolicyRow {
            oid: row.oid(0)?,
            relid: row.oid(1)?,
            name: row.name(2)?,
            command: row.char(3)?,
            permissive: row.bool(4)?,
            roles: {
                let list = row.text(5)?;
                list.split(',')
                    .map(|oid| oid.parse().map(Oid))
                    .collect::<Result<_, _>>()
                    .map_err(|_| row.fail(5, list))?
            },
            using: row.opt_text(6)?.map(str::to_owned),
            with_check: row.opt_text(7)?.map(str::to_owned),
        })
    })
}

/// One row of [`QueryId::Roles`].
#[derive(Debug, Clone)]
struct RoleRow {
    /// The OID of the role.
    oid: Oid,
    /// The name of the role.
    name: Name,
    /// True for a superuser.
    superuser: bool,
    /// True when the role has the attribute `BYPASSRLS`.
    bypass_rls: bool,
}

/// Read [`QueryId::Roles`].
fn role_rows(rows: &Rows) -> Result<Vec<RoleRow>, LoadError> {
    read(rows, QueryId::Roles, |row| {
        Ok(RoleRow {
            oid: row.oid(0)?,
            name: row.name(1)?,
            superuser: row.bool(2)?,
            bypass_rls: row.bool(3)?,
        })
    })
}

/// Read [`QueryId::RoleMemberships`]: the member, then the role.
fn membership_rows(rows: &Rows) -> Result<Vec<(Oid, Oid)>, LoadError> {
    read(rows, QueryId::RoleMemberships, |row| {
        Ok((row.oid(0)?, row.oid(1)?))
    })
}

/// One row of [`QueryId::Collations`].
#[derive(Debug, Clone)]
struct CollationRow {
    /// The OID of the collation.
    oid: Oid,
    /// The name of the collation.
    name: Name,
    /// The OID of the schema that holds the collation.
    namespace: Oid,
    /// The `collprovider` letter.
    provider: char,
    /// True for a deterministic collation.
    deterministic: bool,
    /// The encoding number, or -1.
    encoding: i32,
}

/// Read [`QueryId::Collations`].
fn collation_rows(rows: &Rows) -> Result<Vec<CollationRow>, LoadError> {
    read(rows, QueryId::Collations, |row| {
        Ok(CollationRow {
            oid: row.oid(0)?,
            name: row.name(1)?,
            namespace: row.oid(2)?,
            provider: row.char(3)?,
            deterministic: row.bool(4)?,
            encoding: row.i32(5)?,
        })
    })
}

/// The provider of a collation, from its letter.
fn collation_provider(letter: char) -> Option<CollationProvider> {
    match letter {
        'd' => Some(CollationProvider::Default),
        'c' => Some(CollationProvider::Libc),
        'i' => Some(CollationProvider::Icu),
        'b' => Some(CollationProvider::Builtin),
        _ => None,
    }
}

/// Read the one row of [`QueryId::Database`]: the name and the encoding of
/// the database, and the moment of the load by the server's clock.
fn database_row(rows: &HashMap<QueryId, Rows>) -> Result<(Name, Encoding, u64), LoadError> {
    let query = QueryId::Database;
    let rows = rows_of(rows, query)?;
    let empty: Vec<Option<String>> = Vec::new();
    let row = Cells::new(query, 0, rows.first().unwrap_or(&empty));
    let encoding = Encoding {
        id: row.i32(1)?,
        name: row.text(2)?.to_owned(),
    };
    Ok((row.name(0)?, encoding, row.u64(3)?))
}

/// One row of [`QueryId::Constraints`]: one column of one constraint.
#[derive(Debug, Clone)]
struct ConstraintRow {
    /// The OID of the constraint.
    oid: Oid,
    /// The OID of the relation.
    relid: Oid,
    /// The name of the constraint.
    name: Name,
    /// The `contype` letter.
    contype: char,
    /// True when the constraint is deferrable.
    deferrable: bool,
    /// The position of the column in `conkey`, when there is a column.
    n: Option<i32>,
    /// The attribute number of the column, when there is a column.
    attnum: Option<i16>,
    /// True when the constraint is enforced.
    enforced: bool,
    /// True when the constraint has `WITHOUT OVERLAPS` or `PERIOD`.
    period: bool,
}

/// Read [`QueryId::Constraints`].
fn constraint_rows(rows: &Rows) -> Result<Vec<ConstraintRow>, LoadError> {
    read(rows, QueryId::Constraints, |row| {
        Ok(ConstraintRow {
            oid: row.oid(0)?,
            relid: row.oid(1)?,
            name: row.name(2)?,
            contype: row.char(3)?,
            deferrable: row.bool(4)?,
            n: row.opt_text(5)?.map(|_| row.i32(5)).transpose()?,
            attnum: row.opt_text(6)?.map(|_| row.i16(6)).transpose()?,
            enforced: row.bool(7)?,
            period: row.bool(8)?,
        })
    })
}

/// The kind of a constraint, from its letter.
fn constraint_kind(letter: char) -> Option<ConstraintKind> {
    match letter {
        'p' => Some(ConstraintKind::PrimaryKey),
        'u' => Some(ConstraintKind::Unique),
        'c' => Some(ConstraintKind::Check),
        'f' => Some(ConstraintKind::ForeignKey),
        'x' => Some(ConstraintKind::Exclusion),
        't' => Some(ConstraintKind::ConstraintTrigger),
        'n' => Some(ConstraintKind::NotNull),
        _ => None,
    }
}

/// The constraints of each relation, in name order.
///
/// A constraint with a kind that the loader does not know goes, with a note.
/// The columns of a constraint stay as the server gave them, because a
/// consumer finds a constraint by its name.
fn constraints_by_relation(
    rows: &[ConstraintRow],
    diagnostics: &mut Vec<Diagnostic>,
) -> HashMap<Oid, Vec<Constraint>> {
    let mut rows: Vec<&ConstraintRow> = rows.iter().collect();
    rows.sort_by_key(|row| (row.oid, row.n));

    let mut constraints: HashMap<Oid, Vec<Constraint>> = HashMap::new();
    for group in rows.chunk_by(|a, b| a.oid == b.oid) {
        let first = group[0];
        let Some(kind) = constraint_kind(first.contype) else {
            diagnostics.push(unparsable(
                EntityKind::Constraint,
                first.oid,
                "contype",
                first.contype,
            ));
            continue;
        };
        constraints
            .entry(first.relid)
            .or_default()
            .push(Constraint {
                name: first.name.clone(),
                kind,
                deferrable: first.deferrable,
                enforced: first.enforced,
                period: first.period,
                columns: group.iter().filter_map(|row| row.attnum).collect(),
            });
    }
    for group in constraints.values_mut() {
        group.sort_by(|a, b| a.name.as_str().as_bytes().cmp(b.name.as_str().as_bytes()));
    }
    constraints
}

/// One row of [`QueryId::OperatorClasses`].
#[derive(Debug, Clone)]
struct ClassRow {
    /// The OID of the operator class.
    oid: Oid,
    /// The name of the operator class.
    name: Name,
    /// The OID of the schema that holds the class.
    namespace: Oid,
    /// The name of the access method.
    method: Name,
    /// The OID of the input type.
    intype: Oid,
    /// True when the class is the default for its input type.
    is_default: bool,
}

/// Read [`QueryId::OperatorClasses`].
fn class_rows(rows: &Rows) -> Result<Vec<ClassRow>, LoadError> {
    read(rows, QueryId::OperatorClasses, |row| {
        Ok(ClassRow {
            oid: row.oid(0)?,
            name: row.name(1)?,
            namespace: row.oid(2)?,
            method: row.name(3)?,
            intype: row.oid(4)?,
            is_default: row.bool(5)?,
        })
    })
}

/// Read [`QueryId::Parameters`] into a name and a `vartype` for each row.
fn parameter_rows(rows: &Rows) -> Result<Vec<(String, String)>, LoadError> {
    read(rows, QueryId::Parameters, |row| {
        Ok((row.text(0)?.to_owned(), row.text(1)?.to_owned()))
    })
}

/// When a rule or a trigger fires, from its letter.
fn fires_when(letter: char) -> Option<FiresWhen> {
    match letter {
        'O' => Some(FiresWhen::Origin),
        'R' => Some(FiresWhen::Replica),
        'A' => Some(FiresWhen::Always),
        'D' => Some(FiresWhen::Disabled),
        _ => None,
    }
}

/// The rules of each relation, in name order.
///
/// A rule goes, with a note, when the loader cannot read its event or its
/// firing letter. A rule of a relation that the catalog does not hold goes
/// with no note, because the relation already has one.
fn rules_by_relation(
    rows: &[RuleRow],
    diagnostics: &mut Vec<Diagnostic>,
) -> HashMap<Oid, Vec<Rule>> {
    let mut rules: HashMap<Oid, Vec<Rule>> = HashMap::new();
    for row in rows {
        let event = match row.event {
            '2' => RuleEvent::Update,
            '3' => RuleEvent::Insert,
            '4' => RuleEvent::Delete,
            other => {
                diagnostics.push(unparsable(EntityKind::Rule, row.oid, "ev_type", other));
                continue;
            }
        };
        let Some(fires) = fires_when(row.enabled) else {
            diagnostics.push(unparsable(
                EntityKind::Rule,
                row.oid,
                "ev_enabled",
                row.enabled,
            ));
            continue;
        };
        rules.entry(row.relid).or_default().push(Rule {
            name: row.name.clone(),
            event,
            instead: row.instead,
            unconditional: row.unconditional,
            fires,
            definition: row.definition.clone(),
        });
    }
    for group in rules.values_mut() {
        group.sort_by(|a, b| a.name.as_str().as_bytes().cmp(b.name.as_str().as_bytes()));
    }
    rules
}

/// The triggers of each relation, in name order.
///
/// A trigger goes, with a note, when the loader cannot read its firing
/// letter.
fn triggers_by_relation(
    rows: &[TriggerRow],
    diagnostics: &mut Vec<Diagnostic>,
) -> HashMap<Oid, Vec<Trigger>> {
    let mut triggers: HashMap<Oid, Vec<Trigger>> = HashMap::new();
    for row in rows {
        let Some(fires) = fires_when(row.enabled) else {
            diagnostics.push(unparsable(
                EntityKind::Trigger,
                row.oid,
                "tgenabled",
                row.enabled,
            ));
            continue;
        };
        triggers
            .entry(row.relid)
            .or_default()
            .push(Trigger::from_tgtype(row.name.clone(), row.tgtype, fires));
    }
    for group in triggers.values_mut() {
        group.sort_by(|a, b| a.name.as_str().as_bytes().cmp(b.name.as_str().as_bytes()));
    }
    triggers
}

/// The policies of each relation, in name order.
///
/// A policy goes, with a note, when the loader cannot read its command. A
/// role that the catalog does not hold goes, with a note, and the policy
/// stays for its other roles.
fn policies_by_relation(
    rows: &[PolicyRow],
    roles: &HashMap<Oid, Handle<Role>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> HashMap<Oid, Vec<Policy>> {
    let mut policies: HashMap<Oid, Vec<Policy>> = HashMap::new();
    for row in rows {
        let command = match row.command {
            '*' => PolicyCommand::All,
            'r' => PolicyCommand::Select,
            'a' => PolicyCommand::Insert,
            'w' => PolicyCommand::Update,
            'd' => PolicyCommand::Delete,
            other => {
                diagnostics.push(unparsable(EntityKind::Policy, row.oid, "polcmd", other));
                continue;
            }
        };
        let applies_to = if row.roles.contains(&Oid(0)) {
            None
        } else {
            let mut known = Vec::new();
            for oid in &row.roles {
                match roles.get(oid) {
                    Some(handle) => known.push(*handle),
                    None => diagnostics.push(missing(
                        EntityKind::Policy,
                        row.oid,
                        &row.name,
                        EntityKind::Role,
                        *oid,
                    )),
                }
            }
            Some(known)
        };
        policies.entry(row.relid).or_default().push(Policy {
            name: row.name.clone(),
            command,
            permissive: row.permissive,
            roles: applies_to,
            using: row.using.clone(),
            with_check: row.with_check.clone(),
        });
    }
    for group in policies.values_mut() {
        group.sort_by(|a, b| a.name.as_str().as_bytes().cmp(b.name.as_str().as_bytes()));
    }
    policies
}

/// The roles, each with the roles whose privileges it inherits.
///
/// The rows are in OID order, so a handle is a position. A membership of a
/// role that the catalog does not hold goes, with a note.
fn build_roles(
    rows: &[RoleRow],
    memberships: &[(Oid, Oid)],
    handles: &HashMap<Oid, Handle<Role>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Role> {
    let mut inherits: HashMap<Oid, Vec<Handle<Role>>> = HashMap::new();
    for (member, role) in memberships {
        match handles.get(role) {
            Some(handle) => inherits.entry(*member).or_default().push(*handle),
            None => {
                if let Some(row) = rows.iter().find(|row| row.oid == *member) {
                    diagnostics.push(missing(
                        EntityKind::Role,
                        row.oid,
                        &row.name,
                        EntityKind::Role,
                        *role,
                    ));
                }
            }
        }
    }
    rows.iter()
        .map(|row| {
            let mut inherits = inherits.remove(&row.oid).unwrap_or_default();
            inherits.sort();
            Role {
                oid: row.oid,
                name: row.name.clone(),
                superuser: row.superuser,
                bypass_rls: row.bypass_rls,
                inherits,
            }
        })
        .collect()
}

/// Read [`QueryId::Inherits`] into the parents of each relation.
///
/// The parents of one relation are in `inhseqno` order after the sort.
fn inherits_rows(rows: &Rows) -> Result<HashMap<Oid, Vec<Oid>>, LoadError> {
    let mut cells: Vec<(Oid, i32, Oid)> = read(rows, QueryId::Inherits, |row| {
        Ok((row.oid(0)?, row.i32(1)?, row.oid(2)?))
    })?;
    cells.sort_by_key(|(child, seqno, _)| (*child, *seqno));

    let mut parents: HashMap<Oid, Vec<Oid>> = HashMap::new();
    for (child, _, parent) in cells {
        parents.entry(child).or_default().push(parent);
    }
    Ok(parents)
}

/// Every query, read into typed rows.
struct Input {
    /// The name of the database.
    database: Name,
    /// The encoding of the database.
    encoding: Encoding,
    /// The moment of the load, in seconds since the Unix epoch, by the
    /// server's clock.
    loaded_at_unix_secs: u64,
    /// Every collation.
    collations: Vec<CollationRow>,
    /// The effective search path at the moment of the load.
    search_path: Vec<Name>,
    /// Every schema.
    schemas: Vec<SchemaRow>,
    /// Every extension.
    extensions: Vec<ExtensionRow>,
    /// Every object that belongs to an extension.
    members: Vec<MemberRow>,
    /// Every type.
    types: Vec<TypeRow>,
    /// The labels of each enum type.
    labels: HashMap<Oid, Vec<Name>>,
    /// Every relation.
    relations: Vec<RelationRow>,
    /// The attributes of each class.
    attributes: HashMap<Oid, Vec<AttributeRow>>,
    /// Every function.
    functions: Vec<FunctionRow>,
    /// The arguments of each function.
    arguments: HashMap<Oid, Vec<ArgumentRow>>,
    /// The detail of each aggregate.
    aggregates: HashMap<Oid, AggregateRow>,
    /// Every operator.
    operators: Vec<OperatorRow>,
    /// Every cast.
    casts: Vec<CastRow>,
    /// The operators of every default btree and hash operator class.
    operator_classes: Vec<OperatorClassRow>,
    /// The primary key of each relation that has one.
    primary_keys: HashMap<Oid, PrimaryKey>,
    /// The OIDs of the direct parents of each relation that has one.
    parents: HashMap<Oid, Vec<Oid>>,
    /// Every rule.
    rules: Vec<RuleRow>,
    /// Every trigger.
    triggers: Vec<TriggerRow>,
    /// The name and the `vartype` of every parameter.
    parameters: Vec<(String, String)>,
    /// Every column of every constraint.
    constraints: Vec<ConstraintRow>,
    /// Every operator class.
    classes: Vec<ClassRow>,
    /// Every role.
    roles: Vec<RoleRow>,
    /// The member and the role of each membership that the member inherits.
    memberships: Vec<(Oid, Oid)>,
    /// Every row-level security policy.
    policies: Vec<PolicyRow>,
}

impl Input {
    /// Read every query.
    fn read(rows: &HashMap<QueryId, Rows>) -> Result<Self, LoadError> {
        let (database, encoding, loaded_at_unix_secs) = database_row(rows)?;
        let mut input = Input {
            database,
            encoding,
            loaded_at_unix_secs,
            collations: collation_rows(rows_of(rows, QueryId::Collations)?)?,
            search_path: first_column(rows, QueryId::SearchPath)?,
            schemas: schema_rows(rows_of(rows, QueryId::Schemas)?)?,
            extensions: extension_rows(rows_of(rows, QueryId::Extensions)?)?,
            members: member_rows(rows_of(rows, QueryId::ExtensionMembers)?)?,
            types: type_rows(rows_of(rows, QueryId::Types)?)?,
            labels: enum_labels(rows_of(rows, QueryId::EnumLabels)?)?,
            relations: relation_rows(rows_of(rows, QueryId::Relations)?)?,
            attributes: attribute_rows(rows_of(rows, QueryId::Attributes)?)?,
            functions: function_rows(rows_of(rows, QueryId::Functions)?)?,
            arguments: argument_rows(rows_of(rows, QueryId::FunctionArguments)?)?,
            aggregates: aggregate_rows(rows_of(rows, QueryId::Aggregates)?)?,
            operators: operator_rows(rows_of(rows, QueryId::Operators)?)?,
            casts: cast_rows(rows_of(rows, QueryId::Casts)?)?,
            operator_classes: operator_class_rows(rows_of(rows, QueryId::DefaultOperatorClasses)?)?,
            primary_keys: primary_key_rows(rows_of(rows, QueryId::PrimaryKeys)?)?,
            parents: inherits_rows(rows_of(rows, QueryId::Inherits)?)?,
            rules: rule_rows(rows_of(rows, QueryId::Rules)?)?,
            triggers: trigger_rows(rows_of(rows, QueryId::Triggers)?)?,
            parameters: parameter_rows(rows_of(rows, QueryId::Parameters)?)?,
            constraints: constraint_rows(rows_of(rows, QueryId::Constraints)?)?,
            classes: class_rows(rows_of(rows, QueryId::OperatorClasses)?)?,
            roles: role_rows(rows_of(rows, QueryId::Roles)?)?,
            memberships: membership_rows(rows_of(rows, QueryId::RoleMemberships)?)?,
            policies: policy_rows(rows_of(rows, QueryId::Policies)?)?,
        };
        // A handle is the position in the arena, and an arena is in OID
        // order. Every query already sorts by OID; the sort here makes the
        // order of the handles certain even when a caller feeds its own
        // rows.
        input.schemas.sort_by_key(|row| row.oid);
        input.extensions.sort_by_key(|row| row.oid);
        input.collations.sort_by_key(|row| row.oid);
        input.classes.sort_by_key(|row| row.oid);
        input.types.sort_by_key(|row| row.oid);
        input.relations.sort_by_key(|row| row.oid);
        input.functions.sort_by_key(|row| row.oid);
        input.operators.sort_by_key(|row| row.oid);
        input.casts.sort_by_key(|row| row.oid);
        input.roles.sort_by_key(|row| row.oid);
        Ok(input)
    }
}

// ---------------------------------------------------------------------------
// The kept set of types
// ---------------------------------------------------------------------------

/// The `typtype` letters that this model keeps.
const KEPT_TYPE_KINDS: &[char] = &['b', 'c', 'd', 'e', 'p', 'r', 'm'];

/// The `relkind` letters that back a composite type that this model keeps.
///
/// A relation with a row type keeps `r v m f p`. A standalone composite type
/// keeps `c`. A sequence, an index, and a TOAST table are not here. The
/// server gives those classes no row type from version 14, so this filter
/// is a guard only, and the type goes away without a diagnostic.
const KEPT_COMPOSITE_RELKINDS: &[char] = &['r', 'v', 'm', 'f', 'p', 'c'];

/// The `relkind` letters of a relation.
///
/// A sequence, `S`, is a relation that has no row type: its `reltype` is 0.
const RELATION_RELKINDS: &[char] = &['r', 'v', 'm', 'f', 'p', 'S'];

/// The `relkind` letter of a sequence.
const SEQUENCE_RELKIND: char = 'S';

/// Which rows of one arena the loader keeps.
///
/// The rows are in OID order, so the position of a kept row is its handle.
#[derive(Debug)]
struct KeptSet {
    /// The position of each OID in the rows.
    index_by_oid: HashMap<Oid, usize>,
    /// True at the position of a row that the loader keeps.
    keep: Vec<bool>,
}

impl KeptSet {
    /// Start with every row kept.
    fn all(oids: impl Iterator<Item = Oid>) -> Self {
        let oids: Vec<Oid> = oids.collect();
        let index_by_oid: HashMap<Oid, usize> = oids
            .iter()
            .enumerate()
            .map(|(index, oid)| (*oid, index))
            .collect();
        // One flag for each row, and not one for each OID that differs.
        // Every caller reads a flag by the position of a row. A hand-fed
        // row set that repeats an OID must not shorten the flags.
        let keep = vec![true; oids.len()];
        KeptSet { index_by_oid, keep }
    }

    /// True when the row with this OID is present and kept.
    fn alive(&self, oid: Oid) -> bool {
        self.index_by_oid
            .get(&oid)
            .is_some_and(|index| self.keep[*index])
    }

    /// Drop the row at one position.
    fn drop_at(&mut self, index: usize) {
        self.keep[index] = false;
    }
}

/// The first type that a type names and the loader does not keep.
///
/// The references are the array element, the array of the type, the base of
/// a domain, the subtype and the multirange of a range, the range of a
/// multirange, and every attribute type of a composite.
fn missing_type_reference(
    row: &TypeRow,
    kept: &KeptSet,
    attributes: &HashMap<Oid, Vec<AttributeRow>>,
) -> Option<Oid> {
    if row.is_array && !kept.alive(row.typelem) {
        return Some(row.typelem);
    }
    if row.typarray != Oid(0) && !kept.alive(row.typarray) {
        return Some(row.typarray);
    }
    match row.typtype {
        'd' => {
            if !kept.alive(row.typbasetype) {
                return Some(row.typbasetype);
            }
        }
        'r' => {
            let subtype = row.rngsubtype.unwrap_or(Oid(0));
            if !kept.alive(subtype) {
                return Some(subtype);
            }
            let multirange = row.rngmultitypid.unwrap_or(Oid(0));
            if !kept.alive(multirange) {
                return Some(multirange);
            }
        }
        'm' => {
            let range = row.multirange_of.unwrap_or(Oid(0));
            if !kept.alive(range) {
                return Some(range);
            }
        }
        'c' => {
            for attribute in attributes.get(&row.typrelid).into_iter().flatten() {
                if !kept.alive(attribute.typid) {
                    return Some(attribute.typid);
                }
            }
        }
        _ => {}
    }
    None
}

/// Compute the set of types to keep.
///
/// A type goes away when its `typtype` is unknown, when its schema is not
/// loaded, when it is the composite type of a class that this model does not
/// keep, or when it names a type that the loader does not keep. The last
/// rule runs to a fixpoint, because one type that goes away can take another
/// with it.
fn kept_types(
    types: &[TypeRow],
    schemas: &HashMap<Oid, Handle<Schema>>,
    attributes: &HashMap<Oid, Vec<AttributeRow>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> KeptSet {
    let mut kept = KeptSet::all(types.iter().map(|row| row.oid));

    for (index, row) in types.iter().enumerate() {
        if !KEPT_TYPE_KINDS.contains(&row.typtype) {
            kept.drop_at(index);
            diagnostics.push(Diagnostic::UnknownTypeKind {
                oid: row.oid,
                name: row.name.clone(),
                typtype: row.typtype,
            });
            continue;
        }
        if !schemas.contains_key(&row.namespace) {
            kept.drop_at(index);
            diagnostics.push(Diagnostic::MissingReference {
                entity: EntityKind::Type,
                oid: row.oid,
                name: row.name.clone(),
                referenced: EntityKind::Schema,
                referenced_oid: row.namespace,
            });
            continue;
        }
        // The composite type of a sequence, of an index, or of a TOAST
        // table goes away without a note. The model gives those classes no
        // row type, so the type has no place.
        if row.typtype == 'c'
            && !row
                .relkind
                .is_some_and(|kind| KEPT_COMPOSITE_RELKINDS.contains(&kind))
        {
            kept.drop_at(index);
        }
    }

    loop {
        let mut changed = false;
        for (index, row) in types.iter().enumerate() {
            if !kept.keep[index] {
                continue;
            }
            if let Some(referenced_oid) = missing_type_reference(row, &kept, attributes) {
                kept.drop_at(index);
                changed = true;
                diagnostics.push(Diagnostic::MissingReference {
                    entity: EntityKind::Type,
                    oid: row.oid,
                    name: row.name.clone(),
                    referenced: EntityKind::Type,
                    referenced_oid,
                });
            }
        }
        if !changed {
            break;
        }
    }

    kept
}

/// Compute the set of relations to keep.
///
/// A relation stays when its schema is loaded and its row type is a type
/// that the loader keeps. A sequence has no row type, so only its schema
/// decides.
fn kept_relations(
    relations: &[RelationRow],
    schemas: &HashMap<Oid, Handle<Schema>>,
    types: &KeptSet,
    diagnostics: &mut Vec<Diagnostic>,
) -> KeptSet {
    let mut kept = KeptSet::all(relations.iter().map(|row| row.oid));
    for (index, row) in relations.iter().enumerate() {
        if !RELATION_RELKINDS.contains(&row.relkind) {
            kept.drop_at(index);
            diagnostics.push(Diagnostic::Skipped {
                entity: EntityKind::Relation,
                oid: row.oid,
                name: row.name.clone(),
                reason: SkipReason::UnsupportedRelationKind(row.relkind),
            });
            continue;
        }
        if !schemas.contains_key(&row.namespace) {
            kept.drop_at(index);
            diagnostics.push(Diagnostic::MissingReference {
                entity: EntityKind::Relation,
                oid: row.oid,
                name: row.name.clone(),
                referenced: EntityKind::Schema,
                referenced_oid: row.namespace,
            });
            continue;
        }
        if row.relkind != SEQUENCE_RELKIND && !types.alive(row.reltype) {
            kept.drop_at(index);
            diagnostics.push(Diagnostic::MissingReference {
                entity: EntityKind::Relation,
                oid: row.oid,
                name: row.name.clone(),
                referenced: EntityKind::Type,
                referenced_oid: row.reltype,
            });
        }
    }
    kept
}

/// Give a handle to every kept row, in OID order.
///
/// The rows are already in OID order, so the handle of a row is the number
/// of kept rows before it.
fn assign_handles<R, E, F>(rows: &[R], kept: &KeptSet, oid_of: F) -> HashMap<Oid, Handle<E>>
where
    F: Fn(&R) -> Oid,
{
    let mut handles = HashMap::new();
    let mut next = 0u32;
    for (index, row) in rows.iter().enumerate() {
        if kept.keep[index] {
            handles.insert(oid_of(row), Handle::new(next));
            next += 1;
        }
    }
    handles
}

/// The kind of a type, and the detail that belongs to the kind.
fn type_kind(
    row: &TypeRow,
    types: &HashMap<Oid, Handle<Type>>,
    relations: &HashMap<Oid, Handle<Relation>>,
    labels: &HashMap<Oid, Vec<Name>>,
    attributes: &HashMap<Oid, Vec<AttributeRow>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeKind {
    // Every reference here survived the fixpoint, so the handle is present.
    // A reference that is absent all the same becomes a note, and the model
    // loses only that one field.
    let mut handle_of = |referenced_oid: Oid| -> Option<Handle<Type>> {
        match types.get(&referenced_oid) {
            Some(handle) => Some(*handle),
            None => {
                diagnostics.push(Diagnostic::MissingReference {
                    entity: EntityKind::Type,
                    oid: row.oid,
                    name: row.name.clone(),
                    referenced: EntityKind::Type,
                    referenced_oid,
                });
                None
            }
        }
    };

    match row.typtype {
        'p' => TypeKind::Pseudo(PseudoType::from_name(row.name.as_str())),
        'e' => TypeKind::Enum {
            labels: labels.get(&row.oid).cloned().unwrap_or_default(),
        },
        'c' => {
            let fields = attributes
                .get(&row.typrelid)
                .into_iter()
                .flatten()
                .filter_map(|attribute| {
                    Some(Field {
                        name: attribute.name.clone(),
                        ty: handle_of(attribute.typid)?,
                        typmod: Typmod(attribute.typmod),
                    })
                })
                .collect();
            let relation = row
                .relkind
                .filter(|kind| RELATION_RELKINDS.contains(kind))
                .and_then(|_| relations.get(&row.typrelid).copied());
            TypeKind::Composite(CompositeDetail { fields, relation })
        }
        'd' => match handle_of(row.typbasetype) {
            Some(base) => TypeKind::Domain(DomainDetail {
                base,
                typmod: Typmod(row.typtypmod),
                not_null: row.typnotnull,
                check_constraints: row.check_count,
            }),
            None => TypeKind::Base,
        },
        'r' => {
            let subtype = row.rngsubtype.and_then(&mut handle_of);
            let multirange = row.rngmultitypid.and_then(&mut handle_of);
            match (subtype, multirange) {
                (Some(subtype), Some(multirange)) => TypeKind::Range(RangeDetail {
                    subtype,
                    multirange,
                }),
                _ => TypeKind::Base,
            }
        }
        'm' => match row.multirange_of.and_then(&mut handle_of) {
            Some(range) => TypeKind::Multirange { range },
            None => TypeKind::Base,
        },
        // The letter is `b`, because the kept set holds no other letter.
        _ if row.is_array => match handle_of(row.typelem) {
            Some(element) => TypeKind::Array { element },
            None => TypeKind::Base,
        },
        _ => TypeKind::Base,
    }
}

/// Turn the rows of every query into a catalog.
///
/// `permit_missing_builtins` passes the same permission to the builder. The
/// loader always gives `false`; a unit test that feeds a few rows by hand
/// gives `true`.
pub(crate) fn assemble(
    version: ServerVersion,
    rows: &HashMap<QueryId, Rows>,
    permit_missing_builtins: bool,
) -> Result<Loaded, LoadError> {
    let input = Input::read(rows)?;
    let mut diagnostics: Vec<Diagnostic> = Vec::new();

    let metadata = Metadata {
        server_version: version,
        database: input.database.clone(),
        encoding: input.encoding.clone(),
        search_path: input.search_path.clone(),
        loaded_at_unix_secs: input.loaded_at_unix_secs,
        format_version: Catalog::FORMAT_VERSION,
    };

    // Step 1. Every schema stays.
    let schema_handles: HashMap<Oid, Handle<Schema>> = input
        .schemas
        .iter()
        .enumerate()
        .map(|(index, row)| (row.oid, Handle::new(index as u32)))
        .collect();

    // Step 2. An extension stays when its schema is loaded.
    let mut extension_handles: HashMap<Oid, Handle<Extension>> = HashMap::new();
    let mut extensions: Vec<Extension> = Vec::new();
    for row in &input.extensions {
        match schema_handles.get(&row.namespace) {
            Some(schema) => {
                extension_handles.insert(row.oid, Handle::new(extensions.len() as u32));
                extensions.push(Extension {
                    oid: row.oid,
                    name: row.name.clone(),
                    version: row.version.clone(),
                    schema: *schema,
                });
            }
            None => diagnostics.push(Diagnostic::MissingReference {
                entity: EntityKind::Extension,
                oid: row.oid,
                name: row.name.clone(),
                referenced: EntityKind::Schema,
                referenced_oid: row.namespace,
            }),
        }
    }

    // Step 3. The map from one member object to the extension that owns it.
    // A member of an extension that went away, and a member in a catalog
    // that this model does not hold, are both absent from the map.
    let members: HashMap<(MemberClass, Oid), Handle<Extension>> = input
        .members
        .iter()
        .filter(|row| row.class != MemberClass::Other)
        .filter_map(|row| {
            extension_handles
                .get(&row.extension)
                .map(|handle| ((row.class, row.oid), *handle))
        })
        .collect();
    let owner = |class: MemberClass, oid: Oid| members.get(&(class, oid)).copied();

    // Step 3a. Collations. A type and a column point at one, so they come
    // before the types. The rows are in OID order, so a handle is the number
    // of collations before it.
    let mut collations: Vec<Collation> = Vec::new();
    let mut collation_handles: HashMap<Oid, Handle<Collation>> = HashMap::new();
    for row in &input.collations {
        let Some(schema) = schema_handles.get(&row.namespace) else {
            diagnostics.push(missing(
                EntityKind::Collation,
                row.oid,
                &row.name,
                EntityKind::Schema,
                row.namespace,
            ));
            continue;
        };
        let Some(provider) = collation_provider(row.provider) else {
            diagnostics.push(unparsable(
                EntityKind::Collation,
                row.oid,
                "collprovider",
                row.provider,
            ));
            continue;
        };
        collation_handles.insert(row.oid, Handle::new(collations.len() as u32));
        collations.push(Collation {
            oid: row.oid,
            name: row.name.clone(),
            schema: *schema,
            encoding: (row.encoding >= 0).then_some(row.encoding),
            provider,
            deterministic: row.deterministic,
            extension: owner(MemberClass::Collation, row.oid),
        });
    }

    // Steps 4 and 5. The kept sets.
    let kept_type_set = kept_types(
        &input.types,
        &schema_handles,
        &input.attributes,
        &mut diagnostics,
    );
    let kept_relation_set = kept_relations(
        &input.relations,
        &schema_handles,
        &kept_type_set,
        &mut diagnostics,
    );

    // Step 6. A handle is the position of the row among the kept rows, and
    // the rows are in OID order.
    let type_handles = assign_handles(&input.types, &kept_type_set, |row| row.oid);
    let relation_handles = assign_handles(&input.relations, &kept_relation_set, |row| row.oid);

    // Step 7. Build the types and the relations. The cycles between a
    // composite type and its relation, and between a type and its array,
    // close through the handles of step 6.
    let mut types: Vec<Type> = Vec::new();
    for (index, row) in input.types.iter().enumerate() {
        if !kept_type_set.keep[index] {
            continue;
        }
        let kind = type_kind(
            row,
            &type_handles,
            &relation_handles,
            &input.labels,
            &input.attributes,
            &mut diagnostics,
        );
        let collation = collation_of(
            row.typcollation,
            &collation_handles,
            (EntityKind::Type, row.oid, &row.name),
            &mut diagnostics,
        );
        types.push(Type {
            oid: row.oid,
            name: row.name.clone(),
            schema: schema_handles[&row.namespace],
            category: TypeCategory::from_char(row.category),
            is_preferred: row.is_preferred,
            is_collatable: row.collatable,
            collation,
            btree: None,
            hash_equality: None,
            array: type_handles.get(&row.typarray).copied(),
            kind,
            extension: owner(MemberClass::Type, row.oid),
        });
    }

    // Every role stays.
    let role_handles: HashMap<Oid, Handle<Role>> = input
        .roles
        .iter()
        .enumerate()
        .map(|(index, row)| (row.oid, Handle::new(index as u32)))
        .collect();
    let roles = build_roles(
        &input.roles,
        &input.memberships,
        &role_handles,
        &mut diagnostics,
    );

    let mut rules = rules_by_relation(&input.rules, &mut diagnostics);
    let mut policies = policies_by_relation(&input.policies, &role_handles, &mut diagnostics);
    let mut triggers = triggers_by_relation(&input.triggers, &mut diagnostics);
    let mut constraints = constraints_by_relation(&input.constraints, &mut diagnostics);
    let mut relations: Vec<Relation> = Vec::new();
    for (index, row) in input.relations.iter().enumerate() {
        if !kept_relation_set.keep[index] {
            continue;
        }
        let columns = columns_of(
            row,
            &input.attributes,
            &type_handles,
            &collation_handles,
            &mut diagnostics,
        );
        // A key stays only when each of its columns stays. A column goes, with
        // its own note, when its type is not kept. A part of a key would let
        // a consumer accept a `GROUP BY` that the server rejects.
        let primary_key = input.primary_keys.get(&row.oid).filter(|key| {
            key.columns
                .iter()
                .all(|position| columns.iter().any(|column| column.position == *position))
        });
        // The type of a typed table. The relation stays without it, with a
        // note, when the catalog does not hold the type.
        let of_type = match row.reloftype {
            Oid(0) => None,
            oid => {
                let handle = type_handles.get(&oid).copied();
                if handle.is_none() {
                    diagnostics.push(missing(
                        EntityKind::Relation,
                        row.oid,
                        &row.name,
                        EntityKind::Type,
                        oid,
                    ));
                }
                handle
            }
        };
        // A parent that the catalog does not hold goes, with a note. The
        // other parents stay.
        let mut parents = Vec::new();
        for parent in input.parents.get(&row.oid).into_iter().flatten() {
            match relation_handles.get(parent) {
                Some(handle) => parents.push(*handle),
                None => diagnostics.push(missing(
                    EntityKind::Relation,
                    row.oid,
                    &row.name,
                    EntityKind::Relation,
                    *parent,
                )),
            }
        }
        let relation_owner = role_handles.get(&row.owner).copied();
        if relation_owner.is_none() {
            diagnostics.push(missing(
                EntityKind::Relation,
                row.oid,
                &row.name,
                EntityKind::Role,
                row.owner,
            ));
        }
        relations.push(Relation {
            oid: row.oid,
            name: row.name.clone(),
            schema: schema_handles[&row.namespace],
            kind: relation_kind(row.relkind),
            row_type: type_handles.get(&row.reltype).copied(),
            columns,
            of_type,
            parents,
            primary_key: primary_key.cloned(),
            constraints: constraints.remove(&row.oid).unwrap_or_default(),
            view_definition: row.viewdef.clone(),
            rules: rules.remove(&row.oid).unwrap_or_default(),
            triggers: triggers.remove(&row.oid).unwrap_or_default(),
            owner: relation_owner,
            security_invoker: row.security_invoker,
            row_security: row.row_security,
            force_row_security: row.force_row_security,
            policies: policies.remove(&row.oid).unwrap_or_default(),
            extension: owner(MemberClass::Class, row.oid),
        });
    }

    // Step 8. Functions, with the detail of an aggregate.
    let (functions, function_handles) = build_functions(
        &input,
        &schema_handles,
        &type_handles,
        &members,
        &mut diagnostics,
    );

    // Step 9. Operators.
    let (operators, operator_handles) = build_operators(
        &input,
        &schema_handles,
        &type_handles,
        &function_handles,
        &members,
        &mut diagnostics,
    );

    // Step 10. Casts.
    let mut casts: Vec<Cast> = Vec::new();
    for row in &input.casts {
        let extension = owner(MemberClass::Cast, row.oid);
        match one_cast(row, &type_handles, &function_handles, extension) {
            Ok(cast) => casts.push(cast),
            Err(diagnostic) => diagnostics.push(diagnostic),
        }
    }

    // Step 10a. The operators of the default operator classes. The types
    // are in handle order, so a handle is a position.
    attach_operator_classes(
        &input.operator_classes,
        &type_handles,
        &operator_handles,
        &mut types,
        &mut diagnostics,
    );

    // Step 12. Push in handle order. Step 11, the extension of each entity,
    // is already in place, because the map of step 3 answered every push.
    let mut builder = CatalogBuilder::new(metadata);
    if permit_missing_builtins {
        builder.permit_missing_builtins();
    }
    for row in &input.schemas {
        builder.push_schema(Schema {
            oid: row.oid,
            name: row.name.clone(),
            is_temporary: row.is_temporary,
            extension: owner(MemberClass::Namespace, row.oid),
        });
    }
    for extension in extensions {
        builder.push_extension(extension);
    }
    for collation in collations {
        builder.push_collation(collation);
    }
    for ty in types {
        builder.push_type(ty);
    }
    for relation in relations {
        builder.push_relation(relation);
    }
    for role in roles {
        builder.push_role(role);
    }
    for function in functions {
        builder.push_function(function);
    }
    for operator in operators {
        builder.push_operator(operator);
    }
    for cast in casts {
        builder.push_cast(cast);
    }
    // Step 10g. Operator classes. A class stays when its schema and its
    // input type are in the catalog. The rows are in OID order.
    for row in &input.classes {
        let Some(schema) = schema_handles.get(&row.namespace) else {
            diagnostics.push(missing(
                EntityKind::OperatorClass,
                row.oid,
                &row.name,
                EntityKind::Schema,
                row.namespace,
            ));
            continue;
        };
        let Some(input_type) = type_handles.get(&row.intype) else {
            diagnostics.push(missing(
                EntityKind::OperatorClass,
                row.oid,
                &row.name,
                EntityKind::Type,
                row.intype,
            ));
            continue;
        };
        builder.push_operator_class(OperatorClass {
            oid: row.oid,
            name: row.name.clone(),
            schema: *schema,
            method: row.method.clone(),
            input_type: *input_type,
            is_default: row.is_default,
            extension: owner(MemberClass::OperatorClass, row.oid),
        });
    }

    // A parameter with a kind of value that the loader does not know goes,
    // with a note. A parameter has no OID, so the note holds 0 and the value
    // holds the name.
    for (name, vartype) in &input.parameters {
        match ParameterKind::from_vartype(vartype) {
            Some(kind) => builder.push_parameter(Parameter {
                name: name.clone(),
                kind,
            }),
            None => diagnostics.push(Diagnostic::UnparsableValue {
                entity: EntityKind::Parameter,
                oid: Oid(0),
                column: "vartype",
                value: format!("{vartype} (parameter {name})"),
            }),
        }
    }

    let catalog = builder.finish()?;
    Ok(Loaded {
        catalog,
        diagnostics,
    })
}

/// The handle of the collation that a type or a column names.
///
/// OID 0 says that there is no collation. A collation that the catalog does
/// not hold gives a note, and the owner stays without it.
fn collation_of(
    oid: Oid,
    collations: &HashMap<Oid, Handle<Collation>>,
    owner: (EntityKind, Oid, &Name),
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Handle<Collation>> {
    if oid == Oid(0) {
        return None;
    }
    let handle = collations.get(&oid).copied();
    if handle.is_none() {
        let (entity, owner_oid, name) = owner;
        diagnostics.push(missing(entity, owner_oid, name, EntityKind::Collation, oid));
    }
    handle
}

/// The columns of one relation.
fn columns_of(
    row: &RelationRow,
    attributes: &HashMap<Oid, Vec<AttributeRow>>,
    types: &HashMap<Oid, Handle<Type>>,
    collations: &HashMap<Oid, Handle<Collation>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<Column> {
    attributes
        .get(&row.oid)
        .into_iter()
        .flatten()
        .filter_map(|attribute| {
            let Some(ty) = types.get(&attribute.typid) else {
                // The row type of the relation is a composite, and the
                // fixpoint keeps every attribute type of a composite. This
                // arm is here so that a hand-fed row cannot panic.
                diagnostics.push(Diagnostic::MissingReference {
                    entity: EntityKind::Column,
                    oid: row.oid,
                    name: attribute.name.clone(),
                    referenced: EntityKind::Type,
                    referenced_oid: attribute.typid,
                });
                return None;
            };
            let collation = collation_of(
                attribute.collation,
                collations,
                (EntityKind::Column, row.oid, &attribute.name),
                diagnostics,
            );
            let identity = match attribute.identity {
                None => None,
                Some('a') => Some(Identity::Always),
                Some('d') => Some(Identity::ByDefault),
                Some(letter) => {
                    // The two kinds take different values in an `INSERT`, so
                    // a guess is not safe. The column goes.
                    diagnostics.push(unparsable(
                        EntityKind::Column,
                        row.oid,
                        "attidentity",
                        letter,
                    ));
                    return None;
                }
            };
            let generated = match attribute.generated {
                None => None,
                Some('s') => Some(Generated::Stored),
                Some('v') => Some(Generated::Virtual),
                Some(letter) => {
                    // A column of an unknown kind is generated, but the
                    // loader cannot say how. The column goes.
                    diagnostics.push(unparsable(
                        EntityKind::Column,
                        row.oid,
                        "attgenerated",
                        letter,
                    ));
                    return None;
                }
            };
            Some(Column {
                name: attribute.name.clone(),
                position: attribute.num,
                ty: *ty,
                typmod: Typmod(attribute.typmod),
                not_null: attribute.not_null,
                has_default: attribute.has_default,
                generated,
                collation,
                identity,
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Functions, operators, and casts
// ---------------------------------------------------------------------------

/// Make the note for a letter that the loader does not know.
fn unparsable(entity: EntityKind, oid: Oid, column: &'static str, letter: char) -> Diagnostic {
    Diagnostic::UnparsableValue {
        entity,
        oid,
        column,
        value: letter.to_string(),
    }
}

/// Make the note for a reference that the catalog does not hold.
fn missing(
    entity: EntityKind,
    oid: Oid,
    name: &Name,
    referenced: EntityKind,
    referenced_oid: Oid,
) -> Diagnostic {
    Diagnostic::MissingReference {
        entity,
        oid,
        name: name.clone(),
        referenced,
        referenced_oid,
    }
}

/// The kind of a function, from `prokind`.
fn function_kind(prokind: char) -> Option<FunctionKind> {
    match prokind {
        'f' => Some(FunctionKind::Function),
        'p' => Some(FunctionKind::Procedure),
        'a' => Some(FunctionKind::Aggregate),
        'w' => Some(FunctionKind::Window),
        _ => None,
    }
}

/// The volatility of a function, from `provolatile`.
fn volatility(letter: char) -> Option<Volatility> {
    match letter {
        'i' => Some(Volatility::Immutable),
        's' => Some(Volatility::Stable),
        'v' => Some(Volatility::Volatile),
        _ => None,
    }
}

/// The mode of an argument, from `proargmodes`. A missing letter means `In`.
fn arg_mode(letter: Option<char>) -> Option<ArgMode> {
    match letter {
        None | Some('i') => Some(ArgMode::In),
        Some('o') => Some(ArgMode::Out),
        Some('b') => Some(ArgMode::InOut),
        Some('v') => Some(ArgMode::Variadic),
        Some('t') => Some(ArgMode::Table),
        Some(_) => None,
    }
}

/// The kind of an aggregate, from `aggkind`.
fn aggregate_kind(letter: char) -> Option<AggregateKind> {
    match letter {
        'n' => Some(AggregateKind::Normal),
        'o' => Some(AggregateKind::OrderedSet),
        'h' => Some(AggregateKind::HypotheticalSet),
        _ => None,
    }
}

/// The btree strategy of one digit of the `strategies` column.
fn btree_strategy(digit: char) -> Option<BtreeStrategy> {
    match digit {
        '1' => Some(BtreeStrategy::Less),
        '2' => Some(BtreeStrategy::LessEqual),
        '3' => Some(BtreeStrategy::Equal),
        '4' => Some(BtreeStrategy::GreaterEqual),
        '5' => Some(BtreeStrategy::Greater),
        _ => None,
    }
}

/// The kind of an operator, from `oprkind`.
fn operator_kind(letter: char) -> Option<OperatorKind> {
    match letter {
        'b' => Some(OperatorKind::Infix),
        'l' => Some(OperatorKind::Prefix),
        _ => None,
    }
}

/// The context of a cast, from `castcontext`.
fn cast_context(letter: char) -> Option<CastContext> {
    match letter {
        'i' => Some(CastContext::Implicit),
        'a' => Some(CastContext::Assignment),
        'e' => Some(CastContext::Explicit),
        _ => None,
    }
}

/// The arguments of one function, or the note that stops the loader keeping
/// it.
fn arguments_of(
    row: &FunctionRow,
    arguments: &HashMap<Oid, Vec<ArgumentRow>>,
    types: &HashMap<Oid, Handle<Type>>,
) -> Result<Vec<Argument>, Diagnostic> {
    let mut built = Vec::new();
    for argument in arguments.get(&row.oid).into_iter().flatten() {
        let Some(mode) = arg_mode(argument.mode) else {
            return Err(unparsable(
                EntityKind::Function,
                row.oid,
                "proargmodes",
                argument.mode.unwrap_or('?'),
            ));
        };
        let Some(ty) = types.get(&argument.typid) else {
            return Err(missing(
                EntityKind::Function,
                row.oid,
                &row.name,
                EntityKind::Type,
                argument.typid,
            ));
        };
        built.push(Argument {
            name: argument.name.clone(),
            ty: *ty,
            mode,
        });
    }
    Ok(built)
}

/// Build one function, or give the note that says why it went away.
fn one_function(
    row: &FunctionRow,
    input: &Input,
    schemas: &HashMap<Oid, Handle<Schema>>,
    types: &HashMap<Oid, Handle<Type>>,
    extension: Option<Handle<Extension>>,
) -> Result<Function, Diagnostic> {
    let Some(schema) = schemas.get(&row.namespace) else {
        return Err(missing(
            EntityKind::Function,
            row.oid,
            &row.name,
            EntityKind::Schema,
            row.namespace,
        ));
    };
    let Some(kind) = function_kind(row.prokind) else {
        return Err(unparsable(
            EntityKind::Function,
            row.oid,
            "prokind",
            row.prokind,
        ));
    };
    let Some(volatility) = volatility(row.volatile) else {
        return Err(unparsable(
            EntityKind::Function,
            row.oid,
            "provolatile",
            row.volatile,
        ));
    };
    let built = arguments_of(row, &input.arguments, types)?;
    let Some(returns) = types.get(&row.rettype) else {
        return Err(missing(
            EntityKind::Function,
            row.oid,
            &row.name,
            EntityKind::Type,
            row.rettype,
        ));
    };
    let variadic = if row.variadic == Oid(0) {
        None
    } else {
        match types.get(&row.variadic) {
            Some(handle) => Some(*handle),
            None => {
                return Err(missing(
                    EntityKind::Function,
                    row.oid,
                    &row.name,
                    EntityKind::Type,
                    row.variadic,
                ));
            }
        }
    };
    let aggregate = match input.aggregates.get(&row.oid) {
        None => None,
        Some(detail) => {
            let Some(kind) = aggregate_kind(detail.kind) else {
                return Err(unparsable(
                    EntityKind::Function,
                    row.oid,
                    "aggkind",
                    detail.kind,
                ));
            };
            Some(AggregateDetail {
                kind,
                direct_args: detail.direct_args,
            })
        }
    };
    Ok(Function {
        oid: row.oid,
        name: row.name.clone(),
        schema: *schema,
        kind,
        arguments: built,
        variadic,
        default_count: row.default_count,
        default_types: default_types(row, types),
        returns: *returns,
        returns_set: row.retset,
        strict: row.strict,
        volatility,
        aggregate,
        extension,
    })
}

/// The type of each default expression of a function.
///
/// The result always has one entry for each default. Each entry is `None`
/// when the text of `proargdefaults` is not readable, and when it does not
/// hold one expression for each default.
fn default_types(
    row: &FunctionRow,
    types: &HashMap<Oid, Handle<Type>>,
) -> Vec<Option<Handle<Type>>> {
    let count = usize::from(row.default_count);
    row.defaults
        .as_deref()
        .and_then(node_tree::expression_types)
        .filter(|oids| oids.len() == count)
        .map(|oids| {
            oids.into_iter()
                .map(|oid| oid.and_then(|oid| types.get(&oid).copied()))
                .collect()
        })
        .unwrap_or_else(|| vec![None; count])
}

/// Build every function that the loader keeps, with its handle.
fn build_functions(
    input: &Input,
    schemas: &HashMap<Oid, Handle<Schema>>,
    types: &HashMap<Oid, Handle<Type>>,
    members: &HashMap<(MemberClass, Oid), Handle<Extension>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Vec<Function>, HashMap<Oid, Handle<Function>>) {
    let mut functions = Vec::new();
    let mut handles = HashMap::new();
    for row in &input.functions {
        let extension = members.get(&(MemberClass::Proc, row.oid)).copied();
        match one_function(row, input, schemas, types, extension) {
            Ok(function) => {
                handles.insert(row.oid, Handle::new(functions.len() as u32));
                functions.push(function);
            }
            Err(diagnostic) => diagnostics.push(diagnostic),
        }
    }
    (functions, handles)
}

/// Say whether one operator stays, and why it does not.
fn operator_note(
    row: &OperatorRow,
    schemas: &HashMap<Oid, Handle<Schema>>,
    types: &HashMap<Oid, Handle<Type>>,
    functions: &HashMap<Oid, Handle<Function>>,
) -> Option<Diagnostic> {
    if !schemas.contains_key(&row.namespace) {
        return Some(missing(
            EntityKind::Operator,
            row.oid,
            &row.name,
            EntityKind::Schema,
            row.namespace,
        ));
    }
    if operator_kind(row.oprkind).is_none() {
        return Some(unparsable(
            EntityKind::Operator,
            row.oid,
            "oprkind",
            row.oprkind,
        ));
    }
    if row.code == Oid(0) {
        return Some(Diagnostic::Skipped {
            entity: EntityKind::Operator,
            oid: row.oid,
            name: row.name.clone(),
            reason: SkipReason::ShellOperator,
        });
    }
    if !functions.contains_key(&row.code) {
        return Some(missing(
            EntityKind::Operator,
            row.oid,
            &row.name,
            EntityKind::Function,
            row.code,
        ));
    }
    // A prefix operator has no left operand, and writes 0 there.
    let operands = if row.left == Oid(0) {
        vec![row.right, row.result]
    } else {
        vec![row.left, row.right, row.result]
    };
    for referenced in operands {
        if !types.contains_key(&referenced) {
            return Some(missing(
                EntityKind::Operator,
                row.oid,
                &row.name,
                EntityKind::Type,
                referenced,
            ));
        }
    }
    None
}

/// Build every operator that the loader keeps.
///
/// The commutator and the negator of an operator are operators, so the
/// kept set comes first and the references resolve against it.
fn build_operators(
    input: &Input,
    schemas: &HashMap<Oid, Handle<Schema>>,
    types: &HashMap<Oid, Handle<Type>>,
    functions: &HashMap<Oid, Handle<Function>>,
    members: &HashMap<(MemberClass, Oid), Handle<Extension>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Vec<Operator>, HashMap<Oid, Handle<Operator>>) {
    let mut kept = KeptSet::all(input.operators.iter().map(|row| row.oid));
    for (index, row) in input.operators.iter().enumerate() {
        if let Some(diagnostic) = operator_note(row, schemas, types, functions) {
            kept.drop_at(index);
            diagnostics.push(diagnostic);
        }
    }
    let handles: HashMap<Oid, Handle<Operator>> =
        assign_handles(&input.operators, &kept, |row| row.oid);

    let mut operators = Vec::new();
    for (index, row) in input.operators.iter().enumerate() {
        if !kept.keep[index] {
            continue;
        }
        let mut sibling = |referenced_oid: Oid| -> Option<Handle<Operator>> {
            if referenced_oid == Oid(0) {
                return None;
            }
            match handles.get(&referenced_oid) {
                Some(handle) => Some(*handle),
                None => {
                    diagnostics.push(missing(
                        EntityKind::Operator,
                        row.oid,
                        &row.name,
                        EntityKind::Operator,
                        referenced_oid,
                    ));
                    None
                }
            }
        };
        let commutator = sibling(row.commutator);
        let negator = sibling(row.negator);
        operators.push(Operator {
            oid: row.oid,
            name: row.name.clone(),
            schema: schemas[&row.namespace],
            kind: operator_kind(row.oprkind).unwrap_or(OperatorKind::Infix),
            left: types.get(&row.left).copied(),
            right: types[&row.right],
            result: types[&row.result],
            function: functions[&row.code],
            commutator,
            negator,
            btree_strategies: row.btree_strategies.clone(),
            extension: members.get(&(MemberClass::Operator, row.oid)).copied(),
        });
    }
    (operators, handles)
}

/// Give each type the operators of its default btree and hash operator
/// classes.
///
/// A class goes away, with a note, when its input type or one of its
/// operators is not in the catalog, and when a btree class does not have
/// each of the five strategies. The first class in OID order stays when two
/// classes are the default for one type and one access method.
fn attach_operator_classes(
    rows: &[OperatorClassRow],
    type_handles: &HashMap<Oid, Handle<Type>>,
    operator_handles: &HashMap<Oid, Handle<Operator>>,
    types: &mut [Type],
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut rows: Vec<&OperatorClassRow> = rows.iter().collect();
    rows.sort_by_key(|row| (row.oid, row.strategy));

    for class in rows.chunk_by(|a, b| a.oid == b.oid) {
        let first = class[0];
        let Some(ty) = type_handles.get(&first.intype) else {
            diagnostics.push(missing(
                EntityKind::OperatorClass,
                first.oid,
                &first.name,
                EntityKind::Type,
                first.intype,
            ));
            continue;
        };

        // The operator of each strategy. Position 0 is strategy 1.
        let mut by_strategy: [Option<Handle<Operator>>; 5] = [None; 5];
        let mut complete = true;
        for row in class {
            let Some(operator) = operator_handles.get(&row.operator) else {
                diagnostics.push(missing(
                    EntityKind::OperatorClass,
                    row.oid,
                    &row.name,
                    EntityKind::Operator,
                    row.operator,
                ));
                complete = false;
                continue;
            };
            if let Some(slot) = usize::try_from(row.strategy - 1)
                .ok()
                .and_then(|index| by_strategy.get_mut(index))
            {
                *slot = Some(*operator);
            }
        }
        if !complete {
            continue;
        }

        let ty = &mut types[ty.index() as usize];
        match first.method.as_str() {
            "btree" => {
                let [Some(lt), Some(le), Some(eq), Some(ge), Some(gt)] = by_strategy else {
                    diagnostics.push(Diagnostic::Skipped {
                        entity: EntityKind::OperatorClass,
                        oid: first.oid,
                        name: first.name.clone(),
                        reason: SkipReason::IncompleteOperatorClass,
                    });
                    continue;
                };
                ty.btree
                    .get_or_insert(BtreeOperators { lt, le, eq, ge, gt });
            }
            "hash" => {
                if let Some(eq) = by_strategy[0] {
                    ty.hash_equality.get_or_insert(eq);
                }
            }
            _ => {}
        }
    }
}

/// Build one cast, or give the note that says why it went away.
///
/// A cast has no name, so a note about one carries the empty name.
fn one_cast(
    row: &CastRow,
    types: &HashMap<Oid, Handle<Type>>,
    functions: &HashMap<Oid, Handle<Function>>,
    extension: Option<Handle<Extension>>,
) -> Result<Cast, Diagnostic> {
    let nameless = Name::new("");
    let Some(context) = cast_context(row.context) else {
        return Err(unparsable(
            EntityKind::Cast,
            row.oid,
            "castcontext",
            row.context,
        ));
    };
    let method = match row.method {
        'b' => CastMethod::Binary,
        'i' => CastMethod::InOut,
        'f' => match functions.get(&row.func) {
            Some(handle) => CastMethod::Function(*handle),
            None => {
                return Err(missing(
                    EntityKind::Cast,
                    row.oid,
                    &nameless,
                    EntityKind::Function,
                    row.func,
                ));
            }
        },
        other => return Err(unparsable(EntityKind::Cast, row.oid, "castmethod", other)),
    };
    let Some(source) = types.get(&row.source) else {
        return Err(missing(
            EntityKind::Cast,
            row.oid,
            &nameless,
            EntityKind::Type,
            row.source,
        ));
    };
    let Some(target) = types.get(&row.target) else {
        return Err(missing(
            EntityKind::Cast,
            row.oid,
            &nameless,
            EntityKind::Type,
            row.target,
        ));
    };
    Ok(Cast {
        oid: row.oid,
        source: *source,
        target: *target,
        context,
        method,
        extension,
    })
}

/// The kind of a relation.
///
/// The kept set holds only the six letters of a relation, so the last arm
/// never runs.
fn relation_kind(relkind: char) -> RelationKind {
    match relkind {
        'v' => RelationKind::View,
        'm' => RelationKind::MaterializedView,
        'f' => RelationKind::ForeignTable,
        'p' => RelationKind::PartitionedTable,
        SEQUENCE_RELKIND => RelationKind::Sequence,
        _ => RelationKind::Table,
    }
}

#[cfg(test)]
mod tests {
    use super::assemble;
    use crate::cast::{CastContext, CastMethod};
    use crate::catalog::ServerVersion;
    use crate::collation::CollationProvider;
    use crate::constraint::{Constraint, ConstraintKind};
    use crate::diagnostic::{Diagnostic, EntityKind, SkipReason};
    use crate::function::{ArgMode, FunctionKind, Volatility};
    use crate::loader::queries::QueryId;
    use crate::loader::{Loaded, Rows};
    use crate::name::{Name, QualifiedName};
    use crate::oid::Oid;
    use crate::operator::BtreeStrategy;
    use crate::policy::{Policy, PolicyCommand};
    use crate::relation::{Generated, Identity, PrimaryKey, RelationKind};
    use crate::rule::{FiresWhen, Rule, RuleEvent};
    use crate::trigger::TriggerTiming;
    use crate::types::{TypeCategory, TypeKind};
    use crate::typmod::Typmod;
    use std::collections::HashMap;

    /// The cell text that stands for a SQL NULL in a hand-written row.
    const NULL: &str = "\\N";

    /// One hand-written row.
    fn row(cells: &[&str]) -> Vec<Option<String>> {
        cells
            .iter()
            .map(|cell| {
                if *cell == NULL {
                    None
                } else {
                    Some((*cell).to_owned())
                }
            })
            .collect()
    }

    /// The rows of every query, with every query empty.
    fn empty_rows() -> HashMap<QueryId, Rows> {
        let mut rows: HashMap<QueryId, Rows> =
            QueryId::ALL.iter().map(|id| (*id, Vec::new())).collect();
        rows.insert(
            QueryId::Database,
            vec![row(&["testdb", "6", "UTF8", "1761696000"])],
        );
        rows.insert(
            QueryId::SearchPath,
            vec![row(&["pg_catalog"]), row(&["public"])],
        );
        rows
    }

    /// Assemble a catalog from hand-written rows.
    ///
    /// The rows hold no built-in type, so the builder must permit those to
    /// be absent.
    fn load(rows: HashMap<QueryId, Rows>) -> Loaded {
        assemble(
            ServerVersion {
                major: 17,
                minor: 4,
            },
            &rows,
            true,
        )
        .expect("the rows assemble")
    }

    /// The rows of a small database: two schemas, one extension, four types,
    /// one table, one function, two operators, and one cast.
    fn sample_rows() -> HashMap<QueryId, Rows> {
        let mut rows = empty_rows();
        rows.insert(
            QueryId::Schemas,
            vec![
                row(&["11", "pg_catalog", "f"]),
                row(&["2200", "public", "f"]),
            ],
        );
        rows.insert(
            QueryId::Extensions,
            vec![row(&["100", "myext", "1.0", "2200"])],
        );
        rows.insert(QueryId::Roles, vec![row(&["10", "postgres", "t", "t"])]);
        rows.insert(
            QueryId::ExtensionMembers,
            vec![row(&["proc", "40000", "100"])],
        );
        rows.insert(
            QueryId::Types,
            vec![
                // bool, with its array.
                row(&[
                    "16", "bool", "11", "b", "B", "t", "f", "1000", "0", "f", "0", NULL, "0", "-1",
                    "f", NULL, NULL, NULL, "0", "0",
                ]),
                // _bool, the array of bool.
                row(&[
                    "1000", "_bool", "11", "b", "A", "f", "f", "0", "16", "t", "0", NULL, "0",
                    "-1", "f", NULL, NULL, NULL, "0", "0",
                ]),
                // The row type of the table.
                row(&[
                    "16385", "t1", "2200", "c", "C", "f", "f", "0", "0", "f", "16384", "r", "0",
                    "-1", "f", NULL, NULL, NULL, "0", "0",
                ]),
                // An array whose element type is not in the catalog.
                row(&[
                    "16386", "_ghost", "2200", "b", "A", "f", "f", "0", "99999", "t", "0", NULL,
                    "0", "-1", "f", NULL, NULL, NULL, "0", "0",
                ]),
            ],
        );
        rows.insert(
            QueryId::Relations,
            vec![row(&[
                "16384", "t1", "2200", "r", "16385", "0", NULL, "10", "f", "f", "f",
            ])],
        );
        rows.insert(
            QueryId::Attributes,
            vec![
                row(&["16384", "1", "flag", "16", "-1", "t", "f", NULL, NULL, "0"]),
                row(&[
                    "16384", "2", "flags", "1000", "-1", "f", "t", NULL, NULL, "0",
                ]),
            ],
        );
        rows.insert(
            QueryId::Functions,
            vec![row(&[
                "40000", "f1", "2200", "f", "0", "0", "16", "f", "t", "i", NULL,
            ])],
        );
        rows.insert(
            QueryId::FunctionArguments,
            vec![row(&["40000", "1", "16", NULL, "x"])],
        );
        rows.insert(
            QueryId::Operators,
            vec![
                row(&[
                    "50000", "===", "2200", "b", "16", "16", "16", "40000", "0", "0", "13",
                ]),
                // A shell operator: it has no function.
                row(&[
                    "50001", "?!", "2200", "b", "16", "16", "16", "0", "0", "0", "",
                ]),
            ],
        );
        rows.insert(
            QueryId::Casts,
            vec![row(&["60000", "16", "16385", "40000", "e", "f"])],
        );
        rows
    }

    #[test]
    fn it_reports_exactly_the_two_entities_that_it_could_not_keep() {
        let loaded = load(sample_rows());
        assert_eq!(
            loaded.diagnostics,
            vec![
                Diagnostic::MissingReference {
                    entity: EntityKind::Type,
                    oid: Oid(16386),
                    name: Name::new("_ghost"),
                    referenced: EntityKind::Type,
                    referenced_oid: Oid(99999),
                },
                Diagnostic::Skipped {
                    entity: EntityKind::Operator,
                    oid: Oid(50001),
                    name: Name::new("?!"),
                    reason: SkipReason::ShellOperator,
                },
            ]
        );
    }

    #[test]
    fn it_keeps_every_other_entity() {
        let loaded = load(sample_rows());
        let catalog = &loaded.catalog;
        assert_eq!(catalog.schemas().count(), 2);
        assert_eq!(catalog.extensions().count(), 1);
        assert_eq!(catalog.types().count(), 3);
        assert_eq!(catalog.relations().count(), 1);
        assert_eq!(catalog.functions().count(), 1);
        assert_eq!(catalog.operators().count(), 1);
        assert_eq!(catalog.casts().count(), 1);
    }

    #[test]
    fn it_records_the_metadata_of_the_load() {
        let loaded = load(sample_rows());
        let metadata = loaded.catalog.metadata();
        assert_eq!(
            metadata.server_version,
            ServerVersion {
                major: 17,
                minor: 4
            }
        );
        assert_eq!(metadata.database, Name::new("testdb"));
        assert_eq!(
            metadata.search_path,
            vec![Name::new("pg_catalog"), Name::new("public")]
        );
        assert_eq!(metadata.loaded_at_unix_secs, 1_761_696_000);
    }

    #[test]
    fn a_handle_is_the_position_of_the_oid_in_order() {
        let loaded = load(sample_rows());
        let catalog = &loaded.catalog;
        let oids: Vec<Oid> = catalog.types().map(|(_, ty)| ty.oid).collect();
        assert_eq!(oids, vec![Oid(16), Oid(1000), Oid(16385)]);
        for (handle, ty) in catalog.types() {
            assert_eq!(catalog.type_by_oid(ty.oid), Some(handle));
        }
    }

    #[test]
    fn the_cycle_between_a_type_and_its_array_closes() {
        let loaded = load(sample_rows());
        let catalog = &loaded.catalog;
        let boolean = catalog.type_by_oid(Oid(16)).unwrap();
        let array = catalog.type_by_oid(Oid(1000)).unwrap();
        assert_eq!(catalog[boolean].array, Some(array));
        assert_eq!(catalog[boolean].kind, TypeKind::Base);
        assert_eq!(catalog[boolean].category, TypeCategory::Boolean);
        assert!(catalog[boolean].is_preferred);
        assert_eq!(catalog[array].array, None);
        assert_eq!(catalog[array].kind, TypeKind::Array { element: boolean });
    }

    #[test]
    fn the_cycle_between_a_composite_and_its_relation_closes() {
        let loaded = load(sample_rows());
        let catalog = &loaded.catalog;
        let boolean = catalog.type_by_oid(Oid(16)).unwrap();
        let array = catalog.type_by_oid(Oid(1000)).unwrap();
        let row_type = catalog.type_by_oid(Oid(16385)).unwrap();
        let relation = catalog.relation_by_oid(Oid(16384)).unwrap();

        let TypeKind::Composite(detail) = &catalog[row_type].kind else {
            panic!("the row type is a composite");
        };
        assert_eq!(detail.relation, Some(relation));
        assert_eq!(detail.fields.len(), 2);
        assert_eq!(detail.fields[0].name, Name::new("flag"));
        assert_eq!(detail.fields[0].ty, boolean);
        assert_eq!(detail.fields[0].typmod, Typmod::NONE);
        assert_eq!(detail.fields[1].ty, array);

        assert_eq!(catalog[relation].row_type, Some(row_type));
        assert_eq!(catalog[relation].kind, RelationKind::Table);
        let column = catalog[relation].column("flag").unwrap();
        assert_eq!(column.position, 1);
        assert_eq!(column.ty, boolean);
        assert!(column.not_null);
        assert!(!column.has_default);
        assert!(catalog[relation].column("flags").unwrap().has_default);
    }

    #[test]
    fn a_function_keeps_its_argument_and_its_extension() {
        let loaded = load(sample_rows());
        let catalog = &loaded.catalog;
        let boolean = catalog.type_by_oid(Oid(16)).unwrap();
        let extension = catalog.extension_named("myext").unwrap();
        let handle = catalog.function_by_oid(Oid(40000)).unwrap();
        let function = &catalog[handle];
        assert_eq!(function.name, Name::new("f1"));
        assert_eq!(function.kind, FunctionKind::Function);
        assert_eq!(function.volatility, Volatility::Immutable);
        assert!(function.strict);
        assert!(!function.returns_set);
        assert_eq!(function.returns, boolean);
        assert_eq!(function.variadic, None);
        assert_eq!(function.aggregate, None);
        assert_eq!(function.extension, Some(extension));
        assert_eq!(function.arguments.len(), 1);
        assert_eq!(function.arguments[0].name, Some(Name::new("x")));
        assert_eq!(function.arguments[0].ty, boolean);
        assert_eq!(function.arguments[0].mode, ArgMode::In);
        assert_eq!(
            catalog.qualified_name_of_function(handle),
            QualifiedName::new("public", "f1")
        );
    }

    #[test]
    fn an_operator_and_a_cast_point_at_the_function() {
        let loaded = load(sample_rows());
        let catalog = &loaded.catalog;
        let boolean = catalog.type_by_oid(Oid(16)).unwrap();
        let row_type = catalog.type_by_oid(Oid(16385)).unwrap();
        let function = catalog.function_by_oid(Oid(40000)).unwrap();

        let handle = catalog.operator_by_oid(Oid(50000)).unwrap();
        let operator = &catalog[handle];
        assert_eq!(operator.name, Name::new("==="));
        assert_eq!(operator.left, Some(boolean));
        assert_eq!(operator.right, boolean);
        assert_eq!(operator.result, boolean);
        assert_eq!(operator.function, function);
        assert_eq!(operator.commutator, None);
        assert_eq!(operator.negator, None);
        assert_eq!(
            operator.btree_strategies,
            [BtreeStrategy::Less, BtreeStrategy::Equal]
        );
        assert_eq!(catalog.operator_by_oid(Oid(50001)), None);

        let handle = catalog.cast(boolean, row_type).unwrap();
        let cast = &catalog[handle];
        assert_eq!(cast.context, CastContext::Explicit);
        assert_eq!(cast.method, CastMethod::Function(function));
        assert_eq!(catalog.casts_from(boolean), &[handle]);
    }

    #[test]
    fn a_missing_attribute_type_takes_the_composite_and_the_relation_with_it() {
        let mut rows = empty_rows();
        rows.insert(QueryId::Schemas, vec![row(&["2200", "public", "f"])]);
        rows.insert(
            QueryId::Types,
            vec![
                // The row type of the table. One attribute has a type that
                // the catalog does not hold.
                row(&[
                    "16385", "t1", "2200", "c", "C", "f", "f", "16386", "0", "f", "16384", "r",
                    "0", "-1", "f", NULL, NULL, NULL, "0", "0",
                ]),
                // The array of that row type. It goes when the row type
                // goes.
                row(&[
                    "16386", "_t1", "2200", "b", "A", "f", "f", "0", "16385", "t", "0", NULL, "0",
                    "-1", "f", NULL, NULL, NULL, "0", "0",
                ]),
            ],
        );
        rows.insert(
            QueryId::Relations,
            vec![row(&[
                "16384", "t1", "2200", "r", "16385", "0", NULL, "10", "f", "f", "f",
            ])],
        );
        rows.insert(
            QueryId::Attributes,
            vec![row(&[
                "16384", "1", "ghost", "99999", "-1", "f", "f", NULL, NULL, "0",
            ])],
        );

        let loaded = load(rows);
        assert_eq!(loaded.catalog.types().count(), 0);
        assert_eq!(loaded.catalog.relations().count(), 0);
        assert_eq!(
            loaded.diagnostics,
            vec![
                Diagnostic::MissingReference {
                    entity: EntityKind::Type,
                    oid: Oid(16385),
                    name: Name::new("t1"),
                    referenced: EntityKind::Type,
                    referenced_oid: Oid(99999),
                },
                Diagnostic::MissingReference {
                    entity: EntityKind::Type,
                    oid: Oid(16386),
                    name: Name::new("_t1"),
                    referenced: EntityKind::Type,
                    referenced_oid: Oid(16385),
                },
                Diagnostic::MissingReference {
                    entity: EntityKind::Relation,
                    oid: Oid(16384),
                    name: Name::new("t1"),
                    referenced: EntityKind::Type,
                    referenced_oid: Oid(16385),
                },
            ]
        );
    }

    #[test]
    fn an_unknown_typtype_is_reported_and_the_type_goes() {
        let mut rows = empty_rows();
        rows.insert(QueryId::Schemas, vec![row(&["2200", "public", "f"])]);
        rows.insert(
            QueryId::Types,
            vec![row(&[
                "16400", "odd", "2200", "q", "U", "f", "f", "0", "0", "f", "0", NULL, "0", "-1",
                "f", NULL, NULL, NULL, "0", "0",
            ])],
        );
        let loaded = load(rows);
        assert_eq!(loaded.catalog.types().count(), 0);
        assert_eq!(
            loaded.diagnostics,
            vec![Diagnostic::UnknownTypeKind {
                oid: Oid(16400),
                name: Name::new("odd"),
                typtype: 'q',
            }]
        );
    }

    #[test]
    fn the_composite_of_a_sequence_goes_without_a_note() {
        let mut rows = empty_rows();
        rows.insert(QueryId::Schemas, vec![row(&["2200", "public", "f"])]);
        rows.insert(
            QueryId::Types,
            vec![row(&[
                "16410", "s1", "2200", "c", "C", "f", "f", "0", "0", "f", "16409", "S", "0", "-1",
                "f", NULL, NULL, NULL, "0", "0",
            ])],
        );
        let loaded = load(rows);
        assert_eq!(loaded.catalog.types().count(), 0);
        assert_eq!(loaded.diagnostics, Vec::new());
    }

    #[test]
    fn a_sequence_is_a_relation_with_three_columns_and_no_row_type() {
        let mut rows = empty_rows();
        rows.insert(QueryId::Schemas, vec![row(&["2200", "public", "f"])]);
        rows.insert(QueryId::Roles, vec![row(&["10", "postgres", "t", "t"])]);
        rows.insert(
            QueryId::Types,
            vec![
                row(&[
                    "16", "bool", "2200", "b", "B", "t", "f", "0", "0", "f", "0", NULL, "0", "-1",
                    "f", NULL, NULL, NULL, "0", "0",
                ]),
                row(&[
                    "20", "int8", "2200", "b", "N", "f", "f", "0", "0", "f", "0", NULL, "0", "-1",
                    "f", NULL, NULL, NULL, "0", "0",
                ]),
            ],
        );
        // The server gives a sequence a `reltype` of 0.
        rows.insert(
            QueryId::Relations,
            vec![row(&[
                "16409", "s1", "2200", "S", "0", "0", NULL, "10", "f", "f", "f",
            ])],
        );
        rows.insert(
            QueryId::Attributes,
            vec![
                row(&[
                    "16409",
                    "1",
                    "last_value",
                    "20",
                    "-1",
                    "t",
                    "f",
                    NULL,
                    NULL,
                    "0",
                ]),
                row(&[
                    "16409", "2", "log_cnt", "20", "-1", "t", "f", NULL, NULL, "0",
                ]),
                row(&[
                    "16409",
                    "3",
                    "is_called",
                    "16",
                    "-1",
                    "t",
                    "f",
                    NULL,
                    NULL,
                    "0",
                ]),
            ],
        );
        let loaded = load(rows);
        assert_eq!(loaded.diagnostics, Vec::new());

        let catalog = &loaded.catalog;
        let int8 = catalog.type_by_oid(Oid(20)).unwrap();
        let boolean = catalog.type_by_oid(Oid(16)).unwrap();
        let relation = catalog.relation_by_oid(Oid(16409)).unwrap();

        assert_eq!(catalog[relation].kind, RelationKind::Sequence);
        assert_eq!(catalog[relation].row_type, None);
        let columns: Vec<_> = catalog[relation]
            .columns
            .iter()
            .map(|column| (column.name.as_str(), column.ty))
            .collect();
        assert_eq!(
            columns,
            vec![
                ("last_value", int8),
                ("log_cnt", int8),
                ("is_called", boolean)
            ]
        );
    }

    #[test]
    fn the_temporary_schema_of_the_session_keeps_its_flag() {
        let mut rows = empty_rows();
        rows.insert(
            QueryId::Schemas,
            vec![
                row(&["2200", "public", "f"]),
                row(&["16500", "pg_temp_3", "t"]),
            ],
        );
        let loaded = load(rows);
        assert_eq!(loaded.diagnostics, Vec::new());

        let catalog = &loaded.catalog;
        let temporary = catalog.schema_named("pg_temp_3").unwrap();
        assert!(catalog[temporary].is_temporary);
        assert_eq!(catalog.temporary_schema(), Some(temporary));
        assert!(!catalog[catalog.schema_named("public").unwrap()].is_temporary);
    }

    /// The notes that name an operator class.
    fn operator_class_notes(loaded: &Loaded) -> Vec<Diagnostic> {
        loaded
            .diagnostics
            .iter()
            .filter(|diagnostic| {
                matches!(
                    diagnostic,
                    Diagnostic::MissingReference {
                        entity: EntityKind::OperatorClass,
                        ..
                    } | Diagnostic::Skipped {
                        entity: EntityKind::OperatorClass,
                        ..
                    }
                )
            })
            .cloned()
            .collect()
    }

    #[test]
    fn a_type_takes_the_operators_of_its_default_operator_classes() {
        let mut rows = sample_rows();
        // The sample has one operator, so it stands for each strategy. The
        // rows are out of order, to show that the loader sorts them.
        rows.insert(
            QueryId::DefaultOperatorClasses,
            vec![
                row(&["70001", "bool_hash_ops", "hash", "16", "1", "50000"]),
                row(&["70000", "bool_ops", "btree", "16", "5", "50000"]),
                row(&["70000", "bool_ops", "btree", "16", "1", "50000"]),
                row(&["70000", "bool_ops", "btree", "16", "2", "50000"]),
                row(&["70000", "bool_ops", "btree", "16", "3", "50000"]),
                row(&["70000", "bool_ops", "btree", "16", "4", "50000"]),
            ],
        );
        let loaded = load(rows);
        assert_eq!(operator_class_notes(&loaded), Vec::new());

        let catalog = &loaded.catalog;
        let boolean = catalog.type_by_oid(Oid(16)).unwrap();
        let operator = catalog.operator_by_oid(Oid(50000)).unwrap();
        let btree = catalog.btree_ordering(boolean).unwrap();
        assert_eq!(
            [btree.lt, btree.le, btree.eq, btree.ge, btree.gt],
            [operator; 5]
        );
        assert_eq!(catalog.hash_equality(boolean), Some(operator));

        // A type that no class names has neither.
        let array = catalog.type_by_oid(Oid(1000)).unwrap();
        assert_eq!(catalog.btree_ordering(array), None);
        assert_eq!(catalog.hash_equality(array), None);
    }

    #[test]
    fn a_btree_class_without_each_strategy_goes_with_a_note() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::DefaultOperatorClasses,
            vec![
                row(&["70000", "bool_ops", "btree", "16", "1", "50000"]),
                row(&["70000", "bool_ops", "btree", "16", "3", "50000"]),
            ],
        );
        let loaded = load(rows);
        let boolean = loaded.catalog.type_by_oid(Oid(16)).unwrap();
        assert_eq!(loaded.catalog.btree_ordering(boolean), None);
        assert_eq!(
            operator_class_notes(&loaded),
            vec![Diagnostic::Skipped {
                entity: EntityKind::OperatorClass,
                oid: Oid(70000),
                name: Name::new("bool_ops"),
                reason: SkipReason::IncompleteOperatorClass,
            }]
        );
    }

    #[test]
    fn an_operator_class_with_a_missing_reference_goes_with_a_note() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::DefaultOperatorClasses,
            vec![
                // The shell operator 50001 is not in the catalog.
                row(&["70001", "bool_hash_ops", "hash", "16", "1", "50001"]),
                // The type 99999 is not in the catalog.
                row(&["70002", "ghost_ops", "hash", "99999", "1", "50000"]),
            ],
        );
        let loaded = load(rows);
        let boolean = loaded.catalog.type_by_oid(Oid(16)).unwrap();
        assert_eq!(loaded.catalog.hash_equality(boolean), None);
        assert_eq!(
            operator_class_notes(&loaded),
            vec![
                Diagnostic::MissingReference {
                    entity: EntityKind::OperatorClass,
                    oid: Oid(70001),
                    name: Name::new("bool_hash_ops"),
                    referenced: EntityKind::Operator,
                    referenced_oid: Oid(50001),
                },
                Diagnostic::MissingReference {
                    entity: EntityKind::OperatorClass,
                    oid: Oid(70002),
                    name: Name::new("ghost_ops"),
                    referenced: EntityKind::Type,
                    referenced_oid: Oid(99999),
                },
            ]
        );
    }

    #[test]
    fn a_relation_takes_its_primary_key_in_key_order() {
        let mut rows = sample_rows();
        // The rows are out of order, to show that the loader sorts them.
        rows.insert(
            QueryId::PrimaryKeys,
            vec![
                row(&["16384", "f", "2", "1"]),
                row(&["16384", "f", "1", "2"]),
                // A key of a relation that is not in the catalog goes away.
                row(&["99999", "f", "1", "1"]),
            ],
        );
        let loaded = load(rows);
        let relation = loaded.catalog.relation_by_oid(Oid(16384)).unwrap();
        assert_eq!(
            loaded.catalog[relation].primary_key,
            Some(PrimaryKey {
                columns: vec![2, 1],
                deferrable: false,
            })
        );
    }

    #[test]
    fn a_deferrable_primary_key_keeps_its_flag() {
        let mut rows = sample_rows();
        rows.insert(QueryId::PrimaryKeys, vec![row(&["16384", "t", "1", "1"])]);
        let loaded = load(rows);
        let relation = loaded.catalog.relation_by_oid(Oid(16384)).unwrap();
        let key = loaded.catalog[relation].primary_key.as_ref().unwrap();
        assert!(key.deferrable);
        assert_eq!(key.grouping_columns(), None);
    }

    #[test]
    fn a_primary_key_with_a_lost_column_goes_away() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::PrimaryKeys,
            vec![
                row(&["16384", "f", "1", "1"]),
                row(&["16384", "f", "2", "7"]),
            ],
        );
        let loaded = load(rows);
        let relation = loaded.catalog.relation_by_oid(Oid(16384)).unwrap();
        assert_eq!(loaded.catalog[relation].primary_key, None);
    }

    #[test]
    fn a_column_keeps_the_kind_of_its_identity() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::Attributes,
            vec![
                row(&["16384", "1", "always", "16", "-1", "t", "f", NULL, "a", "0"]),
                row(&[
                    "16384",
                    "2",
                    "by_default",
                    "16",
                    "-1",
                    "t",
                    "f",
                    NULL,
                    "d",
                    "0",
                ]),
                row(&["16384", "3", "plain", "16", "-1", "f", "f", NULL, NULL, "0"]),
            ],
        );
        let loaded = load(rows);
        let relation = loaded.catalog.relation_by_oid(Oid(16384)).unwrap();
        let identities: Vec<Option<Identity>> = loaded.catalog[relation]
            .columns
            .iter()
            .map(|column| column.identity)
            .collect();
        assert_eq!(
            identities,
            vec![Some(Identity::Always), Some(Identity::ByDefault), None]
        );
    }

    #[test]
    fn a_column_keeps_the_kind_of_its_generation() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::Attributes,
            vec![
                row(&["16384", "1", "stored", "16", "-1", "f", "t", "s", NULL, "0"]),
                row(&[
                    "16384", "2", "virtual", "16", "-1", "f", "t", "v", NULL, "0",
                ]),
                row(&["16384", "3", "plain", "16", "-1", "f", "f", NULL, NULL, "0"]),
                row(&["16384", "4", "odd", "16", "-1", "f", "t", "q", NULL, "0"]),
            ],
        );
        let loaded = load(rows);
        let relation = loaded.catalog.relation_by_oid(Oid(16384)).unwrap();
        let kinds: Vec<(&str, Option<Generated>)> = loaded.catalog[relation]
            .columns
            .iter()
            .map(|column| (column.name.as_str(), column.generated))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("stored", Some(Generated::Stored)),
                ("virtual", Some(Generated::Virtual)),
                ("plain", None),
            ]
        );
        assert!(loaded.diagnostics.contains(&Diagnostic::UnparsableValue {
            entity: EntityKind::Column,
            oid: Oid(16384),
            column: "attgenerated",
            value: "q".to_owned(),
        }));
    }

    #[test]
    fn a_column_with_an_unknown_identity_letter_goes_with_a_note() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::Attributes,
            vec![
                row(&["16384", "1", "flag", "16", "-1", "t", "f", NULL, NULL, "0"]),
                row(&["16384", "2", "odd", "16", "-1", "t", "f", NULL, "q", "0"]),
            ],
        );
        let loaded = load(rows);
        let relation = loaded.catalog.relation_by_oid(Oid(16384)).unwrap();
        assert_eq!(loaded.catalog[relation].columns.len(), 1);
        assert!(loaded.diagnostics.contains(&Diagnostic::UnparsableValue {
            entity: EntityKind::Column,
            oid: Oid(16384),
            column: "attidentity",
            value: "q".to_owned(),
        }));
    }

    #[test]
    fn a_relation_takes_its_parents_in_sequence_order() {
        let mut rows = sample_rows();
        // Two more relations. Each one borrows the row type of another
        // relation that the test adds, so that it stays in the catalog.
        rows.get_mut(&QueryId::Types).unwrap().extend([
            row(&[
                "16501", "p1", "2200", "c", "C", "f", "f", "0", "0", "f", "16500", "r", "0", "-1",
                "f", NULL, NULL, NULL, "0", "0",
            ]),
            row(&[
                "16503", "p2", "2200", "c", "C", "f", "f", "0", "0", "f", "16502", "r", "0", "-1",
                "f", NULL, NULL, NULL, "0", "0",
            ]),
        ]);
        rows.get_mut(&QueryId::Relations).unwrap().extend([
            row(&[
                "16500", "p1", "2200", "r", "16501", "0", NULL, "10", "f", "f", "f",
            ]),
            row(&[
                "16502", "p2", "2200", "r", "16503", "0", NULL, "10", "f", "f", "f",
            ]),
        ]);
        // The rows are out of order, to show that the loader sorts them. One
        // parent is not in the catalog.
        rows.insert(
            QueryId::Inherits,
            vec![
                row(&["16384", "3", "99999"]),
                row(&["16384", "2", "16500"]),
                row(&["16384", "1", "16502"]),
            ],
        );
        let loaded = load(rows);
        let catalog = &loaded.catalog;
        let child = catalog.relation_by_oid(Oid(16384)).unwrap();
        let p1 = catalog.relation_by_oid(Oid(16500)).unwrap();
        let p2 = catalog.relation_by_oid(Oid(16502)).unwrap();
        assert_eq!(catalog[child].parents, vec![p2, p1]);
        assert_eq!(catalog[p1].parents, Vec::new());
        assert!(loaded.diagnostics.contains(&Diagnostic::MissingReference {
            entity: EntityKind::Relation,
            oid: Oid(16384),
            name: Name::new("t1"),
            referenced: EntityKind::Relation,
            referenced_oid: Oid(99999),
        }));
    }

    /// The sample function, with two defaults and this `proargdefaults`.
    fn rows_with_defaults(defaults: &str) -> HashMap<QueryId, Rows> {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::Functions,
            vec![row(&[
                "40000", "f1", "2200", "f", "0", "2", "16", "f", "t", "i", defaults,
            ])],
        );
        rows.insert(
            QueryId::FunctionArguments,
            vec![
                row(&["40000", "1", "16", NULL, "x"]),
                row(&["40000", "2", "16", NULL, "y"]),
                row(&["40000", "3", "16", NULL, "z"]),
            ],
        );
        rows
    }

    #[test]
    fn a_function_takes_the_type_of_each_default() {
        // The first default is a `bool` constant. The second is a constant
        // of a type that the catalog does not hold.
        let loaded = load(rows_with_defaults(
            "({CONST :consttype 16 :consttypmod -1 :constlen 1} \
             {CONST :consttype 99999 :consttypmod -1 :constlen 1})",
        ));
        let catalog = &loaded.catalog;
        let boolean = catalog.type_by_oid(Oid(16)).unwrap();
        let function = &catalog[catalog.function_by_oid(Oid(40000)).unwrap()];
        assert_eq!(function.default_count, 2);
        assert_eq!(function.default_types, vec![Some(boolean), None]);

        // The defaults belong to the last two of the three input arguments.
        assert_eq!(function.default_type_of(0), None);
        assert_eq!(function.default_type_of(1), Some(boolean));
        assert_eq!(function.default_type_of(2), None);
        assert_eq!(function.default_type_of(3), None);
    }

    #[test]
    fn defaults_that_do_not_match_the_count_give_no_type() {
        let loaded = load(rows_with_defaults("({CONST :consttype 16})"));
        let catalog = &loaded.catalog;
        let function = &catalog[catalog.function_by_oid(Oid(40000)).unwrap()];
        assert_eq!(function.default_types, vec![None, None]);
    }

    #[test]
    fn a_typed_table_names_the_type_that_it_is_of() {
        let mut rows = sample_rows();
        // The sample table is now `OF` the type `bool`. A composite type is
        // the only kind that a server permits, but the loader does not care.
        rows.insert(
            QueryId::Relations,
            vec![row(&[
                "16384", "t1", "2200", "r", "16385", "16", NULL, "10", "f", "f", "f",
            ])],
        );
        let loaded = load(rows);
        let catalog = &loaded.catalog;
        let relation = catalog.relation_by_oid(Oid(16384)).unwrap();
        assert_eq!(catalog[relation].of_type, catalog.type_by_oid(Oid(16)));
        assert_ne!(catalog[relation].of_type, catalog[relation].row_type);
    }

    #[test]
    fn a_typed_table_of_a_missing_type_stays_with_a_note() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::Relations,
            vec![row(&[
                "16384", "t1", "2200", "r", "16385", "99999", NULL, "10", "f", "f", "f",
            ])],
        );
        let loaded = load(rows);
        let relation = loaded.catalog.relation_by_oid(Oid(16384)).unwrap();
        assert_eq!(loaded.catalog[relation].of_type, None);
        assert!(loaded.diagnostics.contains(&Diagnostic::MissingReference {
            entity: EntityKind::Relation,
            oid: Oid(16384),
            name: Name::new("t1"),
            referenced: EntityKind::Type,
            referenced_oid: Oid(99999),
        }));
    }

    #[test]
    fn a_relation_takes_its_view_text_its_rules_and_its_triggers() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::Relations,
            vec![row(&[
                "16384",
                "t1",
                "2200",
                "v",
                "16385",
                "0",
                " SELECT 1 AS flag;",
                "10",
                "f",
                "f",
                "f",
            ])],
        );
        // The rows are out of name order, to show that the loader sorts them.
        rows.insert(
            QueryId::Rules,
            vec![
                row(&[
                    "70001",
                    "16384",
                    "r_upd",
                    "2",
                    "f",
                    "f",
                    "D",
                    "CREATE RULE r_upd AS ...",
                ]),
                row(&[
                    "70000",
                    "16384",
                    "r_ins",
                    "3",
                    "t",
                    "t",
                    "O",
                    "CREATE RULE r_ins AS ...",
                ]),
                // A rule of a relation that is not in the catalog goes away.
                row(&[
                    "70002",
                    "99999",
                    "r_lost",
                    "4",
                    "t",
                    "t",
                    "O",
                    "CREATE RULE r_lost AS ...",
                ]),
            ],
        );
        rows.insert(
            QueryId::Triggers,
            vec![
                row(&["71001", "16384", "trg_b", "11", "O"]),
                row(&["71000", "16384", "trg_a", "85", "A"]),
            ],
        );
        let loaded = load(rows);
        let catalog = &loaded.catalog;
        let relation = &catalog[catalog.relation_by_oid(Oid(16384)).unwrap()];

        assert_eq!(
            relation.view_definition.as_deref(),
            Some(" SELECT 1 AS flag;")
        );
        assert_eq!(
            relation.rules,
            vec![
                Rule {
                    name: Name::new("r_ins"),
                    event: RuleEvent::Insert,
                    instead: true,
                    unconditional: true,
                    fires: FiresWhen::Origin,
                    definition: "CREATE RULE r_ins AS ...".to_owned(),
                },
                Rule {
                    name: Name::new("r_upd"),
                    event: RuleEvent::Update,
                    instead: false,
                    unconditional: false,
                    fires: FiresWhen::Disabled,
                    definition: "CREATE RULE r_upd AS ...".to_owned(),
                },
            ]
        );
        assert!(relation.rules[0].replaces(RuleEvent::Insert));
        assert!(!relation.rules[0].replaces(RuleEvent::Update));
        assert!(!relation.rules[1].replaces(RuleEvent::Update));

        let names: Vec<&str> = relation
            .triggers
            .iter()
            .map(|trigger| trigger.name.as_str())
            .collect();
        assert_eq!(names, vec!["trg_a", "trg_b"]);
        assert!(relation.triggers[0].is_instead_of_row());
        assert_eq!(relation.triggers[0].fires, FiresWhen::Always);
        assert_eq!(relation.triggers[1].timing, TriggerTiming::Before);
    }

    #[test]
    fn a_relation_takes_its_owner_and_its_policies() {
        let mut rows = sample_rows();
        // The rows are out of order, to show that the loader sorts them.
        rows.insert(
            QueryId::Roles,
            vec![
                row(&["80001", "alice", "f", "f"]),
                row(&["80000", "staff", "f", "f"]),
                row(&["80002", "auditor", "f", "t"]),
            ],
        );
        rows.insert(
            QueryId::RoleMemberships,
            vec![row(&["80001", "80000"]), row(&["80001", "99999"])],
        );
        rows.insert(
            QueryId::Relations,
            vec![row(&[
                "16384", "t1", "2200", "r", "16385", "0", NULL, "80001", "t", "t", "f",
            ])],
        );
        rows.insert(
            QueryId::Policies,
            vec![
                row(&[
                    "72001",
                    "16384",
                    "p_b",
                    "a",
                    "f",
                    "80000,99998",
                    NULL,
                    "flag",
                ]),
                row(&["72000", "16384", "p_a", "*", "t", "0", "NOT flag", NULL]),
                row(&["72002", "16384", "p_odd", "q", "t", "0", "flag", NULL]),
            ],
        );
        let loaded = load(rows);
        let catalog = &loaded.catalog;
        let role = |name: &str| catalog.role_named(name).expect("the role is there");
        let relation = &catalog[catalog.relation_by_oid(Oid(16384)).unwrap()];

        assert_eq!(relation.owner, Some(role("alice")));
        assert!(relation.row_security && relation.force_row_security);
        assert!(!relation.security_invoker);
        assert_eq!(
            relation.policies,
            vec![
                Policy {
                    name: Name::new("p_a"),
                    command: PolicyCommand::All,
                    permissive: true,
                    roles: None,
                    using: Some("NOT flag".to_owned()),
                    with_check: None,
                },
                Policy {
                    name: Name::new("p_b"),
                    command: PolicyCommand::Insert,
                    permissive: false,
                    roles: Some(vec![role("staff")]),
                    using: None,
                    with_check: Some("flag".to_owned()),
                },
            ]
        );
        assert_eq!(catalog.role_by_oid(Oid(80001)), Some(role("alice")));
        assert_eq!(catalog[role("alice")].inherits, vec![role("staff")]);
        assert!(catalog.has_privileges_of(role("alice"), role("staff")));
        assert!(!catalog.has_privileges_of(role("staff"), role("alice")));
        assert!(catalog[role("auditor")].bypasses_row_security());
        assert!(!catalog[role("alice")].bypasses_row_security());

        assert!(loaded.diagnostics.contains(&Diagnostic::UnparsableValue {
            entity: EntityKind::Policy,
            oid: Oid(72002),
            column: "polcmd",
            value: "q".to_owned(),
        }));
        for (entity, oid, name, referenced_oid) in [
            (EntityKind::Role, 80001, "alice", 99999),
            (EntityKind::Policy, 72001, "p_b", 99998),
        ] {
            assert!(loaded.diagnostics.contains(&Diagnostic::MissingReference {
                entity,
                oid: Oid(oid),
                name: Name::new(name),
                referenced: EntityKind::Role,
                referenced_oid: Oid(referenced_oid),
            }));
        }
    }

    #[test]
    fn a_rule_or_a_trigger_with_an_unknown_letter_goes_with_a_note() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::Rules,
            vec![
                row(&[
                    "70000",
                    "16384",
                    "r_odd_event",
                    "9",
                    "t",
                    "t",
                    "O",
                    "CREATE RULE r_odd_event AS ...",
                ]),
                row(&[
                    "70001",
                    "16384",
                    "r_odd_firing",
                    "3",
                    "t",
                    "t",
                    "q",
                    "CREATE RULE r_odd_firing AS ...",
                ]),
            ],
        );
        rows.insert(
            QueryId::Triggers,
            vec![row(&["71000", "16384", "trg_odd", "85", "q"])],
        );
        let loaded = load(rows);
        let catalog = &loaded.catalog;
        let relation = &catalog[catalog.relation_by_oid(Oid(16384)).unwrap()];
        assert_eq!(relation.rules, Vec::new());
        assert_eq!(relation.triggers, Vec::new());
        for (entity, oid, column, value) in [
            (EntityKind::Rule, 70000, "ev_type", "9"),
            (EntityKind::Rule, 70001, "ev_enabled", "q"),
            (EntityKind::Trigger, 71000, "tgenabled", "q"),
        ] {
            assert!(loaded.diagnostics.contains(&Diagnostic::UnparsableValue {
                entity,
                oid: Oid(oid),
                column,
                value: value.to_owned(),
            }));
        }
    }

    #[test]
    fn the_catalog_takes_the_parameters_and_sorts_them() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::Parameters,
            vec![
                row(&["work_mem", "integer"]),
                row(&["TimeZone", "string"]),
                row(&["odd_one", "tensor"]),
            ],
        );
        let loaded = load(rows);
        let names: Vec<&str> = loaded
            .catalog
            .parameters()
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect();
        assert_eq!(names, vec!["TimeZone", "work_mem"]);
        assert!(loaded.diagnostics.contains(&Diagnostic::UnparsableValue {
            entity: EntityKind::Parameter,
            oid: Oid(0),
            column: "vartype",
            value: "tensor (parameter odd_one)".to_owned(),
        }));
    }

    /// The sample rows with three collations: `default`, and two with the
    /// name `fr`, one for LATIN1 (8) and one for UTF8 (6).
    fn rows_with_collations() -> HashMap<QueryId, Rows> {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::Collations,
            vec![
                row(&["100", "default", "2200", "d", "t", "-1"]),
                row(&["12001", "fr", "2200", "c", "t", "8"]),
                row(&["12002", "fr", "2200", "c", "f", "6"]),
                row(&["12003", "odd", "2200", "q", "t", "-1"]),
                row(&["12004", "lost", "99999", "c", "t", "-1"]),
            ],
        );
        rows
    }

    #[test]
    fn the_catalog_takes_the_collations_and_the_encoding() {
        let loaded = load(rows_with_collations());
        let catalog = &loaded.catalog;
        assert_eq!(catalog.metadata().encoding.id, 6);
        assert_eq!(catalog.metadata().encoding.name, "UTF8");
        assert_eq!(catalog.collations().len(), 3);

        let default = catalog.collation_by_oid(Oid(100)).unwrap();
        assert_eq!(catalog[default].provider, CollationProvider::Default);
        assert_eq!(catalog[default].encoding, None);
        assert!(catalog[default].deterministic);

        // Two collations have the name `fr`. The database is UTF8, so the
        // lookup gives the one for UTF8.
        let name = QualifiedName::new("public", "fr");
        assert_eq!(catalog.collations_named(&name).len(), 2);
        let fr = catalog.collation_named(&name).unwrap();
        assert_eq!(catalog[fr].oid, Oid(12002));
        assert_eq!(catalog[fr].encoding, Some(6));
        assert!(!catalog[fr].deterministic);

        assert!(loaded.diagnostics.contains(&Diagnostic::UnparsableValue {
            entity: EntityKind::Collation,
            oid: Oid(12003),
            column: "collprovider",
            value: "q".to_owned(),
        }));
        assert!(loaded.diagnostics.contains(&Diagnostic::MissingReference {
            entity: EntityKind::Collation,
            oid: Oid(12004),
            name: Name::new("lost"),
            referenced: EntityKind::Schema,
            referenced_oid: Oid(99999),
        }));
    }

    #[test]
    fn a_type_and_a_column_take_their_collation() {
        let mut rows = rows_with_collations();
        // `bool` now has the `default` collation, as `text` has on a server.
        rows.get_mut(&QueryId::Types).unwrap()[0] = row(&[
            "16", "bool", "2200", "b", "B", "t", "t", "1000", "0", "f", "0", NULL, "0", "-1", "f",
            NULL, NULL, NULL, "0", "100",
        ]);
        rows.insert(
            QueryId::Attributes,
            vec![
                row(&[
                    "16384", "1", "flag", "16", "-1", "t", "f", NULL, NULL, "12002",
                ]),
                row(&[
                    "16384", "2", "flags", "1000", "-1", "f", "t", NULL, NULL, "0",
                ]),
                row(&[
                    "16384", "3", "gone", "16", "-1", "f", "f", NULL, NULL, "77777",
                ]),
            ],
        );
        let loaded = load(rows);
        let catalog = &loaded.catalog;
        let default = catalog.collation_by_oid(Oid(100));
        let fr = catalog.collation_by_oid(Oid(12002));
        assert!(default.is_some() && fr.is_some());

        let boolean = catalog.type_by_oid(Oid(16)).unwrap();
        assert_eq!(catalog[boolean].collation, default);
        assert!(catalog[boolean].is_collatable);

        let relation = &catalog[catalog.relation_by_oid(Oid(16384)).unwrap()];
        assert_eq!(relation.column("flag").unwrap().collation, fr);
        assert_eq!(relation.column("flags").unwrap().collation, None);

        // A collation that is not in the catalog gives a note. The column
        // stays.
        assert_eq!(relation.column("gone").unwrap().collation, None);
        assert!(loaded.diagnostics.contains(&Diagnostic::MissingReference {
            entity: EntityKind::Column,
            oid: Oid(16384),
            name: Name::new("gone"),
            referenced: EntityKind::Collation,
            referenced_oid: Oid(77777),
        }));
    }

    #[test]
    fn a_relation_takes_its_constraints_in_name_order() {
        let mut rows = sample_rows();
        // The rows are out of order, to show that the loader sorts them.
        rows.insert(
            QueryId::Constraints,
            vec![
                row(&["80001", "16384", "t1_pkey", "p", "f", "2", "1", "t", "t"]),
                row(&["80001", "16384", "t1_pkey", "p", "f", "1", "2", "t", "t"]),
                row(&["80000", "16384", "t1_check", "c", "f", NULL, NULL, "f", "f"]),
                row(&["80002", "16384", "t1_excl", "x", "t", "1", "0", "t", "f"]),
                row(&["80003", "16384", "t1_odd", "q", "f", "1", "1", "t", "f"]),
                row(&[
                    "80005",
                    "16384",
                    "t1_x_not_null",
                    "n",
                    "f",
                    "1",
                    "1",
                    "t",
                    "f",
                ]),
                // A constraint of a relation that is not in the catalog goes.
                row(&["80004", "99999", "lost", "u", "f", "1", "1", "t", "f"]),
            ],
        );
        let loaded = load(rows);
        let catalog = &loaded.catalog;
        let relation = &catalog[catalog.relation_by_oid(Oid(16384)).unwrap()];
        assert_eq!(
            relation.constraints,
            vec![
                Constraint {
                    name: Name::new("t1_check"),
                    kind: ConstraintKind::Check,
                    deferrable: false,
                    enforced: false,
                    period: false,
                    columns: Vec::new(),
                },
                Constraint {
                    name: Name::new("t1_excl"),
                    kind: ConstraintKind::Exclusion,
                    deferrable: true,
                    enforced: true,
                    period: false,
                    columns: vec![0],
                },
                Constraint {
                    name: Name::new("t1_pkey"),
                    kind: ConstraintKind::PrimaryKey,
                    deferrable: false,
                    enforced: true,
                    period: true,
                    columns: vec![2, 1],
                },
                Constraint {
                    name: Name::new("t1_x_not_null"),
                    kind: ConstraintKind::NotNull,
                    deferrable: false,
                    enforced: true,
                    period: false,
                    columns: vec![1],
                },
            ]
        );
        assert_eq!(
            relation.constraint("t1_pkey").map(|c| c.kind),
            Some(ConstraintKind::PrimaryKey)
        );
        assert!(relation.constraint("nope").is_none());
        assert!(loaded.diagnostics.contains(&Diagnostic::UnparsableValue {
            entity: EntityKind::Constraint,
            oid: Oid(80003),
            column: "contype",
            value: "q".to_owned(),
        }));
    }

    #[test]
    fn the_catalog_takes_the_operator_classes() {
        let mut rows = sample_rows();
        rows.insert(
            QueryId::OperatorClasses,
            vec![
                row(&["90000", "bool_ops", "2200", "btree", "16", "t"]),
                row(&["90001", "bool_ops", "2200", "hash", "16", "t"]),
                row(&["90002", "ghost_ops", "2200", "btree", "99999", "f"]),
                row(&["90003", "lost_ops", "99999", "btree", "16", "f"]),
            ],
        );
        let loaded = load(rows);
        let catalog = &loaded.catalog;
        assert_eq!(catalog.operator_classes().len(), 2);

        // One name is a `btree` class and a `hash` class.
        let name = QualifiedName::new("public", "bool_ops");
        let btree = catalog.operator_class_named(&name, "btree").unwrap();
        let hash = catalog.operator_class_named(&name, "hash").unwrap();
        assert_ne!(btree, hash);
        assert_eq!(catalog[btree].oid, Oid(90000));
        assert_eq!(
            catalog[btree].input_type,
            catalog.type_by_oid(Oid(16)).unwrap()
        );
        assert!(catalog[btree].is_default);
        assert_eq!(catalog.operator_class_named(&name, "gist"), None);
        assert_eq!(catalog.operator_class_by_oid(Oid(90001)), Some(hash));

        let path = crate::SearchPath::new(catalog, ["public"]);
        assert_eq!(
            catalog.operator_class_visible(&path, "bool_ops", "hash"),
            Some(hash)
        );
        assert_eq!(catalog.operator_class_visible(&path, "nope", "hash"), None);

        for (oid, name, referenced, referenced_oid) in [
            (90002, "ghost_ops", EntityKind::Type, 99999),
            (90003, "lost_ops", EntityKind::Schema, 99999),
        ] {
            assert!(loaded.diagnostics.contains(&Diagnostic::MissingReference {
                entity: EntityKind::OperatorClass,
                oid: Oid(oid),
                name: Name::new(name),
                referenced,
                referenced_oid: Oid(referenced_oid),
            }));
        }
    }
}
