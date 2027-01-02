//! SEQUENCE DDL statements (CREATE/ALTER/DROP).
#![allow(unused_imports)]

use crate::ast::ddl::table::AlterTableCmds;
use crate::ast::shared::expr::*;
use crate::ast::shared::flags::*;
use crate::ast::shared::names::*;
use crate::ast::shared::numbers::*;
use crate::tokens::{literal, punct};

recursa::ast_node! {
    /// gram.y `SeqOptElem: AS SimpleTypename` (REL_17_11 4891): a type with
    /// no array decoration, so `AS int[]` is a syntax error (issue #51).
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: data_type")]
    pub struct SeqAsOption {
        #[prefix(AS)]
        pub type_name: CastTypeHead,
    }
}

recursa::ast_node! {
    /// `INCREMENT [BY] N` sequence option.
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: increment")]
    pub struct SeqIncrementOption {
        #[prefix(INCREMENT optional(BY))]
        pub value: NumericOnly,
    }
}

recursa::ast_node! {
    /// `MINVALUE N` sequence option.
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: minvalue")]
    pub struct SeqMinValueOption {
        #[prefix(MINVALUE)]
        pub value: NumericOnly,
    }
}

recursa::ast_node! {
    /// `MAXVALUE N` sequence option.
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: maxvalue")]
    pub struct SeqMaxValueOption {
        #[prefix(MAXVALUE)]
        pub value: NumericOnly,
    }
}

recursa::ast_node! {
    /// `START [WITH] N` sequence option.
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: start")]
    pub struct SeqStartOption {
        #[prefix(START optional(WITH))]
        pub value: NumericOnly,
    }
}

recursa::ast_node! {
    /// `CACHE N` sequence option.
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: cache")]
    pub struct SeqCacheOption {
        #[prefix(CACHE)]
        pub value: NumericOnly,
    }
}

