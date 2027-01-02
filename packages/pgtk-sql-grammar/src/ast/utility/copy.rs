//! COPY statement.

use crate::ast::shared::expr::{Expr, Sconst};
use crate::ast::shared::names::QualifiedName;
use crate::ast::shared::numbers::NumericOnly;
use crate::ast::tcl::prepared::PreparableStmt;
use crate::tokens::literal;

// --- COPY ---

recursa::ast_node! {
    /// ```sql
    /// COPY [BINARY] qualified_name [(col, ...)] {FROM|TO} [PROGRAM] target
    ///      [USING DELIMITERS 'c'] [WITH] [option ...] [WHERE expr]
    /// COPY (PreparableStmt) TO [PROGRAM] target [WITH] [option ...]
    /// ```
    ///
    /// Two distinct body shapes — the query form (`COPY (SelectStmt) TO ...`) and
    /// the table form (`COPY qualified_name [(cols)] {FROM|TO} ...`) — drive the
    /// `CopyBody` enum. The query form is selected by the `(` lookahead immediately
    /// after `COPY`, before the table form's optional `BINARY` keyword.
    #[derive(Debug)]
    #[meta(description = "Copy data between a file and a table.", docs = "sql-copy")]
    pub struct CopyStmt {
        #[prefix(COPY)]
        pub body: CopyBody,
    }
}

recursa::ast_node! {
    /// Body shape of a COPY statement.
    ///
    /// The leading token uniquely identifies each variant:
    /// - `Query` starts with `(` — `COPY (PreparableStmt) TO ...`.
    /// - `BinaryTable` starts with the `BINARY` keyword — `COPY BINARY t TO ...`.
    /// - `Table` starts with a qualified-name identifier — `COPY t FROM ...`.
    ///
    /// `BinaryTable` is a separate variant (rather than `Option<BINARY>` on
    /// `CopyTableBody`) so the legacy prefix remains an explicit grammar
    /// production alongside the ordinary identifier-led table form.
    #[derive(Debug)]
    pub enum CopyBody {
        Query(CopyQueryBody),
        BinaryTable(CopyBinaryTableBody),
        Table(CopyTableBody),
    }
}

recursa::ast_node! {
    /// Table-form COPY body without the legacy `BINARY` prefix:
    /// `name [(cols)] {FROM|TO} [PROGRAM] target [USING DELIMITERS 'c']
    /// [WITH] [options...] [WHERE expr]`.
    ///
    /// The action of gram.y `CopyStmt` rejects a `WHERE` clause on `COPY TO`
    /// (REL_17_11 gram.y 3364; REL_14_24 gram.y 3076). So the direction
    /// parts the tail, and only the `FROM` tail has a `WHERE` clause.
    #[derive(Debug)]
    pub struct CopyTableBody {
        pub table: QualifiedName,
        pub columns: Option<CopyColumnList>,
        pub transfer: CopyTableTransfer,
    }
}

recursa::ast_node! {
    /// The direction and the tail of a table-form COPY.
    #[derive(Debug)]
    #[reject(
        variant(ToWhere),
        code = "42601",
        message = "WHERE clause not allowed with COPY TO",
        cite = "REL_14_24 gram.y 3109; REL_17_11 gram.y 3361; REL_19_0 gram.y 3476, CopyStmt",
    )]
    #[allow(
        clippy::large_enum_variant,
        reason = "keep the public parser AST variants inline"
    )]
    pub enum CopyTableTransfer {
        From(CopyFromTail),
        To(CopyToTail),
        /// `TO ... WHERE expr`, which the action of gram.y `CopyStmt` refuses.
        ToWhere(CopyToWhereTail),
    }
}

recursa::ast_node! {
    /// `TO ... WHERE expr`. gram.y has one tail for the two directions, and its
    /// action refuses this one, so no parsed statement has it.
    #[derive(Debug)]
    pub struct CopyToWhereTail {
        pub tail: CopyToTail,
        pub where_clause: CopyWhereClause,
    }
}

