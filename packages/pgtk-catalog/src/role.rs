//! Roles.

use crate::handle::Handle;
use crate::name::Name;
use crate::oid::Oid;

/// A role of the server: one `pg_roles` row.
///
/// The model holds what PostgreSQL reads to decide if the row-level security
/// policies of a table apply to a role. It holds no privilege on an object,
/// no password, and no attribute of the login. A role belongs to the whole
/// server and not to one database.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Role {
    /// The server's identifier for this role.
    pub oid: Oid,
    /// The name of the role.
    pub name: Name,
    /// True for a superuser. This is `rolsuper`.
    pub superuser: bool,
    /// True when the role has the attribute `BYPASSRLS`. This is
    /// `rolbypassrls`.
    ///
    /// A superuser bypasses row-level security without it. See
    /// [`bypasses_row_security`](Role::bypasses_row_security).
    pub bypass_rls: bool,
    /// The roles whose privileges this role inherits directly, in OID order.
    ///
    /// These are the `pg_auth_members` rows that the role inherits: each row
    /// with `inherit_option` from PostgreSQL 16, and each row of a role with
    /// `rolinherit` before. A membership that needs `SET ROLE` is not here.
    /// The owner of the database is a member of `pg_database_owner`, which
    /// has no row, and that membership is here too.
    ///
    /// [`Catalog::has_privileges_of`](crate::Catalog::has_privileges_of)
    /// follows the chain.
    pub inherits: Vec<Handle<Role>>,
}

impl Role {
    /// True when no row-level security policy applies to the role: it is a
    /// superuser, or it has the attribute `BYPASSRLS`.
    ///
    /// This is `has_bypassrls_privilege` of PostgreSQL.
    pub fn bypasses_row_security(&self) -> bool {
        self.superuser || self.bypass_rls
    }
}
