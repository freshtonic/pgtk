//! The Utility Check: the object names of a Utility Statement looked up in
//! the Catalog before the Statement runs.
//!
//! PostgreSQL looks these names up only when the Statement runs, and most of
//! its errors there carry no cursor position. The check finds the error that
//! the lookup raises, with the SQLSTATE and the message of PostgreSQL, and
//! gives it the span of the name. It reports an error only when it is sure
//! that PostgreSQL raises that error first; otherwise it says nothing.
//!
//! The check assumes that the role may run the Statement: privileges are not
//! in the Catalog, so it never reports an ownership or a permission error,
//! and it says nothing where such an error could come before the one it
//! would report.

use super::*;
use pgtk_sql::ast::ddl::domain::FlatAlterDomainStmt;
use pgtk_sql::ast::ddl::table::{
    FlatAlterColumnAction, FlatAlterColumnTarget, FlatAlterTableBody, FlatAlterTableCmd,
    FlatAlterTableSingleAction, FlatAlterTableStmt,
};
use pgtk_sql::ast::ddl::r#type::FlatDropTypeStmt;
use pgtk_sql::ast::shared::expr::FlatCastType;
use pgtk_sql::ast::shared::names::FlatTypeNameList;

/// What a DROP of types requires of each type it names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DropTypeKind {
    /// DROP TYPE: any type.
    Type,
    /// DROP DOMAIN: a domain.
    Domain,
}

impl<'a, 'input, 'c> Walker<'a, 'input, 'c> {
    /// The Utility Check of the Statement. `Ok` when it finds nothing to
    /// report, which includes each Statement it does not check.
    pub(super) fn utility_check(&self) -> Result<()> {
        match self.get(self.ast.root()) {
            FlatStatement::AlterDomain(a) => self.check_alter_domain(*a),
            FlatStatement::DropDomain(d) => {
                let d = self.get(*d);
                if d.if_exists.is_some() {
                    return Ok(());
                }
                self.check_drop_types(d.types, DropTypeKind::Domain)
            }
            FlatStatement::DropType(d) => self.check_drop_type(*d),
            FlatStatement::AlterTable(t) => self.check_alter_table(*t),
            _ => Ok(()),
        }
    }

    /// `ALTER DOMAIN name action`: each action looks the name up with
    /// `typenameTypeId` and then requires a domain (`checkDomainOwner`,
    /// `RenameType`, `AlterTypeOwner`, `AlterTypeNamespace`).
    fn check_alter_domain(&self, a: Handle<FlatAlterDomainStmt>) -> Result<()> {
        let name = self.get(a).name;
        let span = self.span(name);
        let parts = self.any_name_parts(name)?;
        let Some((schema, name)) = two_part_name(parts) else {
            return Ok(());
        };
        let tn = TypeName {
            schema,
            name,
            typmods: Vec::new(),
            array_dims: 0,
            location: NO_LOCATION,
        };
        let Some(ty) = self.lookup_type(&tn, &span)? else {
            return Ok(());
        };
        if !matches!(self.catalog()[ty].kind, TypeKind::Domain(_)) {
            // `format_type_be`, unquoted.
            let message = format!("{} is not a domain", self.coercer().types.format(ty));
            return Err(spanned(Diagnostic::new("42809", message), span).into());
        }
        Ok(())
    }

    /// `DROP TYPE name [, ...]`.
    fn check_drop_type(&self, d: Handle<FlatDropTypeStmt>) -> Result<()> {
        let d = self.get(d);
        if d.if_exists.is_some() {
            return Ok(());
        }
        self.check_drop_types(d.types, DropTypeKind::Type)
    }

    /// `RemoveObjects` over types: `get_object_address_type` for each name,
    /// in order. The dependency errors come later, from
    /// `performMultipleDeletions`, so a missing name later in the list is
    /// the first error.
    fn check_drop_types(&self, types: Handle<FlatTypeNameList>, kind: DropTypeKind) -> Result<()> {
        for ct in self.list1(self.get(types).types) {
            let span = self.span(*ct);
            let tn = self.drop_type_name(*ct)?;
            let Some(ty) = self.lookup_type(&tn, &span)? else {
                return Ok(());
            };
            // `LookupTypeName` checks the modifiers of a type it finds, and
            // the errors of that check are not reproduced here.
            if !tn.typmods.is_empty() {
                return Ok(());
            }
            if kind == DropTypeKind::Domain
                && !matches!(self.catalog()[ty].kind, TypeKind::Domain(_))
            {
                // `TypeNameToString`, quoted.
                let message = format!("\"{}\" is not a domain", tn.display());
                return Err(spanned(Diagnostic::new("42809", message), span).into());
            }
        }
        Ok(())
    }