recursa::ast_node! {
    /// `FROM [PROGRAM] target [USING DELIMITERS 'c'] [WITH] [options...]
    /// [WHERE expr]`.
    #[derive(Debug)]
    pub struct CopyFromTail {
        #[prefix(FROM)]
        pub file: CopyFileName,
        pub delimiter: Option<CopyUsingDelimiters>,
        /// gram.y `opt_with`: the noise word before `copy_options`, present
        /// even when the `copy_opt_list` after it is empty (`COPY t FROM stdin
        /// WITH` is a complete statement).
        #[presence(WITH)]
        pub with: bool,
        /// gram.y `copy_options`; the empty `copy_opt_list` is the absent value.
        pub options: Option<CopyOptions>,
        pub where_clause: Option<CopyWhereClause>,
    }
}

recursa::ast_node! {
    /// `TO [PROGRAM] target [USING DELIMITERS 'c'] [WITH] [options...]`.
    #[derive(Debug)]
    pub struct CopyToTail {
        #[prefix(TO)]
        pub file: CopyFileName,
        pub delimiter: Option<CopyUsingDelimiters>,
        /// gram.y `opt_with`.
        #[presence(WITH)]
        pub with: bool,
        /// gram.y `copy_options`; the empty `copy_opt_list` is the absent value.
        pub options: Option<CopyOptions>,
    }
}

/// The direction of a table-form COPY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyDirection {
    From,
    To,
}

impl<'input> CopyTableBody<'input> {
    /// `FROM` or `TO`.
    pub fn direction(&self) -> CopyDirection {
        match self.transfer {
            CopyTableTransfer::From(_) => CopyDirection::From,
            CopyTableTransfer::To(_) | CopyTableTransfer::ToWhere(_) => CopyDirection::To,
        }
    }

    /// The file, the program or the standard stream.
    pub fn file(&self) -> &CopyFileName<'input> {
        match &self.transfer {
            CopyTableTransfer::From(tail) => &tail.file,
            CopyTableTransfer::To(tail) => &tail.file,
            CopyTableTransfer::ToWhere(refused) => &refused.tail.file,
        }
    }

    /// The legacy `[USING] DELIMITERS 'c'` clause.
    pub fn delimiter(&self) -> Option<&CopyUsingDelimiters<'input>> {
        match &self.transfer {
            CopyTableTransfer::From(tail) => tail.delimiter.as_ref(),
            CopyTableTransfer::To(tail) => tail.delimiter.as_ref(),
            CopyTableTransfer::ToWhere(refused) => refused.tail.delimiter.as_ref(),
        }
    }

    /// Whether the noise word `WITH` is present.
    pub fn with(&self) -> bool {
        match &self.transfer {
            CopyTableTransfer::From(tail) => tail.with,
            CopyTableTransfer::To(tail) => tail.with,
            CopyTableTransfer::ToWhere(refused) => refused.tail.with,
        }
    }

    /// The options.
    pub fn options(&self) -> Option<&CopyOptions<'input>> {
        match &self.transfer {
            CopyTableTransfer::From(tail) => tail.options.as_ref(),
            CopyTableTransfer::To(tail) => tail.options.as_ref(),
            CopyTableTransfer::ToWhere(refused) => refused.tail.options.as_ref(),
        }
    }

    /// The `WHERE` clause, which only `COPY FROM` has.
    pub fn where_clause(&self) -> Option<&CopyWhereClause<'input>> {
        match &self.transfer {
            CopyTableTransfer::From(tail) => tail.where_clause.as_ref(),
            CopyTableTransfer::To(_) => None,
            CopyTableTransfer::ToWhere(refused) => Some(&refused.where_clause),
        }
    }
}

recursa::ast_node! {
    /// gram.y `opt_program copy_file_name`. The actions of gram.y `CopyStmt`
    /// reject `PROGRAM` before `STDIN` or `STDOUT` (REL_17_11 gram.y 3358
    /// and 3392; REL_14_24 gram.y 3070 and 3103), so a program is a string
    /// only.
    #[derive(Debug)]
    pub enum CopyFileName {
        Program(CopyProgram),
        Target(CopyTarget),
    }
}

