# How pgtk is tested

PostgreSQL has a regression suite of about 44,000 SQL statements, which covers its unusual syntax as
well as the common cases. pgtk runs the same statements through its own code and through PostgreSQL,
and compares the answers.

## The parser

The tests link PostgreSQL's own parser, built from its source code. Both parsers read each statement,
and both must accept it or both must reject it. This is repeated for PostgreSQL 14, 15, 16, 17, 18
and 19, with the parser from that version.

All 44,164 statements get the same answer on every version.

## Types and errors

For pgtk-analyze, the tests start a real PostgreSQL server and ask it to describe each statement.
The server returns the parameter types and result columns, or an error. pgtk-analyze has to return
the same types, names and source columns, or the same error code, message and position.

This is repeated for PostgreSQL 14 to 19. Each version runs the regression suite of its own release,
so the later versions have more statements.

| PostgreSQL | 14 | 15 | 16 | 17 | 18 | 19 |
|---|--:|--:|--:|--:|--:|--:|
| Same answer | 38,390 | 40,925 | 42,593 | 44,975 | 48,532 | 53,261 |
| Known difference | 505 | 631 | 742 | 791 | 863 | 1,011 |
| Not supported yet | 0 | 0 | 0 | 0 | 6 | 74 |
| Any other difference | 0 | 0 | 0 | 0 | 0 | 0 |
| Not compared | 68 | 214 | 242 | 246 | 264 | 297 |

Each known difference is recorded with its statement and its cause. In most of them, 738 of the
791 on PostgreSQL 17, the server rejects the text of a value, as in `'abc'::int`. pgtk doesn't read
values, so it accepts the query.

pgtk-analyze applies the rules of PostgreSQL 17 to 18 and 19. That gives a wrong answer for 64 statements
on [18](https://github.com/freshtonic/pgtk/issues/216) and 92 on
[19](https://github.com/freshtonic/pgtk/issues/217). Most of them use `old` and `new` in `RETURNING`.
On each version, one statement names a table in `pg_toast`, the internal schema that pgtk-catalog leaves out.

The statements that aren't compared use a psql variable whose value comes from running the script, such as
the result of an earlier query. Three contain a command that psql doesn't know.

## psql scripts

pgtk-psql is compared with the lexers of psql itself, which are also built from PostgreSQL's source.

## When an answer changes

The counts for each file and the known differences are stored in the repository. If one changes, the tests
fail, even when the new answer is better, so every change in behaviour is reviewed.

The [parser benchmark](../benchmarks/latest/) uses the same suite, and runs for each release of
pgtk-sql.