recursa::ast_node! {
    /// `OWNED BY { NONE | column }` sequence option.
    ///
    /// `NONE` is an unreserved identifier in this position, so
    /// [`AnyColumnName`] already accepts both grammar branches. Keeping a
    /// separate fixed-token `None` arm would describe the same token stream
    /// twice and create two LR derivations for the same input.
    #[derive(Debug)]
    pub enum OwnedByTarget {
        Name(crate::ast::shared::names::AnyColumnName),
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-createsequence: OWNED BY table_name.column_name")]
    pub struct SeqOwnedByOption {
        #[prefix(OWNED BY)]
        pub target: OwnedByTarget,
    }
}

recursa::ast_node! {
    /// `RESTART [[WITH] N]` sequence option (used by ALTER SEQUENCE). The
    /// `RESTART` keyword is a soft keyword so it remains reclaimable as an
    /// identifier in non-sequence positions.
    #[derive(Debug)]
    #[prefix(RESTART)]
    #[meta(docs = "sql-altersequence: restart")]
    pub struct SeqRestartOption {
        #[prefix(optional(WITH))]
        pub with: Option<NumericOnly>,
    }
}

recursa::ast_node! {
    /// `SEQUENCE NAME qualified_name` sequence option — used to set the
    /// underlying sequence relation's `relname` during pg_dump restores.
    #[derive(Debug)]
    #[meta(name = "Sequence Name Option")]
    pub struct SeqSequenceNameOption {
        #[prefix(SEQUENCE NAME)]
        pub name: crate::ast::shared::names::AnyName,
    }
}

recursa::ast_node! {
    /// A single sequence option — Postgres' `SeqOptElem`.
    ///
    /// Variant ordering: multi-token forms (`NoCycle`, `NoMinvalue`, `NoMaxvalue`,
    /// `OwnedBy`, `SequenceName`) before any single-token form they share a first
    /// token with so longest-match-wins picks the longer spelling.
    #[derive(Debug)]
    pub enum SeqOption {
        #[token(NO CYCLE)]
        NoCycle,
        #[token(NO MINVALUE)]
        NoMinvalue,
        #[token(NO MAXVALUE)]
        NoMaxvalue,
        As(SeqAsOption),
        Increment(SeqIncrementOption),
        Minvalue(SeqMinValueOption),
        Maxvalue(SeqMaxValueOption),
        Start(SeqStartOption),
        Cache(SeqCacheOption),
        OwnedBy(SeqOwnedByOption),
        Restart(SeqRestartOption),
        SequenceName(SeqSequenceNameOption),
        #[token(CYCLE)]
        Cycle,
        /// Added in 15: REL_15_19 gram.y `SeqOptElem: ... | LOGGED` (4741).
        /// The research lists it under PostgreSQL 17, "Changes to existing
        /// statements" (commit f7567f9e53d, back-patched to 15 and 16).
        /// REL_14_24 gram.y `SeqOptElem` has no `LOGGED` or `UNLOGGED`.
        #[config(since = pg15)]
        #[token(LOGGED)]
        Logged,
        /// Added in 15: REL_15_19 gram.y `SeqOptElem: ... | UNLOGGED` (4781).
        /// Same commit and research entry as [`SeqOption::Logged`].
        #[config(since = pg15)]
        #[token(UNLOGGED)]
        Unlogged,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[prefix(CREATE)]
    #[meta(description = "Define a new sequence generator.", docs = "sql-createsequence")]
    pub struct CreateSequenceStmt {
        /// Optional temporary persistence modifier: `TEMP`, `TEMPORARY`, or
        /// `UNLOGGED`. Postgres' `OptTemp` covers all three between `CREATE` and
        /// `SEQUENCE`.
        pub persistence: Option<CreatePersistence>,
        pub sequence: SequenceKeyword,
        pub if_not_exists: Option<IfNotExists>,
        pub name: QualifiedName,
        pub options: zero_or_many!(SeqOption),
    }
}

recursa::ast_node! {
    /// Required `SEQUENCE` keyword after the optional persistence modifier.
    #[derive(Debug)]
    pub enum SequenceKeyword {
        #[token(SEQUENCE)]
        Sequence,
    }
}

recursa::ast_node! {
    /// gram.y `OptTemp` (REL_17_11 3705-3725): the persistence keywords
    /// between `CREATE` and the object keyword. `GLOBAL` and `LOCAL` change
    /// nothing, and PostgreSQL warns that `GLOBAL` is deprecated.
    #[derive(Debug)]
    #[meta(docs = "sql-createtable: TEMPORARY or TEMP; sql-createtable: UNLOGGED")]
    pub enum CreatePersistence {
        #[token(TEMPORARY)]
        Temporary,
        #[token(TEMP)]
        Temp,
        #[token(LOCAL TEMPORARY)]
        LocalTemporary,
        #[token(LOCAL TEMP)]
        LocalTemp,
        #[token(GLOBAL TEMPORARY)]
        GlobalTemporary,
        #[token(GLOBAL TEMP)]
        GlobalTemp,
        #[token(UNLOGGED)]
        Unlogged,
    }
}

recursa::ast_node! {
    /// `DROP SEQUENCE [IF EXISTS] name [, ...] [CASCADE | RESTRICT]`.
    #[derive(Debug)]
    #[prefix(DROP SEQUENCE)]
    #[meta(description = "Remove a sequence.", docs = "sql-dropsequence")]
    pub struct DropSequenceStmt {
        pub if_exists: Option<IfExists>,
        pub names: NameList,
        pub behavior: Option<DropBehavior>,
    }
}

recursa::ast_node! {
    /// The action of `ALTER SEQUENCE [IF EXISTS] name action`: gram.y
    /// `AlterSeqStmt` (`SeqOptList`), the `alter_table_cmds` of
    /// `AlterTableStmt`, or the sequence branches of `RenameStmt` and
    /// `AlterObjectSchemaStmt`.
    ///
    /// gram.y gives `ALTER SEQUENCE` each `alter_table_cmd`. PostgreSQL
    /// refuses those that a sequence does not have when it executes the
    /// statement.
    ///
    /// Variant ordering: `Opts` and `Cmds` can both start with `NO`, and
    /// `SetSchema` and `Cmds` with `SET`; the second token decides.
    #[derive(Debug)]
    pub enum AlterSequenceAction {
        SetSchema(SetSchemaClause),
        Rename(RenameTo),
        Opts(SeqOptList),
        Cmds(AlterTableCmds),
    }
}

recursa::ast_node! {
    /// Non-empty list of `SeqOptElem`s — Postgres' `SeqOptList`. A `Vec` would
    /// allow the empty case (gram.y requires at least one), but recursa's
    /// `Vec` is implemented as a `Seq0` and cannot be empty here without an
    /// alternation that already covers the no-options case. We use a struct
    /// with a single `Seq1`-style field instead so the action enum can peek
    /// on a non-empty SeqOpt and commit. The leading `UNLOGGED` SeqOption is
    /// the bare `UNLOGGED` keyword form — distinct from the `SET UNLOGGED`
    /// branch above (which has the leading `SET`).
    #[derive(Debug)]
    pub struct SeqOptList {
        pub head: SeqOption,
        pub rest: zero_or_many!(SeqOption),
    }
}

recursa::ast_node! {
    /// `ALTER SEQUENCE [IF EXISTS] name action` — Postgres' `AlterSeqStmt`,
    /// ALTER TABLE's `alter_table_cmds`,
    /// and `RenameStmt` / `AlterObjectSchemaStmt` branches for sequences.
    #[derive(Debug)]
    #[prefix(ALTER SEQUENCE)]
    #[meta(description = "Change the definition of a sequence generator.", docs = "sql-altersequence")]
    pub struct AlterSequenceStmt {
        pub if_exists: Option<IfExists>,
        pub name: QualifiedName,
        pub action: AlterSequenceAction,
    }
}