recursa::ast_node! {
    /// `PROGRAM 'command'`.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: PROGRAM")]
    pub struct CopyProgram {
        #[prefix(PROGRAM)]
        pub command: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// Table-form COPY body with the legacy `BINARY` prefix:
    /// `BINARY name [(cols)] {FROM|TO} ...`.
    #[derive(Debug)]
    pub struct CopyBinaryTableBody {
        #[prefix(BINARY)]
        pub inner: CopyTableBody,
    }
}

recursa::ast_node! {
    /// Query-form COPY body: `(PreparableStmt) TO [PROGRAM] target [WITH] [options]`.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: query")]
    pub struct CopyQueryBody {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub query: boxed!(PreparableStmt),
        #[prefix(TO)]
        pub file: CopyFileName,
        /// gram.y `opt_with`: the noise word before `copy_options`, present
        /// even when the `copy_opt_list` after it is empty.
        #[presence(WITH)]
        pub with: bool,
        /// gram.y `copy_options`; the empty `copy_opt_list` is the absent value.
        pub options: Option<CopyOptions>,
    }
}

recursa::ast_node! {
    /// `(col [, ...])` column list on the table-form COPY statement.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-copy: column_name")]
    pub struct CopyColumnList {
        #[sep(COMMA)]
        pub cols: one_or_many!(crate::tokens::ColId),
    }
}

recursa::ast_node! {
    /// The source/destination of a COPY: a quoted filename, `STDIN`, or
    /// `STDOUT` — gram.y's `copy_file_name: Sconst | STDIN | STDOUT`.
    ///
    /// The regression corpus spells the filename `:'filename'`, but that is psql
    /// substituting before the server lexes, not a `copy_file_name` production;
    /// render such a script through the `pgtk-psql` crate first.
    ///
    /// `STDIN` / `STDOUT` are tokenized as their keyword kinds, while a quoted
    /// filename is a string token, so the three alternatives have distinct LR
    /// actions.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: filename; sql-copy: STDIN; sql-copy: STDOUT")]
    pub enum CopyTarget {
        #[token(STDIN)]
        Stdin,
        #[token(STDOUT)]
        Stdout,
        File(crate::ast::shared::expr::Sconst),
    }
}

recursa::ast_node! {
    /// Legacy `[USING] DELIMITERS 'c'` clause — Postgres' `copy_delimiter`
    /// production. `USING` is optional.
    #[derive(Debug)]
    pub struct CopyUsingDelimiters {
        #[prefix(optional(USING) DELIMITERS)]
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// The COPY options clause — either the legacy bareword form or the modern
    /// parenthesised name/value form.
    ///
    /// `Generic` begins with `(`. `Legacy` is the bareword form starting with one of
    /// `BINARY`/`FREEZE`/`DELIMITER`/`NULL`/`CSV`/`HEADER`/`QUOTE`/`ESCAPE`/
    /// `FORCE`/`ENCODING`.
    #[derive(Debug)]
    pub enum CopyOptions {
        Generic(CopyGenericOptions),
        Legacy(CopyLegacyOptions),
    }
}

recursa::ast_node! {
    /// Parenthesised, comma-separated generic options: `(name [arg] [, ...])`.
    #[derive(Debug)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct CopyGenericOptions {
        #[sep(COMMA)]
        pub list: one_or_many!(CopyGenericOption),
    }
}

recursa::ast_node! {
    /// Parenthesized list used as a generic COPY option argument: gram.y
    /// `copy_generic_opt_arg_list`.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct CopyGenericOptionArgList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(BooleanOrString),
    );
}

recursa::ast_node! {
    /// gram.y `opt_boolean_or_string`: `TRUE`, `FALSE`, `ON`, or a
    /// `NonReservedWord_or_Sconst`. `OFF` is a `NonReservedWord`.
    #[derive(Debug)]
    pub enum BooleanOrString {
        #[token(ON)]
        On,
        #[token(TRUE)]
        True,
        #[token(FALSE)]
        False,
        String(Sconst),
        Name(crate::tokens::NonReservedWord),
    }
}

