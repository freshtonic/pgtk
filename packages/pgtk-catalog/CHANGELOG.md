# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.2](https://github.com/freshtonic/pgtk/compare/pgtk-catalog-v0.3.1...pgtk-catalog-v0.3.2) - 2027-01-02

### Other

- set the homepage of the published crates to pgtk.dev ([#284](https://github.com/freshtonic/pgtk/pull/284))

## [0.3.1](https://github.com/freshtonic/pgtk/compare/pgtk-catalog-v0.3.0...pgtk-catalog-v0.3.1) - 2026-12-31

### Other

- link each published crate to docs.rs from crates.io ([#277](https://github.com/freshtonic/pgtk/pull/277))

## [0.3.0](https://github.com/freshtonic/pgtk/compare/pgtk-catalog-v0.2.0...pgtk-catalog-v0.3.0) - 2026-12-28

### Added

- *(pgtk-analyze)* [**breaking**] report the errors of row-level security policies ([#250](https://github.com/freshtonic/pgtk/pull/250))

### Other

- name the new versions of the crates ([#243](https://github.com/freshtonic/pgtk/pull/243))

## [0.2.0](https://github.com/freshtonic/pgtk/compare/pgtk-catalog-v0.1.5...pgtk-catalog-v0.2.0) - 2026-12-28

### Added

- *(pgtk-analyze)* [**breaking**] make the remaining checks of parse analysis and the rewriter ([#232](https://github.com/freshtonic/pgtk/pull/232))

## [0.1.5](https://github.com/freshtonic/pgtk/compare/pgtk-catalog-v0.1.4...pgtk-catalog-v0.1.5) - 2026-12-27

### Other

- finish the website and correct the random statement figure ([#201](https://github.com/freshtonic/pgtk/pull/201))

## [0.1.4](https://github.com/freshtonic/pgtk/compare/pgtk-catalog-v0.1.3...pgtk-catalog-v0.1.4) - 2026-12-19

### Other

- run more integration tests under Buck2 ([#182](https://github.com/freshtonic/pgtk/pull/182))

## [0.1.3](https://github.com/freshtonic/pgtk/compare/pgtk-catalog-v0.1.2...pgtk-catalog-v0.1.3) - 2026-12-07

### Added

- *(pgtk-catalog)* decompress the Fixtures with pure-Rust ruzstd ([#156](https://github.com/freshtonic/pgtk/pull/156))

## [0.1.2](https://github.com/freshtonic/pgtk/compare/pgtk-catalog-v0.1.1...pgtk-catalog-v0.1.2) - 2026-12-02

### Added

- support PostgreSQL 19 with the pg19 feature and keep pg19-beta as its alias ([#148](https://github.com/freshtonic/pgtk/pull/148))

## [0.1.1](https://github.com/freshtonic/pgtk/compare/pgtk-catalog-v0.1.0...pgtk-catalog-v0.1.1) - 2026-11-02

### Fixed

- *(pgtk-catalog)* take the load time from the server, so that the Loader runs in wasm32

## [0.1.0](https://github.com/freshtonic/pgtk/releases/tag/pgtk-catalog-v0.1.0) - 2026-10-28

### Added

- *(pgtk-catalog)* [**breaking**] load PostgreSQL 18, and 19 beta with pg19-beta

### Fixed

- *(pgtk-catalog)* build the describe_schema example with the non-exhaustive enums

### Other

- *(pgtk-catalog)* add the describe_schema and snapshot examples, and a doc example for load_async
- put each README in the crate docs, turn on doctests, and add policy files and checks
- Add READMEs for the workspace and each crate, and configure release-plz
- Set up the agent docs for the monorepo layout
- Make the exported crates publishable
- Remove the nested CI workflows
- Run every test in cargo test --workspace
- Vendor PostgreSQL once, at vendor/postgres
- Build the pgtk crates with Buck2
- Integrate the imported crates as pgtk-* workspace members
