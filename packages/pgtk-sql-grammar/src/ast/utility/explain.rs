/// EXPLAIN statement AST.
use crate::tokens::literal;

recursa::ast_node! {
    /// An explain option value: ON, OFF, TRUE, FALSE, numeric, string, or identifier.
    ///
    /// Per PG's `explain_option_arg` rule (gram.y), the value is an
    /// `opt_boolean_or_string` / `NumericOnly`, so it accepts `ON`/`OFF`,
    /// `TRUE`/`FALSE`, bare identifiers, numeric literals, and string literals
    /// (e.g. `format 'json'`).
    #[derive(Debug)]
    pub enum ExplainOptValue {
        #[token(ON)]
        On,
        #[token(TRUE)]
        True,
        #[token(FALSE)]
        False,
        /// gram.y `NumericOnly`: a number with an optional sign.
        Number(crate::ast::shared::numbers::NumericOnly),
        // Quoted string (e.g. `FORMAT 'json'`).
        String(crate::ast::shared::expr::Sconst),
        /// gram.y `opt_boolean_or_string` takes a `NonReservedWord` (REL_17_11
        /// gram.y 1829 and 17489), so a type-function-name keyword such as
        /// `current_schema` or `left` is a value too.
        Ident(crate::tokens::NonReservedWord),
    }
}

recursa::ast_node! {
    /// A single explain option: `name value` (e.g., `costs off`); gram.y
    /// `utility_option_elem`, whose name is `utility_option_name`.
    #[derive(Debug)]
    pub struct ExplainOption {
        pub name: literal::UtilityOptionName,
        pub value: Option<ExplainOptValue>,
    }
}

recursa::ast_node! {
    /// Explain options: `(opt, ...)`.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct ExplainOptions {
        #[sep(COMMA)]
        #[deref]
        pub options: one_or_many!(ExplainOption),
    }
}

recursa::ast_node! {
    /// A statement that `EXPLAIN` accepts: gram.y `ExplainableStmt`.
    ///
    /// Variant order mirrors `Statement`: `CREATE MATERIALIZED VIEW` before
    /// `CREATE TABLE`, the DML and utility forms have disjoint leading keywords,
    /// and `Query` (`SELECT`, `WITH`, `VALUES`, `TABLE`, parenthesized, and set
    /// operations) comes last as the shared-prefix form. gram.y's `CreateAsStmt`
    /// maps to `CreateTableAsStmt`: EXPLAIN takes no other CREATE TABLE form.
    #[derive(Debug)]
    #[meta(docs = "sql-explain: statement")]
    pub enum ExplainableStmt {
        CreateMaterializedView(
            boxed!(crate::ast::ddl::materialized_view::CreateMaterializedViewStmt),
        ),
        CreateTable(boxed!(crate::ast::ddl::table::CreateTableAsStmt)),
        Insert(boxed!(crate::ast::dml::insert::InsertStmt)),
        Update(boxed!(crate::ast::dml::update::UpdateStmt)),
        /// Added in 15: research, PostgreSQL 15, "New statements" (REL_15_19 gram.y
        /// `PreparableStmt`, `ExplainableStmt`, `MergeStmt: opt_with_clause MERGE`).
        #[config(since = pg15)]
        Merge(boxed!(crate::ast::dml::merge::MergeStmt)),
        Delete(boxed!(crate::ast::dml::delete::DeleteStmt)),
        Execute(crate::ast::tcl::prepared::ExecuteStmt),
        Refresh(crate::ast::utility::refresh::RefreshStmt),
        Declare(crate::ast::cursor::declare::DeclareStmt),
        Query(boxed!(crate::ast::dml::values::QueryBody)),
        /// `WITH ...` before a query or a DML statement, factored as in `Statement`.
        With(boxed!(crate::ast::shared::with_clause::WithStatement)),
    }
}

recursa::ast_node! {
    /// An EXPLAIN option list followed by the statement being explained.
    ///
    /// Keeping the optional prefix and required statement in one enum branch lets
    /// the LR state after the option-list delimiter distinguish this form from a
    /// parenthesized statement.
    #[derive(Debug)]
    pub struct ExplainOptionsAndStatement {
        pub options: ExplainOptions,
        pub statement: boxed!(ExplainableStmt),
    }
}

