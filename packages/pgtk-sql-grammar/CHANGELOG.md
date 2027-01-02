# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.11.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-grammar-v0.10.1...pgtk-sql-grammar-v0.11.0) - 2027-01-02

### Added

- *(pgtk-sql-xtask)* show the official PostgreSQL descriptions on the grammar pages ([#298](https://github.com/freshtonic/pgtk/pull/298))
- *(pgtk-sql-xtask)* draw the SQL grammar as railroad pages ([#293](https://github.com/freshtonic/pgtk/pull/293))
- *(pgtk-sql)* use recursa 0.3.4 and make only valid random statements ([#292](https://github.com/freshtonic/pgtk/pull/292))
- *(pgtk-sql)* [**breaking**] make refused OVERLAPS, RETURNS TABLE and aggregate forms unrepresentable

### Fixed

- *(pgtk-sql)* accept two spellings of one type in a VARIADIC ordered-set aggregate

### Other

- *(deps)* [**breaking**] use recursa 0.4.1 ([#300](https://github.com/freshtonic/pgtk/pull/300))
- show the docs.rs build status in the remaining READMEs ([#299](https://github.com/freshtonic/pgtk/pull/299))
- set the homepage of the published crates to pgtk.dev ([#284](https://github.com/freshtonic/pgtk/pull/284))

## [0.10.1](https://github.com/freshtonic/pgtk/compare/pgtk-sql-grammar-v0.10.0...pgtk-sql-grammar-v0.10.1) - 2027-01-01

### Fixed

- *(pgtk-sql)* show the railroad diagrams on docs.rs again ([#281](https://github.com/freshtonic/pgtk/pull/281))

### Fixed

- the `rustdoc-diagrams` feature puts the railroad diagrams in the documentation of a crate
  that re-exports the grammar.

## [0.10.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-grammar-v0.9.0...pgtk-sql-grammar-v0.10.0) - 2026-12-31

### Added

- *(pgtk-sql)* [**breaking**] replace the arbitrary feature with plausible ([#278](https://github.com/freshtonic/pgtk/pull/278))

### Other

- link each published crate to docs.rs from crates.io ([#277](https://github.com/freshtonic/pgtk/pull/277))

## [0.9.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-grammar-v0.8.0...pgtk-sql-grammar-v0.9.0) - 2026-12-29

### Other

- *(deps)* [**breaking**] use recursa 0.3.0 ([#275](https://github.com/freshtonic/pgtk/pull/275))

## [0.8.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-grammar-v0.7.0...pgtk-sql-grammar-v0.8.0) - 2026-12-29

### Fixed

- *(pgtk-sql)* [**breaking**] take only PostgreSQL's words in EXTRACT, LANGUAGE and utility options ([#271](https://github.com/freshtonic/pgtk/pull/271))
- *(pgtk-sql)* [**breaking**] refuse TIME and ORDINALITY as the first option of a role grant ([#270](https://github.com/freshtonic/pgtk/pull/270))
- *(pgtk-sql)* [**breaking**] refuse LIKE, IN and BETWEEN after an ESCAPE clause ([#267](https://github.com/freshtonic/pgtk/pull/267))
- *(pgtk-sql)* [**breaking**] refuse a type or function keyword as a table in FROM ([#268](https://github.com/freshtonic/pgtk/pull/268))
- *(pgtk-sql)* read the same words as names as PostgreSQL does ([#266](https://github.com/freshtonic/pgtk/pull/266))
- *(pgtk-sql)* [**breaking**] refuse a type or function keyword as a granted role or privilege ([#269](https://github.com/freshtonic/pgtk/pull/269))

## [0.7.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-grammar-v0.6.0...pgtk-sql-grammar-v0.7.0) - 2026-12-28

### Added

- *(pgtk-sql)* [**breaking**] accept every form of gram.y that a comparison outside the suite found ([#256](https://github.com/freshtonic/pgtk/pull/256))

### Fixed

- *(pgtk-sql)* [**breaking**] accept the missing object kinds in COMMENT ON and ALTER EXTENSION ([#254](https://github.com/freshtonic/pgtk/pull/254))
- *(pgtk-sql)* [**breaking**] accept every aggregate signature in DROP and COMMENT ON AGGREGATE ([#253](https://github.com/freshtonic/pgtk/pull/253))
- *(pgtk-sql)* [**breaking**] give PostgreSQL's message for a JSON_TABLE path that is no string constant ([#248](https://github.com/freshtonic/pgtk/pull/248))

## [0.6.0](https://github.com/freshtonic/pgtk/compare/pgtk-sql-grammar-v0.5.0...pgtk-sql-grammar-v0.6.0) - 2026-12-28

### Added

- *(pgtk-sql)* [**breaking**] report the errors that PostgreSQL's grammar raises itself ([#237](https://github.com/freshtonic/pgtk/pull/237))
- *(pgtk-analyze)* [**breaking**] let a caller check the text of literals ([#235](https://github.com/freshtonic/pgtk/pull/235))
- *(pgtk-analyze)* answer as older servers do, and compare with PostgreSQL 14 to 19 ([#230](https://github.com/freshtonic/pgtk/pull/230))

## [0.5.0](https://github.com/freshtonic/pgtk/releases/tag/pgtk-sql-grammar-v0.5.0) - 2026-12-27

### Added

- *(pgtk-sql)* [**breaking**] give the name of a column its own type ([#205](https://github.com/freshtonic/pgtk/pull/205))

### Fixed

- *(pgtk-sql)* [**breaking**] accept every COPY option value, Typename in DDL and FORMAT JSON after a query ([#227](https://github.com/freshtonic/pgtk/pull/227))
- *(pgtk-sql)* [**breaking**] refuse a reserved keyword in a parameter name ([#207](https://github.com/freshtonic/pgtk/pull/207))

### Other

- *(pgtk-sql)* [**breaking**] hold both delimiters in each parenthesised AST node ([#194](https://github.com/freshtonic/pgtk/pull/194))
- *(pgtk-sql-grammar)* parse only statements and expressions ([#193](https://github.com/freshtonic/pgtk/pull/193))
- compile the grammar crates with 4 rustc front-end threads in Buck2 ([#192](https://github.com/freshtonic/pgtk/pull/192))
- move the generated pgtk-sql grammar into its own crate ([#191](https://github.com/freshtonic/pgtk/pull/191))
