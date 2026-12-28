//! Row-level security policies.

use crate::handle::Handle;
use crate::name::Name;
use crate::role::Role;

/// A row-level security policy of a table: one `pg_policy` row.
///
/// A policy has no effect when the table does not enable row-level security.
/// See [`Relation::row_security`](crate::Relation::row_security).
///
/// The model holds the two expressions as SQL text and does not parse them.
/// They can use the columns of the table without a qualification. The server
/// writes the text for the `search_path` of the session that the loader used,
/// as for [`Relation::view_definition`](crate::Relation::view_definition).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Policy {
    /// The name of the policy. It is unique for one table.
    pub name: Name,
    /// The command that the policy applies to.
    pub command: PolicyCommand,
    /// True for a `PERMISSIVE` policy. False for a `RESTRICTIVE` policy.
    pub permissive: bool,
    /// The roles that the policy applies to. It is `None` for `PUBLIC`, which
    /// is each role.
    pub roles: Option<Vec<Handle<Role>>>,
    /// The expression of `USING`, when the policy has one.
    pub using: Option<String>,
    /// The expression of `WITH CHECK`, when the policy has one.
    pub with_check: Option<String>,
}

/// The command that a policy applies to, from `polcmd`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum PolicyCommand {
    /// `FOR ALL`. `polcmd` is `*`.
    All,
    /// `FOR SELECT`. `polcmd` is `r`.
    Select,
    /// `FOR INSERT`. `polcmd` is `a`.
    Insert,
    /// `FOR UPDATE`. `polcmd` is `w`.
    Update,
    /// `FOR DELETE`. `polcmd` is `d`.
    Delete,
}
