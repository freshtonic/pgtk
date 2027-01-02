# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.12.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.11.1...pgtk-sql-v0.12.0) - 2027-01-02

### Added

- *(pgtk-sql)* use recursa 0.3.4 and make only valid random statements ([#292](https://github.com/freshtonic/pgtk/pull/292))
- *(pgtk-sql)* [**breaking**] make refused OVERLAPS, RETURNS TABLE and aggregate forms unrepresentable

### Fixed

- *(pgtk-sql)* accept two spellings of one type in a VARIADIC ordered-set aggregate

### Other

- *(deps)* [**breaking**] use recursa 0.4.1 ([#300](https://github.com/freshtonic/pgtk/pull/300))
- *(pgtk-sql)* link to the blog posts about pgtk-sql ([#301](https://github.com/freshtonic/pgtk/pull/301))
- set the homepage of the published crates to pgtk.dev ([#284](https://github.com/freshtonic/pgtk/pull/284))

## [0.11.1](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.11.0...pgtk-sql-v0.11.1) - 2027-01-01

### Fixed

- *(pgtk-sql)* show the railroad diagrams on docs.rs again ([#281](https://github.com/freshtonic/pgtk/pull/281))

### Fixed

- the documentation on docs.rs shows the railroad diagram of each AST type again. They were
  missing since 0.5.0. To see them in your own build, use `cargo doc --features rustdoc-diagrams`.

## [0.11.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.10.0...pgtk-sql-v0.11.0) - 2026-12-31

### Added

- *(pgtk-sql)* [**breaking**] replace the arbitrary feature with plausible ([#278](https://github.com/freshtonic/pgtk/pull/278))

### Other

- *(pgtk-sql)* check each version against the regression suite of its own release ([#279](https://github.com/freshtonic/pgtk/pull/279))
- link each published crate to docs.rs from crates.io ([#277](https://github.com/freshtonic/pgtk/pull/277))

## [0.10.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.9.0...pgtk-sql-v0.10.0) - 2026-12-29

### Other

- *(deps)* [**breaking**] use recursa 0.3.0 ([#275](https://github.com/freshtonic/pgtk/pull/275))

## [0.9.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.8.0...pgtk-sql-v0.9.0) - 2026-12-29

### Fixed

- *(pgtk-sql)* report a second ORDER BY at its first expression ([#273](https://github.com/freshtonic/pgtk/pull/273))
- *(pgtk-sql)* [**breaking**] take only PostgreSQL's words in EXTRACT, LANGUAGE and utility options ([#271](https://github.com/freshtonic/pgtk/pull/271))
- *(pgtk-sql)* [**breaking**] refuse TIME and ORDINALITY as the first option of a role grant ([#270](https://github.com/freshtonic/pgtk/pull/270))
- *(pgtk-sql)* [**breaking**] refuse LIKE, IN and BETWEEN after an ESCAPE clause ([#267](https://github.com/freshtonic/pgtk/pull/267))
- *(pgtk-sql)* [**breaking**] refuse a type or function keyword as a table in FROM ([#268](https://github.com/freshtonic/pgtk/pull/268))
- *(pgtk-sql)* read the same words as names as PostgreSQL does ([#266](https://github.com/freshtonic/pgtk/pull/266))
- *(pgtk-sql)* [**breaking**] refuse a type or function keyword as a granted role or privilege ([#269](https://github.com/freshtonic/pgtk/pull/269))

### Other

- *(pgtk-sql)* compare each keyword in each position with PostgreSQL ([#272](https://github.com/freshtonic/pgtk/pull/272))
- *(pgtk-sql)* correct the known gaps and link an issue for each one ([#265](https://github.com/freshtonic/pgtk/pull/265))

## [0.8.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.7.0...pgtk-sql-v0.8.0) - 2026-12-28

### Added

- *(pgtk-sql)* [**breaking**] accept every form of gram.y that a comparison outside the suite found ([#256](https://github.com/freshtonic/pgtk/pull/256))

### Fixed

- *(pgtk-sql)* report PostgreSQL's position for IN OUT and SETOF arguments ([#258](https://github.com/freshtonic/pgtk/pull/258))
- *(pgtk-sql)* [**breaking**] accept the missing object kinds in COMMENT ON and ALTER EXTENSION ([#254](https://github.com/freshtonic/pgtk/pull/254))
- *(pgtk-sql)* [**breaking**] accept every aggregate signature in DROP and COMMENT ON AGGREGATE ([#253](https://github.com/freshtonic/pgtk/pull/253))
- *(pgtk-sql)* [**breaking**] give PostgreSQL's message for a JSON_TABLE path that is no string constant ([#248](https://github.com/freshtonic/pgtk/pull/248))

### Other

- correct the claims about parity and the regression suite ([#255](https://github.com/freshtonic/pgtk/pull/255))
- name the new versions of the crates ([#243](https://github.com/freshtonic/pgtk/pull/243))

## [0.7.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.6.0...pgtk-sql-v0.7.0) - 2026-12-28

### Added

- *(pgtk-sql)* [**breaking**] report the errors that PostgreSQL's grammar raises itself ([#237](https://github.com/freshtonic/pgtk/pull/237))
- *(pgtk-analyze)* answer as older servers do, and compare with PostgreSQL 14 to 19 ([#230](https://github.com/freshtonic/pgtk/pull/230))

### Other

- pgtk-proto and fingerprints are on crates.io ([#241](https://github.com/freshtonic/pgtk/pull/241))

## [0.6.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.5.0...pgtk-sql-v0.6.0) - 2026-12-27

### Added

- *(pgtk-analyze)* [**breaking**] model a failed transaction, and compare the statements the harness skipped ([#225](https://github.com/freshtonic/pgtk/pull/225))
- *(pgtk-sql)* [**breaking**] give the name of a column its own type ([#205](https://github.com/freshtonic/pgtk/pull/205))
- *(pgtk-sql)* fingerprint a statement without its constants ([#198](https://github.com/freshtonic/pgtk/pull/198))

### Fixed

- *(pgtk-sql)* [**breaking**] accept every COPY option value, Typename in DDL and FORMAT JSON after a query ([#227](https://github.com/freshtonic/pgtk/pull/227))
- *(pgtk-sql)* [**breaking**] refuse a reserved keyword in a parameter name ([#207](https://github.com/freshtonic/pgtk/pull/207))

### Other

- *(pgtk-sql)* explain how fingerprints work ([#202](https://github.com/freshtonic/pgtk/pull/202))
- finish the website and correct the random statement figure ([#201](https://github.com/freshtonic/pgtk/pull/201))
- publish a website for pgtk ([#196](https://github.com/freshtonic/pgtk/pull/196))
- *(pgtk-sql)* [**breaking**] hold both delimiters in each parenthesised AST node ([#194](https://github.com/freshtonic/pgtk/pull/194))
- *(pgtk-sql-grammar)* parse only statements and expressions ([#193](https://github.com/freshtonic/pgtk/pull/193))
- compile the grammar crates with 4 rustc front-end threads in Buck2 ([#192](https://github.com/freshtonic/pgtk/pull/192))
- move the generated pgtk-sql grammar into its own crate ([#191](https://github.com/freshtonic/pgtk/pull/191))

### Query fingerprints

`pgtk_sql::fingerprint::fingerprint` gives one value for all the statements that differ only in
their constants and their spelling, and `fingerprint_parsed` gives it for a parsed statement. The
values are pgtk's own: they are not those of `pg_stat_statements` or `pg_query`. The module
needs the `spans` feature. The new dependency is `siphasher`.

### Breaking changes

Each AST node that holds a `(` or a `[` now also holds its closing delimiter. The delimiters are
no longer fields, so code that names these types or fields must change:

- The marker types `ParenthesizedOpen`, `ParenthesizedClose`, `TypeModifierOpen`,
  `TypeModifierClose`, `FunctionCallOpen`, `FunctionCallClose`, `SubscriptOpen`,
  `SubscriptClose`, `SelectLParen`, `SelectRParen` and `TargetListClose` are gone, and so is each
  `open` and `close` field that had one of these types.
- `FunctionCallApplication` is an enum with one variant for each form of argument list: `Empty`,
  `Star`, `All`, `Distinct`, `LeadingVariadic`, `TrailingVariadic` and `Args`. It replaces
  `FunctionCallBody` and `FunctionCallStar`. `FunctionCallSuffix` holds it in `application`, in
  place of `open`, `body` and `close`.
- `f(a, VARIADIC b)` is `FunctionCallApplication::TrailingVariadic`, which holds a
  `FunctionTrailingVariadicArguments`. It was the `trailing_variadic` field of
  `FunctionOrdinaryArguments`.
- `FunctionTypedLiteralTail::args` is a `FunctionOrdinaryArguments`.
- `ParenthesizedExpr::expr` is a `ParenthesizedValue`, which dereferences to the boxed `Expr`.
- `SubqueryRef::query` is a boxed `SelectWithParens`.
- `DecoratedOperator` is a struct with the field `name`. It was an enum.
- The token kind `RPAREN_TYPED_LA` is gone. A `)` before a string literal is a plain `RPAREN`.

The name of a column in `COMMENT ON COLUMN`, `SECURITY LABEL ON COLUMN` and the `OWNED BY` of a
sequence is an `AnyColumnName`. It was an `AnyName`. A name of four parts
(`database.schema.table.column`) is its `Database` variant, and `SampleMode::Plausible` now samples it.

The name of a parameter in `SET`, `SHOW` and `RESET` is a `ParameterName`. It was an `AnyName`.
`ParameterName` and `ParameterNamePart` moved from `ast::utility::grant` to `ast::shared::names`, and
builds for PostgreSQL 14 have them too.

`TypeName` is gone. Every type name in DDL, such as `CreateOperatorClassStmt::datatype` and the two
types of a cast, is a `CastType`. The value of a `COPY` option is a `CopyGenericOptionArg` with the
variants `Default`, `Star`, `ParenList`, `Number` and `Word`, and a list of values is a
`CopyGenericOptionArgList`. `ExplainOptValue::Number` replaces `Numeric` and `Integer`.

The formatter puts the content of a call or of a parenthesis that is too wide for the line on its
own indented lines, with the `)` below it. Before, the arguments had no indentation.

A typed literal with an `ORDER BY` in its modifiers, such as `char(20 ORDER BY 1) 'x'`, now gets
PostgreSQL's message, "type modifier cannot have ORDER BY".

### Fixed

- `SET a.select = 1` is a syntax error, as it is in PostgreSQL. pgtk-sql accepted a reserved keyword
  after a dot in the name of a parameter in `SET`, `SHOW` and `RESET`.
- pgtk-sql rejected valid SQL in these places ([#226](https://github.com/freshtonic/pgtk/issues/226)):
  - `on`, `true`, `false` and a number with a sign as the value of a `COPY` option, and a string in
    a list of values
  - a number with a sign as the value of an `EXPLAIN` option
  - an array type, a type with modifiers and a type with a time zone in the DDL for operators,
    operator classes, aggregates, casts and transforms, as in `DROP CAST (int4[] AS my_type)`
  - `FORMAT JSON` after the query in `JSON_ARRAY(SELECT ... FORMAT JSON)`

## [0.5.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.4.0...pgtk-sql-v0.5.0) - 2026-12-19

### Fixed

- build pgtk-sql and pgtk-analyze for pg14 to pg16 again ([#188](https://github.com/freshtonic/pgtk/pull/188))

### Other

- *(deps)* bump recursa to 0.2.1 for the parser speed-ups ([#186](https://github.com/freshtonic/pgtk/pull/186))
- *(pgtk-sql)* [**breaking**] box the largest AST variants and rarely present fields ([#185](https://github.com/freshtonic/pgtk/pull/185))
- *(pgtk-sql)* count parse instructions with a fixed-pass flame mode ([#184](https://github.com/freshtonic/pgtk/pull/184))
- use recursa 0.2.0, which removes the Flat AST
- *(pgtk-analyze)* read the arena AST instead of the Flat AST
- *(pgtk-sql)* stop generating the Flat AST
- run more integration tests under Buck2 ([#182](https://github.com/freshtonic/pgtk/pull/182))
- compile the grammar crates incrementally in local Buck2 builds ([#181](https://github.com/freshtonic/pgtk/pull/181))

## [0.4.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.3.0...pgtk-sql-v0.4.0) - 2026-12-07

### Added

- *(pgtk-sql)* restore provenance-aware SQL and psql formatting ([#162](https://github.com/freshtonic/pgtk/pull/162))
- *(pgtk-sql)* a plausible sample does not choose a dotted name of four parts ([#159](https://github.com/freshtonic/pgtk/pull/159))
- [**breaking**] an optional miette feature for terminal output ([#166](https://github.com/freshtonic/pgtk/pull/166))
- [**breaking**] add the Explanation model and the first Explanations ([#164](https://github.com/freshtonic/pgtk/pull/164))
- [**breaking**] give each Rejection PostgreSQL's SQLSTATE, message and position ([#163](https://github.com/freshtonic/pgtk/pull/163))
- *(pgtk-sql-bench)* benchmark every parser on the full corpus and publish each release ([#161](https://github.com/freshtonic/pgtk/pull/161))

### Fixed

- *(pgtk-sql)* fix the release gate failures ([#170](https://github.com/freshtonic/pgtk/pull/170))
- *(pgtk-sql)* depend on recursa 0.1.10 and drop the CREATE RULE known failure ([#112](https://github.com/freshtonic/pgtk/pull/112)) ([#165](https://github.com/freshtonic/pgtk/pull/165))

### Other

- *(pgtk-sql)* mark the Flat AST experimental and unstable ([#169](https://github.com/freshtonic/pgtk/pull/169))

## [0.3.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.2.0...pgtk-sql-v0.3.0) - 2026-12-02

### Fixed

- *(pgtk-sql)* [**breaking**] lex CURRENT_SCHEMA as a type-function-name keyword
- *(pgtk-sql)* [**breaking**] refuse a type-function-name keyword in every ColId position
- *(pgtk-sql)* keep the flame bench out of a bare cargo bench

### Other

- *(pgtk-sql)* check more COLLATION FOR (...) COLLATE shapes against the oracle
- *(pgtk-sql)* check every DO item form from gram.y
- *(pgtk-sql)* add document-level flame workloads with a size sweep
- *(pgtk-sql)* describe the parse and flame benches as they run

## [0.2.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.1.1...pgtk-sql-v0.2.0) - 2026-12-02

### Added

- [**breaking**] make pg19 the default version feature ([#149](https://github.com/freshtonic/pgtk/pull/149))
- support PostgreSQL 19 with the pg19 feature and keep pg19-beta as its alias ([#148](https://github.com/freshtonic/pgtk/pull/148))

### Fixed

- *(pgtk-sql)* reject an unquoted current_schema in every ColId position ([#147](https://github.com/freshtonic/pgtk/pull/147))
- *(pgtk-sql)* give DO a list of Sconst bodies and LANGUAGE items ([#146](https://github.com/freshtonic/pgtk/pull/146))

### Other

- *(pgtk-sql)* accept a COLLATE clause after COLLATION FOR ([#145](https://github.com/freshtonic/pgtk/pull/145))

## [0.1.1](https://github.com/freshtonic/pgtk/compare/pgtk-sql-v0.1.0...pgtk-sql-v0.1.1) - 2026-11-02

### Added

- *(pgtk-sql)* lay out pretty-printed SQL with one clause on each line

## [0.1.0](https://github.com/freshtonic/pgtk/releases/tag/pgtk-sql-v0.1.0) - 2026-10-28

### Added

- *(pgtk-sql)* read U&"x" UESCAPE 'c' in each identifier position
- *(pgtk-psql)* end query buffers and read COPY data as psql does
- *(pgtk-sql)* add a recovering document parse
- *(pgtk-sql)* refuse what the gram.y action checks of #55 refuse
- *(pgtk-psql)* parse psql meta-commands, \set, \unset and \if blocks

### Fixed

- *(pgtk-sql)* take a `)` before a string literal in DISTINCT ON and RETURNING WITH
- *(pgtk-sql)* refuse an unquoted current_schema in the column-name lists
- *(pgtk-sql)* read UESCAPE as parser.c does, after a Unicode string only
- *(pgtk-sql)* refuse an unquoted current_schema in each ColId rule
- *(pgtk-sql)* refuse a U&"..." identifier with an incorrect escape
- *(pgtk-sql)* give the MERGE INSERT column list the items of INSERT
- *(pgtk-sql)* lex identifiers and dollar tags as scan.l, and verify E'...' bytes
- *(pgtk-sql)* parse the statements of a BEGIN ATOMIC routine body
- *(pgtk-psql)* continue an escape string over a newline as psql does
- *(pgtk-sql)* reject the 23 corpus statements that the strict check found
- *(pgtk-sql)* continue each string kind over a newline, and widen UESCAPE
- *(pgtk-sql)* give each gram.y Sconst every string spelling
- *(pgtk-sql)* parse OPERATOR(op) before a string literal
- *(pgtk-sql)* take only constants as CYCLE mark values
- *(pgtk-sql)* parse the POSITION haystack as a b_expr
- *(pgtk-sql)* keep the CYCLE values and the indirections of gram.y
- *(pgtk-sql)* end the indirection of a parenthesized value at a star
- *(pgtk-sql)* keep the window frame bounds that frame_extent keeps
- *(pgtk-sql)* keep rows, qualified names and the JSON_TABLE path to gram.y
- *(pgtk-sql)* match the column target in the migration_lint example
- *(pgtk-sql)* read a ) before a set operator as a plain )
- *(pgtk-sql)* read the WITH of an option list once
- *(pgtk-sql)* keep the ALTER and utility statement forms of gram.y
- *(pgtk-sql)* keep the CREATE statement forms of gram.y
- *(pgtk-sql)* reject the statements that a gram.y action rejects
- *(pgtk-sql)* parse a `)` before a set operator after ONLY and in GROUP BY
- *(pgtk-sql)* reject an empty JSON_TABLE column list
- *(pgtk-sql)* accept only the narrower forms gram.y wants in some places
- *(pgtk-sql)* keep lists and one-time clauses to the cardinality of gram.y
- *(pgtk-sql)* keep type names to the forms of gram.y Typename
- *(pgtk-sql)* give qualified_name, any_name and name_list their own types
- *(pgtk-sql)* reject the function and operator signatures that gram.y rejects
- *(pgtk-sql)* reject the role specifications that gram.y rejects
- *(pgtk-sql)* accept only SCONST where gram.y wants Sconst
- *(pgtk-sql)* do not start a sampled dollar-quote tag with a digit

### Other

- remove the legacy import provenance check
- *(pgtk-sql)* run the Arbitrary round trip at pg19-beta again
- *(pgtk-sql)* ignore the Arbitrary round trip at pg19-beta
- *(pgtk-sql)* gate the strict tests of 15, 16 and 17 syntax by version
- *(pgtk-sql)* frame each recovering window with frame_window
- *(pgtk-sql)* run the BEGIN ATOMIC island test
- *(pgtk-analyze)* replay psql's submissions in the oracle harness
- *(pgtk-sql)* do not link the private UTF-8 check from sconst_bytes
- *(pgtk-sql)* check psql's submissions against the oracle, not the legacy ranges
- *(pgtk-sql)* check each Iconst position against the oracle at the int32 edges
- *(pgtk-sql)* fail each statement that the oracle rejects and pgtk-sql accepts
- *(pgtk-sql)* count the POSITION and CYCLE embedded tests
- *(pgtk-sql)* remove the round-trip entries of #60 and #61
- *(pgtk-sql)* count each multiple-clause check of insertSelectOptions under #55
- define Rejection, Explanation and the recovering parse in the glossaries
- *(pgtk-sql)* add the parse, version_check and migration_lint examples, and doc examples for Statement and parse_sql
- state the measured validity of Arbitrary statements
- *(pgtk-sql)* add the Arbitrary round trip, checked against the PostgreSQL oracle
- put each README in the crate docs, turn on doctests, and add policy files and checks
- Add READMEs for the workspace and each crate, and configure release-plz
- Use recursa 0.1.1
- Fix the two rustdoc warnings, and check the docs in CI
- Cancel superseded pull request runs, and cite pgtk-sql AGENTS.md
- Retire the pg-sql migration record
- Set up the agent docs for the monorepo layout
- Make every package pass cargo fmt and clippy
- Document the build-override profile for pgtk-sql users
- Make the exported crates publishable
- Fix the import provenance verifier for the pgtk layout
- Remove the nested CI workflows
- Vendor PostgreSQL once, at vendor/postgres
- Build the pgtk crates with Buck2
- Integrate the imported crates as pgtk-* workspace members
