//! DO anonymous code block.

use crate::ast::shared::expr::Sconst;

// --- DO ---

recursa::ast_node! {
    /// gram.y `DoStmt: DO dostmt_opt_list` (REL_17_11 gram.y 9037-9049): an
    /// anonymous code block.
    ///
    /// The raw parser takes any non-empty list of items in any order. A
    /// missing body, or a repeated body or language, is refused by
    /// `ExecuteDoStmt`, not by gram.y.
    #[derive(Debug)]
    #[prefix(DO)]
    #[meta(description = "Execute an anonymous code block.", docs = "sql-do")]
    pub struct DoStmt {
        pub items: DoOptList,
    }
}

recursa::ast_node! {
    /// gram.y `dostmt_opt_list`: one or more `dostmt_opt_item`.
    ///
    /// This owns the repetition so that the `DO` of [`DoStmt`] is consumed
    /// once, not expected again before each item.
    #[derive(Debug, derive_more :: Deref)]
    pub struct DoOptList(
        #[deref]
        pub one_or_many!(DoOptItem),
    );
}

recursa::ast_node! {
    /// gram.y `dostmt_opt_item: Sconst | LANGUAGE NonReservedWord_or_Sconst`
    /// (REL_17_11 gram.y 9051-9060).
    #[derive(Debug)]
    pub enum DoOptItem {
        /// The code of the block: any `Sconst` spelling.
        Body(Sconst),
        Language(DoLanguage),
    }
}

recursa::ast_node! {
    /// `LANGUAGE lang` item of a `DO` block.
    #[derive(Debug)]
    #[meta(docs = "sql-do: lang_name")]
    pub struct DoLanguage {
        #[prefix(LANGUAGE)]
        pub name: DoLanguageName,
    }
}

recursa::ast_node! {
    /// The language of a `DO` block: gram.y `NonReservedWord_or_Sconst`
    /// (REL_17_11 gram.y 1885), a string constant or a word that is not a
    /// reserved keyword.
    #[derive(Debug)]
    pub enum DoLanguageName {
        String(Sconst),
        Word(crate::tokens::NonReservedWord),
    }
}
