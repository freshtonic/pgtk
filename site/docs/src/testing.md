# How pgtk is tested

PostgreSQL has a regression suite of about 44,000 SQL statements, which covers its unusual syntax as
well as the common cases. pgtk runs the same statements through its own code and through PostgreSQL,
and compares the answers.

## The parser

The tests link PostgreSQL's own parser, built from its source code. Both parsers read each statement,
and both must accept it or both must reject it. This is repeated for PostgreSQL 14, 15, 16, 17, 18
and 19, with the parser from that version.

All 44,132 statements get the same answer on every version.

## Types and errors

For pgtk-analyze, the tests start a real PostgreSQL 17 server and ask it to describe each statement.
The server returns the parameter types and result columns, or an error. pgtk-analyze has to return
the same types, names and source columns, or the same error code, message and position.

| Result | Statements |
|---|--:|
| Same answer | 42,516 |
| Known difference | 773 |
| Any other difference | 0 |
| Not compared | 687 |

A known difference is usually an error that PostgreSQL raises after type checking. For example, it
rejects `'abc'::int` when it reads the value. pgtk doesn't read values, so it accepts the query.

The statements that aren't compared include psql commands, text that the parser rejects, and
statements in a transaction that has already failed.

## psql scripts

pgtk-psql is compared with the lexers of psql itself, which are also built from PostgreSQL's source.

## When an answer changes

The counts for each file are stored in the repository. If one changes, the tests fail, even when the
new answer is better, so every change in behaviour is reviewed.

The [parser benchmark](../benchmarks/latest/) uses the same suite, and runs for each release of
pgtk-sql.
