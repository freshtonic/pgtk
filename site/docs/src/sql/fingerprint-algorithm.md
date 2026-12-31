# How fingerprints work

`pgtk_sql::fingerprint` gives the same 64-bit number to statements that differ only in their constants and
their spelling. It aims to follow PostgreSQL's raw parser: if PostgreSQL builds the same tree for two
statements once the constants are set aside, they get the same fingerprint. The usual reason to want one is to
[group similar queries](../how-to/group-queries.md).

Fingerprints need the `spans` feature.

## The steps

1. Parse the statement. If PostgreSQL would reject it, there is no fingerprint.
2. Split the source into tokens again. White space and comments aren't tokens, so they disappear here.
3. Walk the syntax tree in source order. At each node, the walk marks tokens to drop or to replace, using the
   rules below.
4. Feed what remains to the hash, as a sequence of tagged elements.

For `SELECT name FROM users AS u WHERE id IN (1, 2, 3)`, the hash reads this, one element per line:

```text
open                  the query starts
word      SELECT
open                  an expression starts
name      name
close
word      FROM
name      users
name      u           AS was dropped
word      WHERE
open
open
name      id
close
word      IN
word      (
item      9be21bb4dc927352
word      )
close
close                 the query ends
```

Each element starts with a byte for its kind and ends with the byte `0xFF`, which UTF-8 text can't contain.
Two neighbours therefore can't run together and look like another pair.

The `open` and `close` elements surround each expression, except a plain constant, and each query. They record
the structure, so the walk can drop every redundant parenthesis and `(a + b) * c` still differs from
`a + b * c`.

## Constants

A literal or a parameter becomes one `constant` element, whatever its type: `1`, `-1`, `'a'`, `TRUE`, `NULL`
and `$1` are all the same. The values of `SET` are treated this way too, but `DEFAULT` isn't.

A literal that belongs to a definition or an option stays in the hash. Examples are the 10 in `varchar(10)`,
the body of a function, the text of a `COMMENT` and a `fillfactor`. The field in `EXTRACT(year FROM d)` stays
as well. PostgreSQL's tree stores it as a constant, but a query for the year isn't the same query as one for
the month.

## Lists

`IN (1, 2)` and `IN (1, 2, 3)` should match, and so should inserts of 10 and 100 rows. Each item of an `IN`
list, an `ARRAY[...]` or a `VALUES` list gets a hash of its own, and that hash becomes one `item` element. An
item is skipped when it contains a constant and its hash equals that of the item just before it.

Both conditions matter. `IN (b, b)` has no constant, so both items count. In `IN (1, b, 2)`, the 1 and the 2
aren't neighbours, so all three count. The arguments of a function aren't a list of this kind, and `f(1)`
differs from `f(1, 2)`.

## Spelling

| Written as | Read as |
|---|---|
| `Users`, `"users"` | the name `users` |
| `t AS u`, `INNER JOIN`, `LEFT OUTER JOIN`, `SELECT ALL` | without the optional word |
| `CAST(a AS t)` | `a::t` |
| `date '2026-01-01'` | `'2026-01-01'::date` |
| `!=` | `<>` |
| `ANALYSE` | `ANALYZE` |
| `TEMPORARY`, `LOCAL TEMP`, `GLOBAL TEMP` | `TEMP` |
| `a ISNULL`, `a NOTNULL` | `a IS NULL`, `a IS NOT NULL` |
| `integer`, `decimal`, `character varying` | `int`, `numeric`, `varchar` |
| `FETCH FIRST 5 ROWS ONLY` | `LIMIT 5` |
| `OFFSET 2 LIMIT 5`, `FOR UPDATE LIMIT 1` | with `LIMIT` first |
| `END`, `ABORT`, `BEGIN WORK` | `COMMIT`, `ROLLBACK`, `BEGIN` |

The names of savepoints, cursors, prepared statements and prepared transactions become one placeholder,
because drivers often generate them. Every other name counts, including aliases. Nothing is looked up in a
catalog, so `t` and `public.t` differ even when they are the same table.

This program compares pairs of statements:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/sql_fingerprint_rules.rs:sample}}
```

```text
{{#include ../../../output/sql_fingerprint_rules.txt}}
```

## The hash

The elements go through SipHash-1-3, which gives 64 bits. The key is `FINGERPRINT_VERSION`, now 1, so the
result is the same on every machine and in every process. If you store fingerprints, store the version with
them: it increases when a release changes the values.

By chance, two different queries in a set of a million share a fingerprint about once in 37 million such sets.
The key is public, though, so someone can search for a collision on purpose. Don't use a fingerprint alone to
decide what a user may run.

The values don't match those of `pg_stat_statements` or pg_query.rs, which hash other trees with other rules.

## How it is tested

A test groups the statements of PostgreSQL's regression suite by fingerprint, and again by the tree that
PostgreSQL's own parser prints for them. PostgreSQL 16 to 19 each use their own suite, and 19's has 54,551 such
statements. Two different trees share a fingerprint only when they differ in the quotes around a number in an
option, as in `COPY t FROM STDIN (HEADER 2)` and `(HEADER '2')`. Older versions can't print the whole tree, so the comparison doesn't run there.

In the other direction, 117 fingerprints separate statements that have one tree on PostgreSQL 19. Some do so
on purpose, such as the fields of `EXTRACT`. The rest are rare spellings: `TABLE t` for `SELECT * FROM t`,
`SET TIME ZONE` for `SET timezone`, `VACUUM FULL t` for `VACUUM (FULL) t`, and clauses that spell out their
default.

The same test keeps a hash of all the fingerprints, so a change to the values can't go unnoticed.
