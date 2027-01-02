# How pgtk is tested

PostgreSQL has a regression suite of SQL scripts, which covers its unusual syntax as well as the common
cases. pgtk runs the same statements through its own code and through PostgreSQL, and compares the
answers. The suite tests PostgreSQL's behaviour and doesn't use every form of its grammar, so a perfect
score isn't proof for all SQL.

## The parser

The tests link PostgreSQL's own parser, built from its source code. Both parsers read each statement,
and both must accept it or both must reject it. When they accept it, pgtk-sql also prints its tree as
SQL, and PostgreSQL has to make the same tree from that text as from the original. This is repeated for
PostgreSQL 14, 15, 16, 17, 18 and 19, with the parser from that version.

Each version runs the regression suite of its own release, as psql sends it to the server:

| PostgreSQL | 14 | 15 | 16 | 17 | 18 | 19 |
|---|--:|--:|--:|--:|--:|--:|
| Scripts | 225 | 219 | 222 | 227 | 233 | 245 |
| Same answer | 39,613 | 42,022 | 43,793 | 46,224 | 49,859 | 54,804 |
| Different answer | 0 | 0 | 0 | 0 | 0 | 0 |
| Not compared | 77 | 223 | 251 | 255 | 301 | 334 |

Of the queries that aren't compared, most need a variable that is only known when the script runs. The
others are empty, or hold text that reads as an unknown psql command.

Each version also reads the 44,178 statements of PostgreSQL 17.9's suite. An older parser must reject the newer
syntax in them, and its own suite has none.

Other statements can still differ, so we also compare the two parsers outside the suite. One test puts each
keyword in each of about 260 places that take a name or an option, which makes more than 130,000 statements for
each version. We also generated statements from PostgreSQL's own grammar files. In December 2026 these found
some differences in both directions. All of them are fixed, and we know of no other.
[What PostgreSQL's tests don't test](https://underspecified.dev/posts/what-postgresqls-tests-dont-test.html) has examples of SQL that
the suite doesn't use.

## Types and errors

For pgtk-analyze, the tests start a real PostgreSQL server and ask it to describe each statement.
The server returns the parameter types and result columns, or an error. pgtk-analyze has to return
the same types, names and source columns, or the same error code, message and position.

This is repeated for PostgreSQL 14 to 19. Each version runs the regression suite of its own release,
so the later versions have more statements.

| PostgreSQL | 14 | 15 | 16 | 17 | 18 | 19 |
|---|--:|--:|--:|--:|--:|--:|
| Same answer | 38,489 | 41,179 | 42,879 | 45,264 | 48,913 | 53,772 |
| Known difference | 462 | 579 | 686 | 736 | 741 | 862 |
| Not supported yet | 0 | 0 | 0 | 0 | 0 | 0 |
| Any other difference | 0 | 0 | 0 | 0 | 0 | 0 |
| Not compared | 12 | 12 | 12 | 12 | 12 | 10 |

Each known difference is recorded with its statement and its cause. In most of them, 733 of the
736 on PostgreSQL 17, the server rejects the text of a value, as in `'abc'::int`. By default pgtk doesn't
check values, so it accepts the query.

On each version, one to five statements name a table in `pg_toast`, the internal schema that pgtk-catalog leaves out.

Many scripts depend on what the server answers, because psql can put the result of a query into a variable.
The tests run each script as psql does, so they compare these statements too. Up to 12 aren't
compared. Ten need the number of a file that psql uploads itself, with its `\lo_import` command. The other two,
up to PostgreSQL 18, have backslashes in strings, and the tests take these for psql commands.

## psql scripts

pgtk-psql is compared with the lexers of psql itself, which are also built from PostgreSQL's source. Both
read 225 of the 226 scripts of PostgreSQL 17.9 and about 150 short ones written for the purpose. The last script
isn't UTF-8. All but 7 agree on PostgreSQL 17 to 19, 8 differ on 15 and 16, and 32 on 14. Each of these has
a command that this version of psql doesn't know. psql drops the rest of its line, and pgtk-psql keeps the
text so that you get an error.

## When an answer changes

The counts for each file and the known differences are stored in the repository. If one changes, the tests
fail, even when the new answer is better, so every change in behaviour is reviewed.

The [parser benchmark](../benchmarks/latest/) times 43,122 statements from the same scripts, and runs for each release of
pgtk-sql.
