//! Relations and their columns.

use crate::collation::Collation;
use crate::constraint::Constraint;
use crate::extension::Extension;
use crate::handle::Handle;
use crate::name::Name;
use crate::oid::Oid;
use crate::policy::Policy;
use crate::role::Role;
use crate::rule::Rule;
use crate::schema::Schema;
use crate::trigger::Trigger;
use crate::types::Type;
use crate::typmod::Typmod;

/// A `pg_class` row that has columns and can be named in a `FROM` clause.
///
/// A sequence, an index, and a TOAST table are not relations in this model.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Relation {
    /// The server's identifier for this relation.
    pub oid: Oid,
    /// The name of the relation.
    pub name: Name,
    /// The schema that holds this relation.
    pub schema: Handle<Schema>,
    /// The kind of the relation.
    pub kind: RelationKind,
    /// The composite type of one row of this relation.
    ///
    /// A sequence has no row type in `pg_type`, so this is `None` for a
    /// [`RelationKind::Sequence`]. It is `Some` for each other kind.
    pub row_type: Option<Handle<Type>>,
    /// The live columns, in attribute order.
    pub columns: Vec<Column>,
    /// The composite type that a typed table is `OF`.
    ///
    /// This is `reloftype`, from `CREATE TABLE persons OF person_type`. It is
    /// `None` for a relation that is not a typed table. It is a different
    /// type from [`row_type`](Relation::row_type): a typed table has its own
    /// row type too.
    ///
    /// PostgreSQL accepts the row type of a typed table where it expects the
    /// type that the table is `OF`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub of_type: Option<Handle<Type>>,
    /// The direct parents of the relation, in `inhseqno` order.
    ///
    /// This is `pg_inherits`. A table that inherits names its parents here,
    /// and a partition names its partitioned table. The list is empty for a
    /// relation with no parent. It holds only the direct parents: a consumer
    /// that needs each ancestor follows the chain.
    ///
    /// PostgreSQL accepts the row type of a relation where it expects the row
    /// type of an ancestor of that relation.
    #[cfg_attr(feature = "serde", serde(default))]
    pub parents: Vec<Handle<Relation>>,
    /// The primary key of the relation, when it has one.
    ///
    /// No other constraint is in the model.
    #[cfg_attr(feature = "serde", serde(default))]
    pub primary_key: Option<PrimaryKey>,
    /// The constraints of the relation, in name order.
    ///
    /// The primary key is here too, as a constraint with the kind
    /// [`ConstraintKind::PrimaryKey`](crate::ConstraintKind::PrimaryKey).
    /// [`primary_key`](Relation::primary_key) gives it without a search.
    #[cfg_attr(feature = "serde", serde(default))]
    pub constraints: Vec<Constraint>,
    /// The query of a view or of a materialized view, as SQL text.
    ///
    /// This is `pg_get_viewdef(oid, true)`. It is `None` for each other kind
    /// of relation. The catalog does not parse the text. A consumer parses
    /// it to decide if the view is automatically updatable.
    ///
    /// The server writes the text for the `search_path` of the session that
    /// the loader used: it qualifies a name only when that path does not
    /// find it. `catalog.metadata().search_path` records that path.
    #[cfg_attr(feature = "serde", serde(default))]
    pub view_definition: Option<String>,
    /// The rewrite rules of the relation, in name order, without the
    /// `_RETURN` rule of a view.
    #[cfg_attr(feature = "serde", serde(default))]
    pub rules: Vec<Rule>,
    /// The triggers of the relation, in name order, without the internal
    /// triggers of constraints.
    #[cfg_attr(feature = "serde", serde(default))]
    pub triggers: Vec<Trigger>,
    /// The role that owns the relation.
    ///
    /// It is `None` only in a catalog that no server produced. PostgreSQL
    /// reads the tables of a view with the rights of the owner of the view,
    /// unless the view is a [`security_invoker`](Relation::security_invoker)
    /// view.
    #[cfg_attr(feature = "serde", serde(default))]
    pub owner: Option<Handle<Role>>,
    /// True for a view with the option `security_invoker`, from PostgreSQL
    /// 15. The rights of the role that runs the statement then apply to the
    /// tables of the view.
    #[cfg_attr(feature = "serde", serde(default))]
    pub security_invoker: bool,
    /// True when the table enables row-level security. This is
    /// `relrowsecurity`.
    ///
    /// When it is false, the [`policies`](Relation::policies) have no effect.
    /// When it is true and no policy applies, no row is visible.
    #[cfg_attr(feature = "serde", serde(default))]
    pub row_security: bool,
    /// True when row-level security applies to the owner of the table too.
    /// This is `relforcerowsecurity`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub force_row_security: bool,
    /// The row-level security policies of the table, in name order.
    #[cfg_attr(feature = "serde", serde(default))]
    pub policies: Vec<Policy>,
    /// The extension that owns this relation, when one does.
    pub extension: Option<Handle<Extension>>,
}

