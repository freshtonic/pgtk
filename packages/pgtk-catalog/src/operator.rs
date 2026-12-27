//! Operators.

use crate::extension::Extension;
use crate::function::Function;
use crate::handle::Handle;
use crate::name::Name;
use crate::oid::Oid;
use crate::schema::Schema;
use crate::types::Type;

/// A `pg_operator` row.
///
/// An operator is a named symbol with an optional left operand type, a right
/// operand type, a result type, and a function that does the work. The model
/// holds no operator family, but [`Operator::btree_strategies`] says what an
/// operator does in the btree ones. An [`OperatorClass`](crate::OperatorClass) holds
/// no member. The operators that the default btree and hash operator classes
/// give a [`Type`] are in [`Type::btree`] and [`Type::hash_equality`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Operator {
    /// The server's identifier for this operator.
    pub oid: Oid,
    /// The symbol of the operator, such as `+`.
    pub name: Name,
    /// The schema that holds this operator.
    pub schema: Handle<Schema>,
    /// The kind of the operator.
    pub kind: OperatorKind,
    /// The type of the left operand, for an infix operator.
    pub left: Option<Handle<Type>>,
    /// The type of the right operand.
    pub right: Handle<Type>,
    /// The type of the result.
    pub result: Handle<Type>,
    /// The function that implements the operator.
    pub function: Handle<Function>,
    /// The commutator of this operator, when the catalog holds one.
    pub commutator: Option<Handle<Operator>>,
    /// The negator of this operator, when the catalog holds one.
    pub negator: Option<Handle<Operator>>,
    /// The comparisons that this operator makes in the btree operator
    /// families that it is a member of, each once and in order. It is empty
    /// for an operator of no btree family, such as `~~`.
    ///
    /// PostgreSQL compares two rows only with such an operator, or with one
    /// whose [`negator`](Self::negator) is an [`Equal`](BtreeStrategy::Equal)
    /// one.
    pub btree_strategies: Vec<BtreeStrategy>,
    /// The extension that owns this operator, when one does.
    pub extension: Option<Handle<Extension>>,
}

/// What an operator does in a btree operator family, from
/// `pg_amop.amopstrategy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BtreeStrategy {
    /// Strategy 1, `<`.
    Less,
    /// Strategy 2, `<=`.
    LessEqual,
    /// Strategy 3, `=`.
    Equal,
    /// Strategy 4, `>=`.
    GreaterEqual,
    /// Strategy 5, `>`.
    Greater,
}

/// The kind of an operator, from `oprkind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum OperatorKind {
    /// A prefix operator, which takes one operand. `oprkind` is `l`.
    Prefix,
    /// An infix operator, which takes two operands. `oprkind` is `b`.
    Infix,
}
