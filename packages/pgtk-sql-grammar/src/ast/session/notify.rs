//! NOTIFY / LISTEN / UNLISTEN.

// --- NOTIFY / LISTEN / UNLISTEN ---

recursa::ast_node! {
    /// The `, payload` clause on a `NOTIFY` statement (Postgres `notify_payload`).
    #[derive(Debug)]
    #[meta(docs = "sql-notify: payload")]
    pub struct NotifyPayload {
        #[prefix(COMMA)]
        pub payload: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// NOTIFY channel [, payload]
    #[derive(Debug)]
    #[meta(description = "Send a notification.", docs = "sql-notify")]
    pub struct NotifyStmt {
        #[prefix(NOTIFY)]
        pub channel: crate::tokens::ColId,
        pub payload: Option<NotifyPayload>,
    }
}

recursa::ast_node! {
    /// LISTEN channel
    #[derive(Debug)]
    #[meta(description = "Listen for a notification.", docs = "sql-listen")]
    pub struct ListenStmt {
        #[prefix(LISTEN)]
        pub channel: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// Target of an UNLISTEN statement: a channel name or `*` (all channels).
    #[derive(Debug)]
    #[meta(docs = "sql-unlisten: channel; sql-unlisten: *")]
    pub enum UnlistenTarget {
        #[token(STAR)]
        /// `*` — unlisten from every channel.
        All,
        /// A specific channel name.
        Channel(crate::tokens::ColId),
    }
}

recursa::ast_node! {
    /// UNLISTEN channel | *
    #[derive(Debug)]
    #[meta(description = "Stop listening for a notification.", docs = "sql-unlisten")]
    pub struct UnlistenStmt {
        #[prefix(UNLISTEN)]
        pub target: UnlistenTarget,
    }
}
