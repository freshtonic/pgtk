# Check every query in CI

A CI job can check the SQL of your application without starting a database. Keep the queries in `.sql`
files, and keep a copy of the catalog next to them.

The two programs below are examples in the pgtk repository. Copy them into your project and change them as
you need, or run them from a copy of the repository.

## 1. Save the catalog

Run your migrations on a development database, then save its catalog with the
[snapshot](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-catalog/examples/snapshot.rs)
example:

```console
cargo run -p pgtk-catalog --features postgres,serde --example snapshot -- \
    save postgresql://postgres@localhost/app catalog.json
```

Commit `catalog.json`.

## 2. Check the queries

The [check_queries](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-analyze/examples/check_queries.rs)
example reads the catalog and each file:

```console
cargo run -p pgtk-analyze --example check_queries -- --catalog catalog.json queries/*.sql
```

It prints each error with the file, the line and an arrow to the problem. If a query fails, it exits with
status 1, and so does the job.

## 3. Keep the catalog up to date

If someone adds a migration and forgets to save the catalog, the check uses the old schema. Save the
catalog again in the same pull request as the migration. If your CI can start PostgreSQL for one job, let
that job run the migrations, save the catalog and compare it with the committed file.

## What the check misses

It doesn't run the queries, so it can't find errors that depend on data or permissions. It also can't see
SQL that your program puts together at run time.