impl Relation {
    /// The column with this name, when the relation has one.
    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name.as_str() == name)
    }

    /// The constraint with this name, when the relation has one.
    ///
    /// `ON CONFLICT ON CONSTRAINT name` needs this lookup. PostgreSQL gives
    /// the error `constraint "x" for table "t" does not exist` when it finds
    /// nothing.
    pub fn constraint(&self, name: &str) -> Option<&Constraint> {
        self.constraints.iter().find(|c| c.name.as_str() == name)
    }

    /// The column at this attribute position, when the relation has one.
    ///
    /// The position is [`Column::position`]. It is not an index into
    /// [`columns`](Relation::columns), because a dropped attribute leaves a
    /// gap in the positions.
    pub fn column_at(&self, position: i16) -> Option<&Column> {
        self.columns.iter().find(|c| c.position == position)
    }
}

/// The primary key of a relation: a `pg_constraint` row with `contype` `p`.
///
/// PostgreSQL reads the primary key in its check of an ungrouped column.
/// When each column of the key is in `GROUP BY`, each other column of the
/// relation is functionally dependent on the key, and thus is grouped too.
/// PostgreSQL applies this rule only when the key is not deferrable. See
/// [`grouping_columns`](PrimaryKey::grouping_columns).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PrimaryKey {
    /// The attribute positions of the key columns, in key order.
    ///
    /// This is `conkey`. Each position is the [`Column::position`] of a
    /// column of the relation. Key order can be different from column order.
    pub columns: Vec<i16>,
    /// True when the constraint is `DEFERRABLE`.
    ///
    /// A deferrable key can hold duplicates inside a transaction, so
    /// PostgreSQL does not use it to prove a functional dependency.
    pub deferrable: bool,
}

impl PrimaryKey {
    /// The key columns that prove a functional dependency in `GROUP BY`.
    ///
    /// This is `None` for a deferrable key, as in `check_functional_grouping`
    /// of PostgreSQL.
    pub fn grouping_columns(&self) -> Option<&[i16]> {
        (!self.deferrable).then_some(self.columns.as_slice())
    }
}

/// The kind of a relation, from `relkind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum RelationKind {
    /// An ordinary table. `relkind` is `r`.
    Table,
    /// A view. `relkind` is `v`.
    View,
    /// A materialized view. `relkind` is `m`.
    MaterializedView,
    /// A foreign table. `relkind` is `f`.
    ForeignTable,
    /// A partitioned table. `relkind` is `p`.
    PartitionedTable,
    /// A sequence. `relkind` is `S`.
    ///
    /// The columns are `last_value`, `log_cnt`, and `is_called`. The server
    /// gives a sequence no row type, so [`Relation::row_type`] is `None`. The
    /// model holds no parameter of the sequence, such as the start or the
    /// increment.
    Sequence,
}

/// One live attribute of a relation.
///
/// A dropped attribute is not a column.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Column {
    /// The name of the column.
    pub name: Name,
    /// The attribute number, which starts at 1.
    pub position: i16,
    /// The type of the column.
    pub ty: Handle<Type>,
    /// The type modifier of the column.
    pub typmod: Typmod,
    /// True when the column declares `NOT NULL`.
    pub not_null: bool,
    /// True when the column has a default expression.
    ///
    /// The model does not keep the text of the expression.
    pub has_default: bool,
    /// The kind of generated column, when the column is one.
    ///
    /// This is `attgenerated`. It is `None` for a column that is not a
    /// generated column. [`Column::is_generated`] says if it is one.
    pub generated: Option<Generated>,
    /// The collation of the column, from `attcollation`.
    ///
    /// It is `None` for a column whose type is not collatable. A column of a
    /// collatable type with no `COLLATE` clause has the collation of its
    /// type, which is the `default` collation for a base type.
    #[cfg_attr(feature = "serde", serde(default))]
    pub collation: Option<Handle<Collation>>,
    /// The kind of identity column, when the column is one.
    ///
    /// This is `attidentity`. It is `None` for a column that is not an
    /// identity column.
    pub identity: Option<Identity>,
}

/// The kind of an identity column, from `attidentity`.
///
/// The two kinds are different for an `INSERT` and for an `UPDATE`.
/// PostgreSQL accepts only `DEFAULT` for a [`Identity::Always`] column, unless
/// the statement says `OVERRIDING SYSTEM VALUE`. It gives SQLSTATE `428C9`
/// for another value. A [`Identity::ByDefault`] column accepts each value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum Identity {
    /// `GENERATED ALWAYS AS IDENTITY`. `attidentity` is `a`.
    Always,
    /// `GENERATED BY DEFAULT AS IDENTITY`. `attidentity` is `d`.
    ByDefault,
}

impl Column {
    /// True when the column is a generated column, of each kind.
    ///
    /// PostgreSQL computes the value of a generated column. An `INSERT` or
    /// an `UPDATE` can give it only `DEFAULT`.
    pub fn is_generated(&self) -> bool {
        self.generated.is_some()
    }
}

/// The kind of a generated column, from `attgenerated`.
///
/// A newer PostgreSQL can add a kind, so the enum is `#[non_exhaustive]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum Generated {
    /// `GENERATED ALWAYS AS (expr) STORED`. `attgenerated` is `s`.
    ///
    /// The server computes the value when it writes the row, and stores it.
    Stored,
    /// `GENERATED ALWAYS AS (expr) VIRTUAL`. `attgenerated` is `v`.
    ///
    /// PostgreSQL 18 and later. The server computes the value when it reads
    /// the row. From version 18, a generated column with no `STORED` or
    /// `VIRTUAL` is virtual.
    Virtual,
}
