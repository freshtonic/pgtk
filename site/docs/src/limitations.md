# Limitations

pgtk checks queries and never runs them. It can't find an error that depends on your data, such as a
duplicate key or a division by zero. It also doesn't check the values in a query, so `'abc'::int`
passes although PostgreSQL would reject it. Permissions aren't checked either.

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

The comparison of [types and errors](testing.md) runs against PostgreSQL 17 only.

## The parser

The first build has to generate the grammar, which takes about a minute unless you
[change two settings](getting-started.md#make-the-first-build-faster). PostgreSQL's C parser is also
[faster](compare.md#speed-and-coverage).

There is no way yet to fingerprint a query or to replace its constants with parameters.

If you generate random statements, PostgreSQL rejects about 20% of them, because some types in the
tree still allow more than the grammar does.

## psql scripts

pgtk-psql runs no command, so `\i` doesn't include a file and a variable set by `\gset` has no value.

## The wire protocol

pgtk-proto isn't on crates.io yet. It supports PostgreSQL 14 to 18. It has no connection pool, routing
or storage for credentials, and it leaves the platform side of Kerberos and SSPI to you.
