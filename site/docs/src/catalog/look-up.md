# Look things up

A lookup returns a handle, which is a small value that you can copy. Index the catalog with it to get the
table, type or function itself. Handles have types of their own, so a `Handle<Relation>` can't be used where
a `Handle<Type>` is expected.

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/catalog_table.rs:sample}}
```

```text
{{#include ../../../output/catalog_table.txt}}
```

A handle belongs to the catalog it came from. After you load a new catalog, look the names up again.

## With or without a schema

PostgreSQL finds a name without a schema by searching a list of schemas in order. `SearchPath` is that
list, and the methods that end in `_visible` use it. `SearchPath::from_metadata` gives you the setting of
the connection that loaded the catalog.

PostgreSQL searches `pg_catalog` first unless you put it somewhere else in the list, and `SearchPath` does
the same. A schema that doesn't exist is ignored.

If you know the schema, use the methods that end in `_named`, with a `QualifiedName`. All of them compare
names exactly, so change an unquoted name to lower case first.

## Functions and operators

Several functions can have the same name, so these lookups return a list:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/catalog_overloads.rs:sample}}
```

```text
{{#include ../../../output/catalog_overloads.txt}}
```

[pgtk-analyze](../analyze/describe.md) decides which one a query calls.

## Types

A type knows what it is made of. `TypeKind` has a variant for each kind, including arrays, domains, enums
and ranges:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/catalog_types.rs:sample}}
```

```text
{{#include ../../../output/catalog_types.txt}}
```

For PostgreSQL's own types, `catalog.builtin(Builtin::Int4)` saves you the lookup.

## List everything

`relations()`, `types()`, `functions()` and similar methods go through every object with its handle.
`relations()` includes views, sequences and PostgreSQL's own tables, so filter by `kind` and by schema. The [describe_schema](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-catalog/examples/describe_schema.rs)
example prints the tables of one schema in this way.
