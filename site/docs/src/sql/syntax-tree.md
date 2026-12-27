# The syntax tree

The types in `pgtk_sql::ast` follow PostgreSQL's grammar. A struct holds the parts of a clause in order,
and an enum holds its alternatives. `Statement` has a variant for each kind of statement.

This is `DELETE`, with the attributes that control its layout left out:

```rust,ignore
pub struct DeleteStmt {
    #[tok(DELETE, FROM, this)]
    pub relation: RelationExpr,
    pub alias: Option<boxed!(DeleteTableAlias)>,
    pub using_clause: Option<boxed!(DeleteUsingClause)>,
    pub where_clause: Option<boxed!(WhereOrCurrentClause)>,
    pub returning: Option<boxed!(ReturningClause)>,
}
```

pgtk-sql generates its parser from these declarations, so the tree and the grammar can't disagree. An
optional clause is an `Option`. A list that needs at least one element has a type that can't be empty.
`WHERE CURRENT OF` is only allowed in `UPDATE` and `DELETE`, so it has a type that appears only there.

## Find the type you need

The quickest way is to parse an example and print it with `{:#?}`. The type names in the output are the
ones to search for in the [API reference](https://docs.rs/pgtk-sql).

The modules follow the kinds of statement:

| Module | Contents |
|---|---|
| `ast::dml` | `SELECT`, `INSERT`, `UPDATE`, `DELETE`, `MERGE` and `VALUES` |
| `ast::ddl` | `CREATE`, `ALTER` and `DROP`, with a module for each kind of object |
| `ast::tcl` | Transactions |
| `ast::cursor` | Cursors |
| `ast::session` | `SET`, `SHOW` and similar statements |
| `ast::utility` | `EXPLAIN`, `VACUUM`, `COPY` and others |
| `ast::shared` | Expressions, names, and `WITH` |

## Names

The tree keeps each name as it was written, with its quotes. PostgreSQL changes an unquoted name to lower
case, and `fold_identifier` does the same:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/sql_names.rs:sample}}
```

```text
{{#include ../../../output/sql_names.txt}}
```

Compare names after folding them. Otherwise `Orders` and `orders` look like different tables.

## Changes between versions

The tree changes with the PostgreSQL version of the build. `MergeStmt` has a `returning` field from
PostgreSQL 17, for example, and earlier builds don't have the field. New versions of pgtk-sql can also
change the types, because the project is before version 1.0.
