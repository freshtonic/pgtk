# Group similar queries

An application sends the same query many times with different values. A fingerprint is the same number for
all of them, so you can count queries in a log or cache something for each query.

Fingerprints aren't in a published version of pgtk-sql yet. Until the next release, use the Git
repository:

```console
cargo add pgtk-sql --git https://github.com/freshtonic/pgtk --features spans
```

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/sql_fingerprint.rs:sample}}
```

```text
{{#include ../../../output/sql_fingerprint.txt}}
```

If you already have a parsed statement, `fingerprint_parsed` saves parsing it again.

## What counts as the same

A fingerprint ignores constants, parameters, comments, layout and the case of keywords. It also ignores how
many constants are in a list, so an `INSERT` of 100 rows matches an `INSERT` of one. The names of cursors,
savepoints and prepared statements don't count, because drivers make them up.

The names of tables, columns and aliases do count. pgtk-sql doesn't know your search path, so `orders` and
`public.orders` are different.

A few unusual spellings of the same query, such as `TABLE orders` and `SELECT * FROM orders`, get different
fingerprints. The [full rules](../sql/fingerprint-algorithm.md) cover each case.

## Store a fingerprint

The number is the same on every machine, so you can keep it in a database. Store `FINGERPRINT_VERSION` next
to it. A release that calculates fingerprints differently has a higher version, and numbers from different
versions can't be compared.

Don't use a fingerprint alone to decide whether a query is allowed. The number has 64 bits and the method is
public, so an attacker could look for a harmful query with the same fingerprint as a permitted one.

Fingerprints don't match the query IDs of `pg_stat_statements` or the fingerprints of pg_query.rs.

pgtk-sql can't return the text of the query with its constants replaced. For a readable label, keep one
example of each query, and remember that it may contain personal data.