recursa::ast_node! {
    /// The name of one generic COPY option: gram.y `copy_generic_opt_elem`'s
    /// left-hand side.
    ///
    /// Through 18 that is `ColLabel` and nothing else (REL_18_6 gram.y
    /// 3572-3576), so `FORMAT json` is a syntax error: `base_yylex` reads
    /// `FORMAT` before `JSON` as `FORMAT_LA` from 16 on, no keyword category
    /// of gram.y holds an `_LA` token, and `copy_generic_opt_elem` had no
    /// `FORMAT_LA` arm. The absence of that arm here is what rejects
    /// `COPY t TO STDOUT (FORMAT json)` on 16, 17 and 18 (issue #87); 14 and
    /// 15 accept it because they have no `FORMAT_LA` at all.
    ///
    /// It is an enum so the arm 19 adds has a variant to stand on.
    #[derive(Debug)]
    pub enum CopyGenericOptionName {
        /// Added in 19: gram.y `copy_generic_opt_elem: ... | FORMAT_LA
        /// copy_generic_opt_arg` (b73d13c:3653-3657; research PostgreSQL 19,
        /// "Changes to existing statements", `COPY ... (FORMAT json)`).
        /// REL_18_6 gram.y 3572-3577 has only the `ColLabel` arm.
        #[config(since = pg19)]
        #[token(FORMAT_LA)]
        Format,
        /// gram.y `ColLabel`, so unreserved keywords (e.g. `format`, `freeze`,
        /// `header`) and identifiers are both accepted.
        Name(literal::AliasName),
    }
}

recursa::ast_node! {
    /// One entry in the parenthesised generic options list: `name [arg]`.
    #[derive(Debug)]
    pub struct CopyGenericOption {
        pub name: CopyGenericOptionName,
        pub arg: Option<CopyGenericOptionArg>,
    }
}

recursa::ast_node! {
    /// Value of a generic option — Postgres' `copy_generic_opt_arg`.
    #[derive(Debug)]
    pub enum CopyGenericOptionArg {
        // Added in 17: research, PostgreSQL 17, "Changes to existing statements"
        // (REL_17_11 gram.y 3539 `copy_generic_opt_arg`).
        #[config(since = pg17)]
        #[token(DEFAULT)]
        Default,
        #[token(STAR)]
        Star,
        ParenList(CopyGenericOptionArgList),
        Number(NumericOnly),
        Word(BooleanOrString),
    }
}

recursa::ast_node! {
    /// Legacy bareword options: zero-or-more space-separated option items.
    ///
    /// Listed as `Vec` (not `Seq`) because the items are separator-free. The Vec
    /// stops at the first non-option token (typically `WHERE` or end-of-statement).
    #[derive(Debug)]
    pub struct CopyLegacyOptions {
        /// gram.y `copy_opt_list` may be empty, but the empty list is the absent
        /// `options`; one node with no items would leave two derivations for
        /// "no options".
        pub items: one_or_many!(CopyLegacyOptionItem),
    }
}

recursa::ast_node! {
    /// One item in the legacy bareword options list — Postgres' `copy_opt_item`.
    ///
    /// `OIDS` is no `copy_opt_item` in any target version (REL_14_24 gram.y
    /// `copy_opt_item` has no `OIDS` arm), so it has no variant.
    ///
    /// Variant ordering: multi-keyword forms (`FORCE NOT NULL ...`, `FORCE QUOTE ...`,
    /// `FORCE NULL ...`) come before any single-keyword form to avoid ambiguity.
    /// The keyword `FORCE` is a separate token so the multi-keyword forms are not
    /// in conflict with each other (`FORCE NOT NULL` vs `FORCE NULL` vs `FORCE QUOTE`
    /// — the second token disambiguates).
    #[derive(Debug)]
    pub enum CopyLegacyOptionItem {
        ForceNotNull(CopyForceNotNullOpt),
        ForceQuote(CopyForceQuoteOpt),
        ForceNull(CopyForceNullOpt),
        Delimiter(CopyDelimiterOpt),
        NullAs(CopyNullOpt),
        Quote(CopyQuoteOpt),
        Escape(CopyEscapeOpt),
        Encoding(CopyEncodingOpt),
        #[token(BINARY)]
        Binary,
        #[token(FREEZE)]
        Freeze,
        #[token(CSV)]
        Csv,
        /// Added in 19: `copy_opt_item: JSON` (gram.y b73d13c:3567; research
        /// PostgreSQL 19, "Changes to existing statements", commit 7dadd38cd).
        #[config(since = pg19)]
        #[token(JSON)]
        Json,
        #[token(HEADER)]
        Header,
    }
}