    /// The `TypeName` of a DROP TYPE or DROP DOMAIN entry. gram.y gives
    /// `bool`, `text` and `unknown` no schema, unlike pgtk-sql's keywords
    /// for them.
    fn drop_type_name(&self, ct: Handle<FlatCastType>) -> Result<TypeName> {
        let mut tn = self.type_name(ct)?;
        if let FlatCastTypeHead::Generic(g) = self.get(self.get(ct).head)
            && matches!(
                self.get(self.get(*g).name),
                FlatGenericTypeName::Bool
                    | FlatGenericTypeName::Text
                    | FlatGenericTypeName::Unknown
            )
        {
            tn.schema = None;
        }
        Ok(tn)
    }

    /// `LookupTypeName` with `missing_ok` false: the type a name means, or
    /// the error for a missing schema or a missing type. `None` when the
    /// Catalog cannot tell, for a schema it does not load.
    fn lookup_type(&self, tn: &TypeName, span: &std::ops::Range<usize>) -> Result<Option<TypeRef>> {
        let catalog = self.catalog();
        let base = match &tn.schema {
            Some(schema) => {
                let real = crate::relation::resolve_schema_name(catalog, schema);
                match real.filter(|real| catalog.schema_named(real).is_some()) {
                    Some(real) => catalog
                        .type_named(&pgtk_catalog::QualifiedName::new(real, tn.name.as_str())),
                    // The Catalog does not load the TOAST schemas or the
                    // temporary schemas of other sessions.
                    None if is_unloaded_schema(schema) => return Ok(None),
                    None => {
                        let message = format!("schema \"{schema}\" does not exist");
                        return Err(spanned(Diagnostic::new("3F000", message), span.clone()).into());
                    }
                }
            }
            None => catalog.type_visible(&self.settings.search_path, &tn.name),
        };
        let ty = match base {
            Some(t) if tn.array_dims > 0 => self.coercer().types.array_type(t),
            other => other,
        };
        match ty {
            Some(ty) => Ok(Some(ty)),
            None => {
                let message = format!("type \"{}\" does not exist", tn.display());
                Err(spanned(Diagnostic::new("42704", message), span.clone()).into())
            }
        }
    }

    /// `ALTER TABLE name cmd` with one command that names a column of a
    /// table: DROP COLUMN, ALTER COLUMN and RENAME COLUMN.
    ///
    /// The check reads only a table or a partitioned table that the Catalog
    /// finds. The Catalog does not hold indexes, so it cannot tell that a
    /// name it does not find is missing.
    fn check_alter_table(&self, t: Handle<FlatAlterTableStmt>) -> Result<()> {
        let FlatAlterTableBody::Single(single) = self.get(self.get(t).body) else {
            return Ok(());
        };
        let single = self.get(*single);
        let (qn, _) = self.relation_expr(single.relation);
        let Some(relation) = self.lookup_table(qn)? else {
            return Ok(());
        };
        let (column, rename) = match self.get(single.action) {
            FlatAlterTableSingleAction::RenameColumn(r) => (self.get(*r).old_name, true),
            FlatAlterTableSingleAction::Cmds(cmds) => {
                let cmds = self.list1(self.get(*cmds).cmds);
                let [cmd] = cmds else {
                    // With several commands, PostgreSQL runs their checks
                    // in passes, not in the written order.
                    return Ok(());
                };
                match self.get(*cmd) {
                    FlatAlterTableCmd::DropColumn(d) => (self.get(*d).name, false),
                    FlatAlterTableCmd::AlterColumn(a) => {
                        let FlatAlterColumnTarget::Name(n) = self.get(self.get(*a).target) else {
                            return Ok(());
                        };
                        let n = self.get(*n);
                        if !self.column_looked_up_first(n.action) {
                            return Ok(());
                        }
                        (n.name, false)
                    }
                    _ => return Ok(()),
                }
            }
            _ => return Ok(()),
        };
        let (name, location) = self.col_id(column)?;
        let span = location..self.span(column).end;
        let rel = &self.catalog()[relation];
        if rel.column(&name).is_some()
            || crate::relation::system_attribute(&self.coercer().types, &name).is_some()
        {
            return Ok(());
        }
        let message = if rename {
            // `renameatt_internal`.
            format!("column \"{name}\" does not exist")
        } else {
            format!(
                "column \"{name}\" of relation \"{}\" does not exist",
                rel.name
            )
        };
        Err(spanned(Diagnostic::new("42703", message), span).into())
    }

