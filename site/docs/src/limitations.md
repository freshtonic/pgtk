# Limitations

pgtk checks queries and never runs them. It can't find an error that depends on your data, such as a
duplicate key or a division by zero. By default it doesn't check the values in a query either, so
`'abc'::int` passes although PostgreSQL would reject it. You can
[turn that check on](analyze/errors.md#check-the-values) for most built-in types. Permissions aren't checked.

All of the crates are before version 1.0, so their APIs can change between minor versions.

## Schema changes

A catalog describes a database at one moment, and nothing updates it. If a file creates a table and
then queries it, pgtk-analyze reports that the table doesn't exist. Run the migration on a database
first, then load the catalog again.

PostgreSQL doesn't look at the tables named in a statement such as `ALTER TABLE` until it runs, so
pgtk-analyze accepts it too. A separate function, `check_utility_sql`, finds a few of these errors, such
as a missing column in `ALTER TABLE … DROP COLUMN` or a missing type in `DROP TYPE`.

## PostgreSQL versions

Each build parses the SQL of one version, from 14 to 19, which a Cargo feature selects. Cargo combines
the features of all the crates in a build, so the build fails if two of them ask for different
versions. If you write a library, turn off the default features of pgtk-sql and let the application
choose.

A build for PostgreSQL 19 can still tell you what an older server would say, with pgtk-analyze or with
the minimum version of a statement. It can't do the reverse.

## The parser

pgtk-sql gives PostgreSQL's answer for [the whole regression suite](testing.md#the-parser), but it rejects some
statements outside the suite that PostgreSQL accepts. These are the ones we know of:

| Form | Example |
|---|---|
| `EXPLAIN` options without parentheses | `EXPLAIN ANALYZE SELECT 1`. `EXPLAIN (ANALYZE) SELECT 1` works |
| `LIMIT ALL` | `SELECT 1 LIMIT ALL` |
| A type modifier that isn't a number | `geometry(Point,4326)` |
| Actions of `ALTER TABLE` on a sequence, index or view | `ALTER SEQUENCE s OWNER TO r` |
| `LOCAL` or `GLOBAL` before `TEMP` | `CREATE LOCAL TEMP TABLE t (a int)` |
| Transaction modes without a comma, and `AND NO CHAIN` after `END` | `BEGIN ISOLATION LEVEL SERIALIZABLE READ ONLY` |
| A parent table with a schema name | `CREATE TABLE t () INHERITS (s.p)` |
| `CURRENT_USER` or `CURRENT_ROLE` as the owner of a tablespace | `CREATE TABLESPACE t OWNER CURRENT_USER LOCATION '/x'` |

The README of pgtk-sql has [the full list](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-sql#known-gaps),
including the rarer forms. pgtk-analyze reports these statements as `Rejected`. If you find another one, please
[open an issue](https://github.com/freshtonic/pgtk/issues).

The first build has to generate the grammar, which takes about a minute unless you
[change two settings](getting-started.md#make-the-first-build-faster). PostgreSQL's C parser is also
[faster](compare.md#speed-and-coverage).

pgtk-sql can [fingerprint](how-to/group-queries.md) a query, but it can't replace the constants in it with
parameters.

A [random statement](how-to/random-statements.md) is valid syntax, but the tables and columns in it are made
up, so it usually won't run.

## psql scripts

pgtk-psql runs no command, so `\i` doesn't include a file and a variable set by `\gset` has no value.

## The wire protocol

pgtk-proto supports PostgreSQL 14 to 19. It has no connection pool, routing or storage for credentials, and
it leaves the platform side of Kerberos and SSPI to you.
