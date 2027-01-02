# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.12.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.11.1...pgtk-analyze-v0.12.0) - 2027-01-02

### Added

- *(pgtk-sql)* [**breaking**] make refused OVERLAPS, RETURNS TABLE and aggregate forms unrepresentable

### Other

- *(deps)* [**breaking**] use recursa 0.4.1 ([#300](https://github.com/freshtonic/pgtk/pull/300))
- set the homepage of the published crates to pgtk.dev ([#284](https://github.com/freshtonic/pgtk/pull/284))

## [0.11.1](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.11.0...pgtk-analyze-v0.11.1) - 2027-01-01

### Other

- updated the following local packages: pgtk-sql

## [0.11.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.10.0...pgtk-analyze-v0.11.0) - 2026-12-31

### Other

- [**breaking**] use pgtk-sql 0.11
- link each published crate to docs.rs from crates.io ([#277](https://github.com/freshtonic/pgtk/pull/277))

## [0.10.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.9.0...pgtk-analyze-v0.10.0) - 2026-12-29

### Other

- update Cargo.toml dependencies

## [0.9.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.8.0...pgtk-analyze-v0.9.0) - 2026-12-29

### Fixed

- *(pgtk-sql)* [**breaking**] take only PostgreSQL's words in EXTRACT, LANGUAGE and utility options ([#271](https://github.com/freshtonic/pgtk/pull/271))
- *(pgtk-sql)* [**breaking**] refuse LIKE, IN and BETWEEN after an ESCAPE clause ([#267](https://github.com/freshtonic/pgtk/pull/267))
- *(pgtk-sql)* [**breaking**] refuse a type or function keyword as a table in FROM ([#268](https://github.com/freshtonic/pgtk/pull/268))

### Other

- *(pgtk-sql)* compare each keyword in each position with PostgreSQL ([#272](https://github.com/freshtonic/pgtk/pull/272))

## [0.8.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.7.0...pgtk-analyze-v0.8.0) - 2026-12-28

### Added

- *(pgtk-sql)* [**breaking**] accept every form of gram.y that a comparison outside the suite found ([#256](https://github.com/freshtonic/pgtk/pull/256))
- *(pgtk-analyze)* check arrays, jsonpath and the smaller types in BuiltinLiterals ([#251](https://github.com/freshtonic/pgtk/pull/251))
- *(pgtk-analyze)* [**breaking**] report the errors of row-level security policies ([#250](https://github.com/freshtonic/pgtk/pull/250))
- *(pgtk-analyze)* check dates, times and intervals in BuiltinLiterals ([#249](https://github.com/freshtonic/pgtk/pull/249))

### Fixed

- *(pgtk-sql)* report PostgreSQL's position for IN OUT and SETOF arguments ([#258](https://github.com/freshtonic/pgtk/pull/258))
- *(pgtk-analyze)* tell the columns of a subquery from those of the query around it ([#252](https://github.com/freshtonic/pgtk/pull/252))
- *(pgtk-sql)* [**breaking**] give PostgreSQL's message for a JSON_TABLE path that is no string constant ([#248](https://github.com/freshtonic/pgtk/pull/248))

### Other

- correct the claims about parity and the regression suite ([#255](https://github.com/freshtonic/pgtk/pull/255))

## [0.7.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.6.0...pgtk-analyze-v0.7.0) - 2026-12-28

### Added

- *(pgtk-sql)* [**breaking**] report the errors that PostgreSQL's grammar raises itself ([#237](https://github.com/freshtonic/pgtk/pull/237))
- *(pgtk-analyze)* add built-in checks of literals ([#236](https://github.com/freshtonic/pgtk/pull/236))
- *(pgtk-analyze)* [**breaking**] let a caller check the text of literals ([#235](https://github.com/freshtonic/pgtk/pull/235))
- *(pgtk-analyze)* apply the rules of PostgreSQL 19 ([#234](https://github.com/freshtonic/pgtk/pull/234))
- *(pgtk-analyze)* apply the rules of PostgreSQL 18 ([#233](https://github.com/freshtonic/pgtk/pull/233))
- *(pgtk-analyze)* [**breaking**] make the remaining checks of parse analysis and the rewriter ([#232](https://github.com/freshtonic/pgtk/pull/232))
- *(pgtk-analyze)* answer as older servers do, and compare with PostgreSQL 14 to 19 ([#230](https://github.com/freshtonic/pgtk/pull/230))

### Fixed

- *(pgtk-analyze)* correct the wrong answers for PostgreSQL 14 to 17 ([#231](https://github.com/freshtonic/pgtk/pull/231))

### Other

- *(pgtk-analyze)* run the scripts of the corpus as psql does ([#238](https://github.com/freshtonic/pgtk/pull/238))

## [0.6.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.5.0...pgtk-analyze-v0.6.0) - 2026-12-27

### Added

- *(pgtk-analyze)* [**breaking**] model a failed transaction, and compare the statements the harness skipped ([#225](https://github.com/freshtonic/pgtk/pull/225))

### Fixed

- *(pgtk-sql)* [**breaking**] refuse a reserved keyword in a parameter name ([#207](https://github.com/freshtonic/pgtk/pull/207))

### Other

- *(pgtk-analyze)* pin each known difference by statement and cause ([#222](https://github.com/freshtonic/pgtk/pull/222))
- finish the website and correct the random statement figure ([#201](https://github.com/freshtonic/pgtk/pull/201))
- publish a website for pgtk ([#196](https://github.com/freshtonic/pgtk/pull/196))
- *(pgtk-sql)* [**breaking**] hold both delimiters in each parenthesised AST node ([#194](https://github.com/freshtonic/pgtk/pull/194))

## [0.5.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.4.0...pgtk-analyze-v0.5.0) - 2026-12-19

### Fixed

- build pgtk-sql and pgtk-analyze for pg14 to pg16 again ([#188](https://github.com/freshtonic/pgtk/pull/188))

### Other

- *(pgtk-sql)* [**breaking**] box the largest AST variants and rarely present fields ([#185](https://github.com/freshtonic/pgtk/pull/185))
- use recursa 0.2.0, which removes the Flat AST
- *(pgtk-analyze)* read the arena AST instead of the Flat AST

## [0.4.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.3.0...pgtk-analyze-v0.4.0) - 2026-12-07

### Added

- *(pgtk-analyze)* explain undefined functions and type mismatches ([#167](https://github.com/freshtonic/pgtk/pull/167))
- [**breaking**] an optional miette feature for terminal output ([#166](https://github.com/freshtonic/pgtk/pull/166))
- [**breaking**] add the Explanation model and the first Explanations ([#164](https://github.com/freshtonic/pgtk/pull/164))
- [**breaking**] give each Rejection PostgreSQL's SQLSTATE, message and position ([#163](https://github.com/freshtonic/pgtk/pull/163))
- *(pgtk-analyze)* add the Utility Check for the object names of utility statements ([#158](https://github.com/freshtonic/pgtk/pull/158))

## [0.3.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.2.0...pgtk-analyze-v0.3.0) - 2026-12-02

### Fixed

- *(pgtk-sql)* [**breaking**] lex CURRENT_SCHEMA as a type-function-name keyword
- *(pgtk-sql)* [**breaking**] refuse a type-function-name keyword in every ColId position

## [0.2.0](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.1.1...pgtk-analyze-v0.2.0) - 2026-12-02

### Added

- [**breaking**] make pg19 the default version feature ([#149](https://github.com/freshtonic/pgtk/pull/149))
- support PostgreSQL 19 with the pg19 feature and keep pg19-beta as its alias ([#148](https://github.com/freshtonic/pgtk/pull/148))

### Fixed

- *(pgtk-sql)* reject an unquoted current_schema in every ColId position ([#147](https://github.com/freshtonic/pgtk/pull/147))

## [0.1.1](https://github.com/freshtonic/pgtk/compare/pgtk-analyze-v0.1.0...pgtk-analyze-v0.1.1) - 2026-11-02

### Other

- update Cargo.toml dependencies

## [0.1.0](https://github.com/freshtonic/pgtk/releases/tag/pgtk-analyze-v0.1.0) - 2026-10-28

### Added

- *(pgtk-sql)* read U&"x" UESCAPE 'c' in each identifier position
- *(pgtk-sql)* refuse what the gram.y action checks of #55 refuse
- *(pgtk-psql)* parse psql meta-commands, \set, \unset and \if blocks
- *(pgtk-catalog)* [**breaking**] load PostgreSQL 18, and 19 beta with pg19-beta

### Fixed

- *(pgtk-analyze)* build at pg14 and pg15 again
- *(pgtk-sql)* refuse a U&"..." identifier with an incorrect escape
- *(pgtk-sql)* give the MERGE INSERT column list the items of INSERT
- *(pgtk-sql)* reject the 23 corpus statements that the strict check found
- *(pgtk-sql)* continue each string kind over a newline, and widen UESCAPE
- *(pgtk-sql)* give each gram.y Sconst every string spelling
- *(pgtk-sql)* parse OPERATOR(op) before a string literal
- *(pgtk-sql)* keep the CYCLE values and the indirections of gram.y
- *(pgtk-sql)* end the indirection of a parenthesized value at a star
- *(pgtk-sql)* keep the window frame bounds that frame_extent keeps
- *(pgtk-sql)* keep rows, qualified names and the JSON_TABLE path to gram.y
- *(pgtk-sql)* keep the ALTER and utility statement forms of gram.y
- *(pgtk-sql)* keep the CREATE statement forms of gram.y
- *(pgtk-sql)* reject the statements that a gram.y action rejects
- *(pgtk-sql)* parse a `)` before a set operator after ONLY and in GROUP BY
- *(pgtk-sql)* reject an empty JSON_TABLE column list
- *(pgtk-sql)* accept only the narrower forms gram.y wants in some places
- *(pgtk-sql)* keep lists and one-time clauses to the cardinality of gram.y
- *(pgtk-sql)* keep type names to the forms of gram.y Typename
- *(pgtk-sql)* give qualified_name, any_name and name_list their own types

### Other

- *(pgtk-analyze)* replay psql's submissions in the oracle harness
- define Rejection, Explanation and the recovering parse in the glossaries
- *(pgtk-analyze)* pin the corpus statements that pgtk-sql now rejects
- *(pgtk-analyze)* pin the event trigger argument that pgtk-sql now rejects
- *(pgtk-analyze)* add the describe, check_queries and target_version examples, and doc examples for the Analyzer
- put each README in the crate docs, turn on doctests, and add policy files and checks
- Add READMEs for the workspace and each crate, and configure release-plz
- Use recursa 0.1.1
- Document the build-override profile for pgtk-sql users
- Make the exported crates publishable
- Run every test in cargo test --workspace
- Vendor PostgreSQL once, at vendor/postgres
- Build the pgtk crates with Buck2
- Integrate the imported crates as pgtk-* workspace members
