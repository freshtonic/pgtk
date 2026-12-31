//! The generated PostgreSQL grammar of [pgtk-sql](https://docs.rs/pgtk-sql): the AST node
//! types, the tokens and the identifier folding that the grammar calls.
//!
//! Use pgtk-sql, which re-exports all of this crate. The grammar is a crate of its own so
//! that an edit to the hand-written code of pgtk-sql (the document interface, the
//! formatter, rejections) does not rerun recursa-codegen or recompile the generated
//! code (pgtk issue #177). Its public interface follows pgtk-sql and has no stability
//! promise of its own.

// rustdoc finds the auto traits of the generated types, which are deeply nested.
#![recursion_limit = "256"]
// The samplers that recursa 0.3.1 generates have a `match` that Clippy wants to be a `map`.
#![cfg_attr(feature = "plausible", allow(clippy::manual_map))]

// Keep the optional sampling recipe aligned with the facade capability.
#[cfg(feature = "plausible")]
recursa::grammar! {
    module = crate,
    arena_ast,
    // One name for each target version, in release order, mapped to the
    // cumulative `since-*` helper that already removes the element (ADR 0009,
    // ADR 0010). `pg14` is the baseline, which every build admits, so it takes
    // no feature.
    configurations(
        pg14,
        pg15 = feature("since-pg15"),
        pg16 = feature("since-pg16"),
        pg17 = feature("since-pg17"),
        pg18 = feature("since-pg18"),
        pg19 = feature("since-pg19"),
    ),
    derives(Plausible, Pretty, Requires, Visit, VisitMut),
    keyword_matching = ascii_insensitive,
    // Only the breaks that the `#[pretty]` hints put, the separators of a list
    // and the inside of parentheses can break a line. The space between two
    // tokens never breaks, so a long clause does not put each token on a line.
    pretty(breaks = hinted),
    diagrams,
    framing(island = ast::file::SqlDocumentItem, boundary = SEMI),
    // Only these get a start state and the generated `parse` methods; the document framing
    // island is one too. Every other node parses inside them.
    entry_points(ast::Statement, ast::shared::expr::Expr),
}

#[cfg(not(feature = "plausible"))]
recursa::grammar! {
    module = crate,
    arena_ast,
    // One name for each target version, in release order, mapped to the
    // cumulative `since-*` helper that already removes the element (ADR 0009,
    // ADR 0010). `pg14` is the baseline, which every build admits, so it takes
    // no feature.
    configurations(
        pg14,
        pg15 = feature("since-pg15"),
        pg16 = feature("since-pg16"),
        pg17 = feature("since-pg17"),
        pg18 = feature("since-pg18"),
        pg19 = feature("since-pg19"),
    ),
    derives(Pretty, Requires, Visit, VisitMut),
    keyword_matching = ascii_insensitive,
    // Only the breaks that the `#[pretty]` hints put, the separators of a list
    // and the inside of parentheses can break a line. The space between two
    // tokens never breaks, so a long clause does not put each token on a line.
    pretty(breaks = hinted),
    diagrams,
    framing(island = ast::file::SqlDocumentItem, boundary = SEMI),
    // Only these get a start state and the generated `parse` methods; the document framing
    // island is one too. Every other node parses inside them.
    entry_points(ast::Statement, ast::shared::expr::Expr),
}

pub mod ast;
pub mod ident;
pub mod tokens;
