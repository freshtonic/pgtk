# Parse-analysis differences, PostgreSQL 17 to 19

This audit continues [the audit of 14 to 17](parse-analysis-differences-14-17.md). It compares
`src/backend/parser/analyze.c` and `parse_*.c`, without `parse_utilcmd.c` and `parse_enr.c`,
and `src/backend/rewrite/rewriteHandler.c`.

Tags compared: `REL_17_11`, `REL_18_6`. All findings come from the differences between the files
of the two tags. Error messages were checked against a server of each version.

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

### Syntax

The new syntax of 18 is in
[`postgres-14-19-sql-syntax-changes.md`](../../../pgtk-sql/docs/research/postgres-14-19-sql-syntax-changes.md).