recursa::ast_node! {
    /// `ANALYZE [VERBOSE]` or `VERBOSE`, the options of `EXPLAIN` without
    /// parentheses, then the statement being explained.
    #[derive(Debug)]
    pub struct ExplainKeywordsAndStatement {
        pub keywords: ExplainKeywords,
        pub statement: boxed!(ExplainableStmt),
    }
}

recursa::ast_node! {
    /// gram.y `ExplainStmt: EXPLAIN analyze_keyword opt_verbose ... | EXPLAIN
    /// VERBOSE ...` (REL_17_11 gram.y 11940-11962).
    #[derive(Debug)]
    pub enum ExplainKeywords {
        Analyze(ExplainAnalyze),
        #[token(VERBOSE)]
        Verbose,
    }
}

recursa::ast_node! {
    /// `ANALYZE [VERBOSE]`.
    #[derive(Debug)]
    #[meta(docs = "sql-explain: ANALYZE")]
    pub struct ExplainAnalyze {
        pub analyze: crate::ast::utility::analyze::AnalyzeKeyword,
        #[presence(VERBOSE)]
        pub verbose: bool,
    }
}

recursa::ast_node! {
    /// The input following `EXPLAIN`: the statement, with or without options.
    #[derive(Debug)]
    pub enum ExplainInput {
        WithOptions(ExplainOptionsAndStatement),
        WithKeywords(ExplainKeywordsAndStatement),
        Statement(boxed!(ExplainableStmt)),
    }
}

recursa::ast_node! {
    /// EXPLAIN statement: `EXPLAIN [(options) | ANALYZE [VERBOSE] | VERBOSE]
    /// statement`.
    #[derive(Debug)]
    #[prefix(EXPLAIN)]
    #[meta(description = "Show the execution plan of a statement.", docs = "sql-explain")]
    pub struct ExplainStmt {
        pub input: ExplainInput,
    }
}

impl<'input> ExplainStmt<'input> {
    /// Returns the parenthesized option list when the statement includes one.
    /// `EXPLAIN ANALYZE` and `EXPLAIN VERBOSE` have [`ExplainKeywords`] instead.
    pub const fn options(&self) -> Option<&ExplainOptions<'input>> {
        match &self.input {
            ExplainInput::WithOptions(value) => Some(&value.options),
            ExplainInput::WithKeywords(_) | ExplainInput::Statement(_) => None,
        }
    }

    /// Returns the statement being explained.
    pub fn statement(&self) -> &ExplainableStmt<'input> {
        match &self.input {
            ExplainInput::WithOptions(value) => &value.statement,
            ExplainInput::WithKeywords(value) => &value.statement,
            ExplainInput::Statement(statement) => statement,
        }
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// gram.y `utility_option_arg` (b73d13c:1188): `opt_boolean_or_string |
    /// NumericOnly`. `opt_boolean_or_string` is `TRUE | FALSE | ON |
    /// NonReservedWord | Sconst`; `NumericOnly` is a numeric constant with an
    /// optional sign.
    #[derive(Debug)]
    #[meta(since = "pg14")]
    pub enum UtilityOptionArg {
        #[token(TRUE)]
        True,
        #[token(FALSE)]
        False,
        #[token(ON)]
        On,
        Word(crate::tokens::NonReservedWord),
        String(crate::ast::shared::expr::Sconst),
        Signed(crate::ast::session::set_reset::SignedNumericLit),
        Unsigned(crate::ast::session::set_reset::UnsignedNumericLit),
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// gram.y `utility_option_elem: utility_option_name utility_option_arg`
    /// (b73d13c:1175). The argument is optional (`utility_option_arg` has an
    /// empty arm).
    #[derive(Debug)]
    #[meta(since = "pg14")]
    pub struct UtilityOptionElem {
        pub name: literal::UtilityOptionName,
        pub value: Option<UtilityOptionArg>,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `'(' utility_option_list ')'` — gram.y `opt_utility_option_list`
    /// (b73d13c:1159) with its option present. 19 moved the list to the head
    /// of gram.y and gave it to `CHECKPOINT`, `REPACK` and `WAIT FOR LSN`
    /// (research PostgreSQL 19, "Changes to existing statements" and "New
    /// statements"). Only those 19 statements use this node; the older
    /// statements keep their own option nodes, so their behavior does not
    /// change.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[meta(since = "pg14")]
    pub struct UtilityOptionList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(UtilityOptionElem),
    );
}
