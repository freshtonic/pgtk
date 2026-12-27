# Design decisions

## Do what PostgreSQL does, even when it's odd

If PostgreSQL accepts a strange statement, pgtk accepts it, and if an error message is unhelpful, pgtk
returns the same message. A tool that is stricter or more lenient than the server gives wrong answers.
Extra help goes in a separate explanation, so you can always tell the two apart.

## One PostgreSQL version for each build of the parser

The syntax tree has different fields in different versions. With a feature for each version, the compiler
knows which fields exist. The drawback is that one program can't contain two parsers, and that Cargo stops
the build if two crates disagree. [More about the choice](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-sql/docs/adr/0009-select-one-target-version-per-build.md).

pgtk-catalog has one build for all versions, because a table or a type has the same shape in each of them.

## Errors in values are optional

PostgreSQL rejects `'abc'::int` during analysis, because it converts the text at that moment. To do the
same for every type, pgtk would need the input rules of types from extensions too, and some rules depend on
settings such as `DateStyle`. So pgtk-analyze
[checks no value by default](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-analyze/docs/adr/0002-literal-text-is-never-validated-by-the-crate.md),
which causes most of its known differences. It has an
[optional check](analyze/errors.md#check-the-values) for types whose rules need only the text.

## The catalog leaves out storage

pgtk-catalog keeps what decides the meaning of a query. It drops details such as the byte size of a type,
which PostgreSQL needs to store data. New PostgreSQL versions often change those details, and the API
doesn't have to change with them.

## No insecure defaults in the protocol

pgtk-proto makes you choose encryption and authentication each time.
[A default would hide the choice](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-proto/docs/adr/0004-explicit-security-policies.md)
from people who review the code.

The repository has the full records for
[pgtk-sql](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-sql/docs/adr), [pgtk-catalog](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-catalog/docs/adr),
[pgtk-analyze](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-analyze/docs/adr) and [pgtk-proto](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-proto/docs/adr).
