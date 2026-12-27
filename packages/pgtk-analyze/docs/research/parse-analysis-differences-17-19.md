# Parse-analysis differences, PostgreSQL 17 to 19

This audit continues [the audit of 14 to 17](parse-analysis-differences-14-17.md). It compares
`src/backend/parser/analyze.c` and `parse_*.c`, without `parse_utilcmd.c` and `parse_enr.c`,
and `src/backend/rewrite/rewriteHandler.c`.

Tags compared: `REL_17_11`, `REL_18_6`, `REL_19_0`. All findings come from the differences between the files
of each pair of tags. Error messages were checked against a server of each version.

## 17 to 18

### Rules that changed

1. **`RETURNING` sees `old` and `new`.** `transformReturningClause` adds two namespace items for
   the target table, `old` and `new`. `RETURNING WITH (OLD AS o, NEW AS n)` renames them, and then
   the default names are not visible. An item is left out when the query already has a table of
   that name, so `DELETE FROM t AS old RETURNING old.a` means what it did before. A name given in
   `WITH` that is already taken is an error, `42712`. An option given twice is an error, `42601`.
   This holds for INSERT, UPDATE, DELETE and MERGE, and for subqueries inside `RETURNING`.
   Unqualified names and `*` refer to the target table as before.
2. **`WHERE CURRENT OF` on a view is refused at parse analysis**, `0A000`, with no position. Up to 17
   the planner or the executor refuses it.
3. **A grouping expression can hold a subquery.** The range table gets an entry for the grouping
   expressions (`RTE_GROUP`), and `substitute_grouped_columns` replaces a whole expression that
   equals one of them before it looks inside. So `GROUPING((SELECT t.a ...))` and the same subquery
   in the target list are valid when the query groups by that subquery.

### Changes that no statement shows

- `GetNSItemByVar` replaces `GetNSItemByRangeTablePosn`, because a column of `old` or `new` has
  the same range table index as the target table's.
- Row comparisons look at the ordering of any index method, not of btree only. No built-in
  method other than btree has one, and the errors are the same.
- `coerce_to_domain` gets the base type from its caller.
- `A_Expr` and `A_ArrayExpr` keep the start and the end of a list of values, for
  `pg_stat_statements`.
- The rewriter has no new error. Virtual generated columns are expanded when the query is planned.

## 18 to 19

### Rules that changed

1. **`ON CONFLICT DO SELECT`.** It needs a `RETURNING` clause, and an inference specification or
   a constraint name. Both errors are `42601` at `ON CONFLICT`, and the missing `RETURNING` comes
   first. Its `WHERE` sees `excluded`, as the one of `DO UPDATE` does.
2. **A rule action with `ON CONFLICT DO SELECT`** needs a query with `RETURNING`. The rewriter
   raises `42601` with a detail and no position.
3. **`IGNORE NULLS` and `RESPECT NULLS`** are for window functions. An aggregate or another
   function with one of them is an error, `42809`. A window function that does not support them is
   refused when the query runs, so Analysis accepts it.
4. **A grouping expression is found inside a subquery.** Up to 18 a subquery could only refer to a
   grouped column. Now it can hold an expression that the outer query groups by, also as an
   argument of `GROUPING`.
5. **Set-returning functions are refused in `PARTITION BY` and `ORDER BY` of a window**, `0A000`.
   Up to 18 only the frame offsets refused them.
6. **`IS JSON` and `JSON()` look through a domain.** A domain over `json` or `jsonb` is accepted.
   The error of `IS JSON` has a position now, and it names the type of the value.
7. **`CREATE MATERIALIZED VIEW` over a temporary object is refused at parse analysis**, `0A000`. Up
   to 18 this happens when the statement runs. PostgreSQL looks at every object that the query
   depends on. Analysis looks at the relations only.
8. **`PASSING` of `JSON_TABLE` can hold a subquery.** Up to 18 it ends in the internal error
   `unexpected non-SELECT command in SubLink`. Analysis accepts it on every version.
9. **The elements of `ON CONFLICT (...)` have positions.** The errors for `COLLATE`, `ASC`,
   `NULLS FIRST` and operator class options point at the element.

### Changes to a detail or a hint

- When there is no function, procedure or operator that a call can use, the detail says why: no
  such name, not in the search path, another number of arguments, other argument names, or
  other argument types. The hint is `You might need to add explicit type casts.`, and it is
  there only for the last of these.
- When more than one candidate matches, the first sentence of the old hint is the detail.

### Changes that no statement shows

- `transformPLAssignStmt` uses `transformSelectStmt`. Only PL/pgSQL gets there.
- `JSON_ARRAY(query)` gives `[]` for a query without rows. The type is the same. PostgreSQL reads
  the text `[]` as the `RETURNING` type during analysis, so a type that does not take it is
  an error. Analysis does not read it (ADR 0002).
- The columns of a set operation are made in `constructSetOpTargetlist`, with the same rules.

### In all versions

The audit also found three rules that Analysis did not follow for any version:

- The operator of `ORDER BY ... USING` can be the `<` or `>` member of any btree operator family,
  not only of the default one of the type. `*<` on a row is an example.
- `(value).type` is a cast, as `type(value)` is.
- A subquery in the argument of a function in `FROM` sees the items before the function.

### Syntax

The new syntax of 18 and 19 is in
[`postgres-14-19-sql-syntax-changes.md`](../../../pgtk-sql/docs/research/postgres-14-19-sql-syntax-changes.md).
