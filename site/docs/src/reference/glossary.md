# Glossary

**Analysis.** The step after parsing, in which PostgreSQL looks up names and works out types. pgtk-analyze
does this step.

**Built-in catalog.** The catalog of a new, empty database that comes with pgtk-catalog. The API calls it a
fixture.

**Catalog.** A description of a database: its schemas, tables, types, functions and operators. PostgreSQL
keeps it in the tables of `pg_catalog`.

**Diagnostic.** An error from pgtk-analyze about a query that parses but isn't valid.

**Explanation.** What pgtk adds to an error from PostgreSQL, such as the nearest matching name.

**Handle.** A small value that stands for a table, type or function in one catalog.

**Known difference.** A statement for which pgtk-analyze gives a different answer from PostgreSQL, with a
recorded reason. The repository calls it a known divergence.

**Rejection.** An error from pgtk-sql about text that PostgreSQL's parser doesn't accept.

**Search path.** The list of schemas in which PostgreSQL looks for a name that has no schema.

**Session.** The prepared statements, cursors and custom settings that earlier statements created.

**Span.** A range of bytes in the source text.

**SQLSTATE.** The five-character code of a PostgreSQL error, such as `42703` for a column that doesn't exist.

**Target version.** The PostgreSQL version that the SQL will run on. In pgtk-sql it's fixed by the build, and
in pgtk-analyze you choose it for each analyzer.

**Wire protocol.** The messages that a PostgreSQL client and server exchange.
