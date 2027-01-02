//! DECLARE cursor — see `cursor/fetch.rs` for FETCH/MOVE/CLOSE.

// --- Cursor operations ---

recursa::ast_node! {
    /// A single cursor option in `DECLARE ... cursor_options CURSOR`.
    ///
    /// Postgres' `cursor_options` is a repeatable, order-free list. `NO SCROLL`
    /// (2 tokens) is declared before bare `SCROLL` so longest-match-wins picks
    /// it; the rest have disjoint first-sets.
    #[derive(Debug)]
    #[meta(docs = "sql-declare: BINARY; sql-declare: ASENSITIVE; sql-declare: SCROLL")]
    pub enum CursorOption {
        #[token(NO SCROLL)]
        NoScroll,
        #[token(SCROLL)]
        Scroll,
        #[token(BINARY)]
        Binary,
        #[token(ASENSITIVE)]
        Asensitive,
        #[token(INSENSITIVE)]
        Insensitive,
    }
}

recursa::ast_node! {
    /// `{ WITH | WITHOUT } HOLD` cursor-hold clause (`opt_hold` in `gram.y`).
    #[derive(Debug)]
    #[meta(docs = "sql-declare: WITH HOLD")]
    pub enum CursorHold {
        #[token(WITH HOLD)]
        With,
        #[token(WITHOUT HOLD)]
        Without,
    }
}

recursa::ast_node! {
    /// ```sql
    /// DECLARE name [BINARY] [ASENSITIVE | INSENSITIVE] [[NO] SCROLL]
    ///   CURSOR [{WITH | WITHOUT} HOLD] FOR query
    /// ```
    ///
    /// `query` is `Subquery` — Postgres' `SelectStmt`, which already covers
    /// `SELECT`, set operations, `VALUES`, `TABLE`, and `WITH`.
    #[derive(Debug)]
    #[meta(description = "Define a cursor.", docs = "sql-declare")]
    pub struct DeclareStmt {
        #[prefix(DECLARE)]
        pub name: crate::tokens::ColId,
        pub options: zero_or_many!(CursorOption),
        pub cursor: CursorKeyword,
        pub hold: Option<CursorHold>,
        #[prefix(FOR)]
        pub query: boxed!(crate::ast::dml::values::Subquery),
    }
}

recursa::ast_node! {
    /// Required `CURSOR` marker between declaration options and hold mode.
    #[derive(Debug)]
    pub enum CursorKeyword {
        #[token(CURSOR)]
        Cursor,
    }
}