    /// Whether PostgreSQL looks the column of an ALTER COLUMN action up
    /// before it checks anything else of the action.
    fn column_looked_up_first(&self, action: Handle<FlatAlterColumnAction>) -> bool {
        match self.get(action) {
            // `transformAlterTableStmt` transforms USING first.
            FlatAlterColumnAction::SetDataType(s) => self.get(*s).using.is_none(),
            FlatAlterColumnAction::Type(t) => self.get(*t).using.is_none(),
            // A statistics target below -1 is an error first; OPTIONS is
            // refused for a table before the column is looked up.
            FlatAlterColumnAction::SetStatistics(_) | FlatAlterColumnAction::GenericOptions(_) => {
                false
            }
            _ => true,
        }
    }

    /// The table or partitioned table that a `qualified_name` of an ALTER
    /// TABLE means, as `RangeVarGetRelid` finds it. `None` when the name
    /// does not find one of them for certain.
    fn lookup_table(
        &self,
        qn: Handle<pgtk_sql::ast::shared::names::FlatQualifiedName>,
    ) -> Result<Option<pgtk_catalog::Handle<pgtk_catalog::Relation>>> {
        let catalog = self.catalog();
        let Some((schema, name)) = two_part_name(self.qualified_name_parts(qn)?) else {
            return Ok(None);
        };
        // The first schema that holds a `pg_class` row with the name. The
        // Catalog holds the relations and the composite types; a
        // composite type found first is the row PostgreSQL finds.
        let found = |schema: pgtk_catalog::Handle<pgtk_catalog::Schema>| {
            let qualified =
                pgtk_catalog::QualifiedName::new(catalog[schema].name.as_str(), name.as_str());
            if let Some(relation) = catalog.relation_named(&qualified) {
                return Some(Some(relation));
            }
            let standalone_composite = catalog.type_named(&qualified).is_some_and(
                |ty| matches!(&catalog[ty].kind, TypeKind::Composite(c) if c.relation.is_none()),
            );
            standalone_composite.then_some(None)
        };
        let relation = match schema {
            Some(schema) => {
                let Some(real) = crate::relation::resolve_schema_name(catalog, &schema)
                    .and_then(|real| catalog.schema_named(real))
                else {
                    return Ok(None);
                };
                found(real).flatten()
            }
            None => self
                .settings
                .search_path
                .schemas()
                .iter()
                .find_map(|schema| found(*schema))
                .flatten(),
        };
        let Some(relation) = relation else {
            return Ok(None);
        };
        let rel = &catalog[relation];
        // `IsSystemClass`: ALTER TABLE refuses a catalog first.
        if catalog[rel.schema].name.as_str() == "pg_catalog" {
            return Ok(None);
        }
        Ok(matches!(
            rel.kind,
            RelationKind::Table | RelationKind::PartitionedTable
        )
        .then_some(relation))
    }
}

/// A name list of one or two parts as schema and name. `None` for a longer
/// one, whose catalog part PostgreSQL checks against the current database.
fn two_part_name(mut parts: Vec<String>) -> Option<(Option<String>, String)> {
    if parts.len() > 2 {
        return None;
    }
    let name = parts.pop()?;
    Some((parts.pop(), name))
}

/// A schema that exists on a server but that the Catalog does not load.
fn is_unloaded_schema(name: &str) -> bool {
    name.starts_with("pg_toast") || name.starts_with("pg_temp_")
}

/// A Diagnostic with a span and no cursor position: PostgreSQL gives these
/// errors no position.
fn spanned(mut d: Diagnostic, span: std::ops::Range<usize>) -> Diagnostic {
    d.span = Some(span);
    d
}
