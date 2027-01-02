# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.9.0](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.8.1...pgtk-psql-v0.9.0) - 2027-01-02

### Other

- [**breaking**] use pgtk-sql 0.12 and recursa 0.4.1 ([#300](https://github.com/freshtonic/pgtk/pull/300))
- set the homepage of the published crates to pgtk.dev ([#284](https://github.com/freshtonic/pgtk/pull/284))

## [0.8.1](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.8.0...pgtk-psql-v0.8.1) - 2027-01-01

### Other

- updated the following local packages: pgtk-sql

## [0.8.0](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.7.0...pgtk-psql-v0.8.0) - 2026-12-31

### Other

- [**breaking**] use pgtk-sql 0.11
- *(pgtk-sql)* check each version against the regression suite of its own release ([#279](https://github.com/freshtonic/pgtk/pull/279))
- link each published crate to docs.rs from crates.io ([#277](https://github.com/freshtonic/pgtk/pull/277))

## [0.7.0](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.6.0...pgtk-psql-v0.7.0) - 2026-12-29

### Other

- *(deps)* [**breaking**] use recursa 0.3.0 ([#275](https://github.com/freshtonic/pgtk/pull/275))

## [0.6.0](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.5.0...pgtk-psql-v0.6.0) - 2026-12-29

### Other

- updated the following local packages: pgtk-sql

## [0.5.0](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.4.0...pgtk-psql-v0.5.0) - 2026-12-28

### Other

- updated the following local packages: pgtk-sql

## [0.4.0](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.3.0...pgtk-psql-v0.4.0) - 2026-12-28

### Added

- *(pgtk-analyze)* answer as older servers do, and compare with PostgreSQL 14 to 19 ([#230](https://github.com/freshtonic/pgtk/pull/230))

### Other

- *(pgtk-analyze)* run the scripts of the corpus as psql does ([#238](https://github.com/freshtonic/pgtk/pull/238))

## [0.3.0](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.2.3...pgtk-psql-v0.3.0) - 2026-12-27

### Added

- *(pgtk-analyze)* [**breaking**] model a failed transaction, and compare the statements the harness skipped ([#225](https://github.com/freshtonic/pgtk/pull/225))

### Other

- finish the website and correct the random statement figure ([#201](https://github.com/freshtonic/pgtk/pull/201))
- compile the grammar crates with 4 rustc front-end threads in Buck2 ([#192](https://github.com/freshtonic/pgtk/pull/192))

## [0.2.3](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.2.2...pgtk-psql-v0.2.3) - 2026-12-19

### Other

- run more integration tests under Buck2 ([#182](https://github.com/freshtonic/pgtk/pull/182))
- compile the grammar crates incrementally in local Buck2 builds ([#181](https://github.com/freshtonic/pgtk/pull/181))

## [0.2.2](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.2.1...pgtk-psql-v0.2.2) - 2026-12-07

### Added

- *(pgtk-sql)* restore provenance-aware SQL and psql formatting ([#162](https://github.com/freshtonic/pgtk/pull/162))

### Fixed

- *(pgtk-sql)* fix the release gate failures ([#170](https://github.com/freshtonic/pgtk/pull/170))

## [0.2.1](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.2.0...pgtk-psql-v0.2.1) - 2026-12-02

### Other

- update Cargo.toml dependencies

## [0.2.0](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.1.1...pgtk-psql-v0.2.0) - 2026-12-02

### Added

- [**breaking**] make pg19 the default version feature ([#149](https://github.com/freshtonic/pgtk/pull/149))
- support PostgreSQL 19 with the pg19 feature and keep pg19-beta as its alias ([#148](https://github.com/freshtonic/pgtk/pull/148))

## [0.1.1](https://github.com/freshtonic/pgtk/compare/pgtk-psql-v0.1.0...pgtk-psql-v0.1.1) - 2026-11-02

### Other

- update Cargo.toml dependencies

## [0.1.0](https://github.com/freshtonic/pgtk/releases/tag/pgtk-psql-v0.1.0) - 2026-10-28

### Added

- *(pgtk-psql)* end query buffers and read COPY data as psql does
- *(pgtk-psql)* parse psql meta-commands, \set, \unset and \if blocks

### Fixed

- *(pgtk-sql)* lex identifiers and dollar tags as scan.l, and verify E'...' bytes
- *(pgtk-psql)* continue an escape string over a newline as psql does

### Other

- *(pgtk-sql)* check psql's submissions against the oracle, not the legacy ranges
- put each README in the crate docs, turn on doctests, and add policy files and checks
- Add READMEs for the workspace and each crate, and configure release-plz
- Make every package pass cargo fmt and clippy
- Make the exported crates publishable
- Vendor PostgreSQL once, at vendor/postgres
- Build the pgtk crates with Buck2
- Integrate the imported crates as pgtk-* workspace members