recursa::ast_node! {
    /// `DELIMITER [AS] 'c'` — legacy delimiter option.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: DELIMITER")]
    pub struct CopyDelimiterOpt {
        #[prefix(DELIMITER optional(AS))]
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// `NULL [AS] 'str'` — legacy null-marker option.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: NULL")]
    pub struct CopyNullOpt {
        #[prefix(NULL optional(AS))]
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// `QUOTE [AS] 'c'` — legacy CSV-quote option.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: QUOTE")]
    pub struct CopyQuoteOpt {
        #[prefix(QUOTE optional(AS))]
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// `ESCAPE [AS] 'c'` — legacy CSV-escape option.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: ESCAPE")]
    pub struct CopyEscapeOpt {
        #[prefix(ESCAPE optional(AS))]
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// `ENCODING 'name'` — legacy encoding option.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: ENCODING")]
    pub struct CopyEncodingOpt {
        #[prefix(ENCODING)]
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// `FORCE QUOTE { * | columnList }` — legacy force-quote option.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: FORCE_QUOTE")]
    pub struct CopyForceQuoteOpt {
        #[prefix(FORCE QUOTE)]
        pub target: CopyForceTarget,
    }
}

recursa::ast_node! {
    /// `FORCE NOT NULL { * | columnList }` — legacy force-not-null option.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: FORCE_NOT_NULL")]
    pub struct CopyForceNotNullOpt {
        #[prefix(FORCE NOT NULL)]
        pub target: CopyForceNullTarget,
    }
}

recursa::ast_node! {
    /// `FORCE NULL { * | columnList }` — legacy force-null option.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: FORCE_NULL")]
    pub struct CopyForceNullOpt {
        #[prefix(FORCE NULL)]
        pub target: CopyForceNullTarget,
    }
}

recursa::ast_node! {
    /// Target of a `FORCE QUOTE` legacy option: either `*` (all columns) or a
    /// bare `columnList` (no parentheses — note `columnList` in `gram.y` does
    /// not include outer `()`). Both spellings are legal in 14
    /// (REL_16_15 gram.y 3409, 3413).
    #[derive(Debug)]
    pub enum CopyForceTarget {
        #[token(STAR)]
        Star,
        Columns(#[sep(COMMA)] one_or_many!(crate::tokens::ColId)),
    }
}

recursa::ast_node! {
    /// Target of a `FORCE NOT NULL` or `FORCE NULL` legacy option. `gram.y`
    /// writes one `copy_opt_item` arm per spelling and shares no nonterminal
    /// between the three `FORCE` options, so the `*` of these two options is
    /// its own element and carries the gate that [`CopyForceTarget`] cannot.
    #[derive(Debug)]
    pub enum CopyForceNullTarget {
        /// Added in 17: research, PostgreSQL 17, "Changes to existing
        /// statements" (REL_17_11 gram.y 3475 `FORCE NOT NULL_P '*'`, 3483
        /// `FORCE NULL_P '*'`). REL_16_15 gram.y 3417, 3421 take only a
        /// `columnList`.
        #[config(since = pg17)]
        #[token(STAR)]
        Star,
        Columns(#[sep(COMMA)] one_or_many!(crate::tokens::ColId)),
    }
}

recursa::ast_node! {
    /// `WHERE expr` clause on a `COPY ... FROM`, the only direction that
    /// accepts it.
    #[derive(Debug)]
    #[meta(docs = "sql-copy: WHERE")]
    pub struct CopyWhereClause {
        #[prefix(WHERE)]
        pub condition: Expr,
    }
}
