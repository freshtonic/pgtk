/// SET/RESET statement AST.
use crate::tokens::literal;

recursa::ast_node! {
    /// PostgreSQL's `var_value`: one element of a `var_list`.
    ///
    /// `DEFAULT` is not one. It is a reserved keyword, and
    /// `opt_boolean_or_string` takes a `NonReservedWord`, so `generic_set`
    /// gives it two dedicated arms ([`GenericSetValue::Default`]) and
    /// `SET x = DEFAULT, 1` is a syntax error.
    ///
    /// Variant ordering: NumericLit before IntegerLit so `77.7` is consumed as a
    /// numeric literal (longest-match-wins).
    #[derive(Debug)]
    pub enum SetValue {
        #[token(ON)]
        On,
        #[token(FALSE)]
        False,
        #[token(TRUE)]
        True,
        StringLit(crate::ast::shared::expr::Sconst),
        SignedNumeric(SignedNumericLit),
        NumericLit(literal::NumericLit),
        IntegerLit(literal::IntegerLit),
        /// gram.y `opt_boolean_or_string` takes a `NonReservedWord` (REL_17_11
        /// gram.y 1829 and 17489), so a type-function-name keyword such as
        /// `current_schema` or `left` is a value too.
        Ident(crate::tokens::NonReservedWord),
    }
}

recursa::ast_node! {
    /// A numeric literal with an optional leading sign: `-1`, `+1.5`, `2`.
    ///
    /// Used in positions like `SET extra_float_digits = -1` where a full `Expr`
    /// is overkill and would admit keywords that shouldn't be legal values.
    #[derive(Debug)]
    pub struct SignedNumericLit {
        pub sign: NumericSign,
        pub value: UnsignedNumericLit,
    }
}

recursa::ast_node! {
    /// Leading `-` or `+` sign of a signed numeric literal.
    #[derive(Debug)]
    pub enum NumericSign {
        #[token(MINUS)]
        Neg,
        #[token(PLUS)]
        Pos,
    }
}

recursa::ast_node! {
    /// Either a numeric (with decimal point / exponent) or an integer literal.
    #[derive(Debug)]
    pub enum UnsignedNumericLit {
        Numeric(literal::NumericLit),
        Integer(literal::IntegerLit),
    }
}

recursa::ast_node! {
    /// The separator between param and value: TO or =.
    #[derive(Debug)]
    pub enum SetSep {
        #[token(TO)]
        To,
        #[token(EQ)]
        Eq,
    }
}

recursa::ast_node! {
    /// PostgreSQL's `var_list`: one or more comma-separated `var_value`.
    #[derive(Debug, derive_more::Deref)]
    #[meta(name = "Parameter Value List")]
    pub struct VarList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(SetValue),
    );
}

recursa::ast_node! {
    /// The right side of `generic_set`: a `var_list`, or the bare `DEFAULT`
    /// of the two dedicated arms.
    ///
    /// Variant ordering: `DEFAULT` first. It is a reserved keyword and no
    /// `var_value` takes it, so the two are disjoint after `TO` or `=`.
    #[derive(Debug)]
    pub enum GenericSetValue {
        #[token(DEFAULT)]
        Default,
        List(VarList),
    }
}

recursa::ast_node! {
    /// PostgreSQL's `generic_set`, the form shared by top-level and nested
    /// `SET` statements.
    ///
    /// This deliberately has no leading `SET` or scope. PostgreSQL's
    /// `VariableSetStmt` owns those literal prefixes, before it enters
    /// `set_rest`; keeping the same boundary prevents `SET SESSION
    /// CHARACTERISTICS` from reducing `SESSION` as a scope before
    /// `CHARACTERISTICS` can decide the rest.
    #[derive(Debug)]
    #[meta(docs = "sql-set: configuration_parameter; sql-set: value")]
    pub struct GenericSetRest {
        pub param: crate::ast::shared::names::ParameterName,
        pub sep: SetSep,
        pub value: GenericSetValue,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `param TO NULL` / `param = NULL` — the two `generic_set` arms that 19
    /// adds (gram.y b73d13c:1727, 1737; research PostgreSQL 19, "Changes to
    /// existing statements", commit ff4597acd). `NULL` is one value, never
    /// an element of a list.
    #[derive(Debug)]
    pub struct GenericSetNull {
        pub param: crate::ast::shared::names::ParameterName,
        #[suffix(NULL)]
        pub sep: SetSep,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// Nested `SET param TO NULL`, the 19 twin of [`SetStmt`].
    #[derive(Debug)]
    #[prefix(SET)]
    pub struct SetNullStmt {
        pub rest: GenericSetNull,
    }
}

recursa::ast_node! {
    /// `SET generic_set`: `SET param TO|= { value [, value ...] | DEFAULT }`.
    ///
    /// It is the `SET` half of `AlterSystemStmt`, which takes no `LOCAL` or
    /// `SESSION` scope.
    #[derive(Debug)]
    #[prefix(SET)]
    #[meta(docs = "sql-set")]
    pub struct SetStmt {
        pub rest: GenericSetRest,
    }
}

recursa::ast_node! {
    /// Role target in `SET ROLE`: gram.y `set_rest_more: ROLE
    /// NonReservedWord_or_Sconst` (REL_17_11 gram.y 1752). `NONE` is a role
    /// name here. `DEFAULT` is a reserved keyword and no role name, so `SET
    /// ROLE DEFAULT` is a syntax error; only `SET ROLE TO DEFAULT` and `SET
    /// ROLE = DEFAULT` parse, through `generic_set` (issue #53).
    #[derive(Debug)]
    pub enum SetRoleTarget {
        Role(crate::tokens::NonReservedWord),
        String(crate::ast::shared::expr::Sconst),
    }
}

recursa::ast_node! {
    /// `ROLE { rolename | NONE | DEFAULT }`, the `set_rest_more` role form.
    ///
    /// The `SET ROLE TO ...` spelling is accepted through [`SetStmt`], matching
    /// PostgreSQL's `generic_set` route. Keeping `TO` out of this dedicated form
    /// prevents the two AST alternatives from recognizing the same token stream.
    #[derive(Debug)]
    #[meta(docs = "sql-set-role")]
    pub struct SetRoleStmt {
        #[prefix(ROLE)]
        pub target: SetRoleTarget,
    }
}

recursa::ast_node! {
    /// Role target in `SET SESSION AUTHORIZATION`.
    #[derive(Debug)]
    #[meta(name = "Set Session Authorization Target")]
    pub enum SetSessionAuthTarget {
        #[token(DEFAULT)]
        Default,
        String(crate::ast::shared::expr::Sconst),
        /// gram.y `NonReservedWord_or_Sconst`, which takes `current_schema`.
        Role(crate::tokens::NonReservedWord),
    }
}

recursa::ast_node! {
    /// `SESSION AUTHORIZATION { rolename | DEFAULT }`, the `set_rest_more`
    /// session-authorisation form.
    ///
    /// The enclosing [`VariableSetStmt`] supplies any `LOCAL` or `SESSION`
    /// prefix. This also retains PostgreSQL's `SET SESSION SESSION
    /// AUTHORIZATION` spelling.
    #[derive(Debug)]
    #[meta(name = "Set Session Authorization Statement", docs = "sql-set-session-authorization")]
    pub struct SetSessionAuthStmt {
        #[prefix(SESSION AUTHORIZATION)]
        pub target: SetSessionAuthTarget,
    }
}

recursa::ast_node! {
    /// `INTERVAL Sconst [ HOUR | MINUTE | HOUR TO MINUTE ]`, the
    /// `ConstInterval Sconst opt_interval` arm of PostgreSQL's `zone_value`
    /// (REL_17_11 gram.y 1849).
    ///
    /// gram.y takes every `opt_interval` here, but its action stops with
    /// "time zone interval must be HOUR or HOUR TO MINUTE" (REL_17_11 gram.y
    /// 1860) when the qualifier names a field other than `HOUR` or `MINUTE`.
    /// That action is part of the raw parser, so the qualifier admits only
    /// those three spellings.
    #[derive(Debug)]
    pub struct ZoneIntervalValue {
        #[prefix(INTERVAL)]
        pub value: crate::ast::shared::expr::Sconst,
        pub qualifier: Option<ZoneIntervalQualifier>,
    }
}

recursa::ast_node! {
    /// The `opt_interval` values that the `zone_value` action accepts.
    ///
    /// Variant ordering: `HOUR TO MINUTE` before `HOUR`, so the longer match
    /// wins.
    #[derive(Debug)]
    pub enum ZoneIntervalQualifier {
        #[token(HOUR TO MINUTE)]
        HourToMinute,
        #[token(HOUR)]
        Hour,
        #[token(MINUTE)]
        Minute,
    }
}

recursa::ast_node! {
    /// `INTERVAL ( Iconst ) Sconst`, the precision arm of PostgreSQL's
    /// `zone_value` (REL_17_11 gram.y 1866). It takes no qualifier.
    #[derive(Debug)]
    pub struct ZoneIntervalPrecisionValue {
        #[prefix(INTERVAL LPAREN)]
        #[suffix(RPAREN)]
        pub precision: literal::IntegerLit,
        pub value: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// PostgreSQL's `zone_value`: the target of `SET TIME ZONE`.
    ///
    /// The identifier arm is gram.y's `IDENT`, not `ColId`: a key word is
    /// never a time zone name, so `SET TIME ZONE zone` is a syntax error and
    /// `SET TIME ZONE local` is the `LOCAL` arm.
    ///
    /// Variant ordering: `LOCAL`, `DEFAULT` and the two `INTERVAL` arms lead
    /// with key words. The precision arm comes before the plain one, because
    /// only the token after `INTERVAL` tells them apart.
    #[derive(Debug)]
    pub enum SetTimeZoneTarget {
        #[token(LOCAL)]
        Local,
        #[token(DEFAULT)]
        Default,
        IntervalPrecision(ZoneIntervalPrecisionValue),
        Interval(ZoneIntervalValue),
        Number(crate::ast::shared::numbers::NumericOnly),
        String(crate::ast::shared::expr::Sconst),
        Ident(literal::IdentOnly),
    }
}

recursa::ast_node! {
    /// `TIME ZONE zone_value`, the `set_rest_more` time-zone form.
    #[derive(Debug)]
    #[meta(docs = "sql-set: TIME ZONE")]
    pub struct SetTimeZoneStmt {
        #[prefix(TIME ZONE)]
        pub target: SetTimeZoneTarget,
    }
}

recursa::ast_node! {
    /// `SCHEMA Sconst`, the `set_rest_more` form that sets `search_path` to
    /// one schema.
    ///
    /// The value is an `Sconst`, never an identifier, so `SET SCHEMA public`
    /// is a syntax error while `SET SCHEMA = public` reaches `generic_set`
    /// with `schema` as the `var_name`.
    #[derive(Debug)]
    #[meta(docs = "sql-set: SCHEMA")]
    pub struct SetSchemaStmt {
        #[prefix(SCHEMA)]
        pub name: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// PostgreSQL's `opt_encoding`: `Sconst`, `DEFAULT`, or nothing.
    #[derive(Debug)]
    pub enum SetNamesEncoding {
        #[token(DEFAULT)]
        Default,
        Name(crate::ast::shared::expr::Sconst),
    }
}

recursa::ast_node! {
    /// `NAMES opt_encoding`, the `set_rest_more` form that sets
    /// `client_encoding`. With no encoding it sets the default, so
    /// `SET NAMES` is a complete statement.
    #[derive(Debug)]
    #[prefix(NAMES)]
    #[meta(docs = "sql-set: NAMES")]
    pub struct SetNamesStmt {
        pub encoding: Option<SetNamesEncoding>,
    }
}

recursa::ast_node! {
    /// The `FROM CURRENT` tail of the `set_rest_more` form below. It is its
    /// own node so the two keywords follow the `var_name` as ordinary syntax.
    #[derive(Debug)]
    #[meta(docs = "sql-createfunction: configuration_parameter")]
    pub enum FromCurrent {
        #[token(FROM CURRENT)]
        Value,
    }
}

recursa::ast_node! {
    /// `var_name FROM CURRENT`, the `set_rest_more` form that keeps the value
    /// the variable has in the current session.
    #[derive(Debug)]
    pub struct SetFromCurrentStmt {
        pub param: crate::ast::shared::names::ParameterName,
        pub from_current: FromCurrent,
    }
}

recursa::ast_node! {
    /// Value of `SET XML OPTION`: `DOCUMENT` or `CONTENT`.
    #[derive(Debug)]
    pub enum SetXmlOptionValue {
        #[token(DOCUMENT)]
        Document,
        #[token(CONTENT)]
        Content,
    }
}

recursa::ast_node! {
    /// `SET XML OPTION { DOCUMENT | CONTENT }` — sets the
    /// `xmloption` GUC. Special-cased in PG's gram.y (`VariableSetStmt:
    /// SET set_rest_more`'s `XML OPTION document_or_content` form).
    #[derive(Debug)]
    #[meta(docs = "datatype-xml-creating")]
    pub struct SetXmlOptionStmt {
        #[prefix(XML OPTION)]
        pub value: SetXmlOptionValue,
    }
}

recursa::ast_node! {
    /// `TRANSACTION SNAPSHOT Sconst`, the `set_rest_more` form that imports
    /// a snapshot (REL_17_11 gram.y 1788).
    ///
    /// It is not a `transaction_mode`: `SET TRANSACTION SNAPSHOT 'x'` takes
    /// no other mode, and `BEGIN` takes no snapshot.
    #[derive(Debug)]
    #[meta(docs = "sql-set-transaction")]
    pub struct SetTransactionSnapshot {
        #[prefix(TRANSACTION SNAPSHOT)]
        pub id: crate::ast::shared::expr::Sconst,
    }
}

recursa::ast_node! {
    /// PostgreSQL's `set_rest_more`: the `SET` forms of
    /// `FunctionSetResetClause` (REL_17_11 gram.y 1948).
    ///
    /// [`VariableSetRest`] is `set_rest`, which adds the two transaction
    /// forms to these arms. It inlines the arms in place of holding this
    /// node, so the arms appear twice; keep the two lists the same.
    ///
    /// `set_rest_more: CATALOG_P Sconst` has no variant, for the reason
    /// that [`VariableSetRest`] gives.
    #[derive(Debug)]
    pub enum SetRestMore {
        Role(SetRoleStmt),
        SessionAuthorization(SetSessionAuthStmt),
        TimeZone(SetTimeZoneStmt),
        XmlOption(SetXmlOptionStmt),
        Schema(SetSchemaStmt),
        Names(SetNamesStmt),
        TransactionSnapshot(SetTransactionSnapshot),
        // `var_name FROM CURRENT_P` shares its `var_name` head with
        // `Generic`, and only the token after the name tells them apart.
        FromCurrent(SetFromCurrentStmt),
        Generic(GenericSetRest),
        /// Added in 19: `generic_set: var_name TO NULL_P` (b73d13c:1727).
        #[config(since = pg19)]
        GenericNull(GenericSetNull),
    }
}

recursa::ast_node! {
    /// `SET set_rest_more`, the `SET` half of PostgreSQL's
    /// `FunctionSetResetClause` (REL_17_11 gram.y 1948). It takes no
    /// `LOCAL` or `SESSION` scope and no `TRANSACTION` mode list.
    #[derive(Debug)]
    #[prefix(SET)]
    #[meta(docs = "sql-createfunction: configuration_parameter")]
    pub struct FunctionSetStmt {
        pub rest: SetRestMore,
    }
}

recursa::ast_node! {
    /// PostgreSQL's `set_rest`, with its `set_rest_more` arms inlined: the
    /// statements allowed after each literal `SET`, `SET LOCAL`, or `SET
    /// SESSION` prefix.
    ///
    /// `set_rest_more: CATALOG_P Sconst` has no variant. Its gram.y action is
    /// an unconditional `ereport(ERROR)`, so the raw parser of every target
    /// version rejects `SET CATALOG 'x'`.
    #[derive(Debug)]
    #[meta(name = "Set Parameter Rest")]
    pub enum VariableSetRest {
        // `TRANSACTION SNAPSHOT` before `TRANSACTION transaction_mode_list`:
        // only the token after `TRANSACTION` tells them apart.
        TransactionSnapshot(SetTransactionSnapshot),
        Transaction(crate::ast::tcl::transaction::SetTransactionRest),
        SessionCharacteristics(crate::ast::tcl::transaction::SetSessionCharacteristicsRest),
        Role(SetRoleStmt),
        SessionAuthorization(SetSessionAuthStmt),
        TimeZone(SetTimeZoneStmt),
        XmlOption(SetXmlOptionStmt),
        Schema(SetSchemaStmt),
        Names(SetNamesStmt),
        // `set_rest_more: var_name FROM CURRENT_P`. It shares its `var_name`
        // head with `Generic`, and only the token after the name tells them
        // apart, so it comes first.
        FromCurrent(SetFromCurrentStmt),
        // `QualifiedName` admits several special-form keywords, so keep this
        // fallback after their literal-leading branches.
        Generic(GenericSetRest),
        /// Added in 19: `generic_set: var_name TO NULL_P` (b73d13c:1727).
        #[config(since = pg19)]
        GenericNull(GenericSetNull),
    }
}

recursa::ast_node! {
    /// PostgreSQL's `VariableSetStmt`.
    ///
    /// The three prefixes intentionally own their literal scope keywords rather
    /// than reducing through a `SetScope` nonterminal. This is gram.y's shape:
    /// after `SET SESSION`, `CHARACTERISTICS` can continue the unscoped
    /// `set_rest`, while every other following token enters the scoped one.
    #[derive(Debug)]
    #[meta(name = "Set Parameter Statement", description = "Change a run-time parameter.", docs = "sql-set")]
    pub enum VariableSetStmt {
        Unscoped(SetUnscoped),
        Local(SetLocal),
        Session(SetSession),
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct SetUnscoped {
        #[prefix(SET)]
        pub rest: VariableSetRest,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-set: LOCAL")]
    pub struct SetLocal {
        #[prefix(SET LOCAL)]
        pub rest: VariableSetRest,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[meta(docs = "sql-set: SESSION")]
    pub struct SetSession {
        #[prefix(SET SESSION)]
        pub rest: VariableSetRest,
    }
}

recursa::ast_node! {
    /// PostgreSQL's `generic_reset`: `var_name | ALL`.
    ///
    /// This is the whole `RESET` target of `ALTER SYSTEM`. A top-level
    /// `RESET` takes the wider [`ResetTarget`] (`reset_rest`), which adds the
    /// three special names.
    ///
    /// Variant ordering: `ALL` is a reserved keyword and `var_name` starts
    /// with a `ColId`, so the two are disjoint; `ALL` is first for clarity.
    #[derive(Debug)]
    pub enum GenericReset {
        #[token(ALL)]
        All,
        Name(crate::ast::shared::names::ParameterName),
    }
}

recursa::ast_node! {
    /// PostgreSQL's `reset_rest`: `generic_reset`, plus the three special
    /// names that spell out a GUC (`TIME ZONE` is `timezone`, and so on).
    ///
    /// Variant ordering: the multi-keyword names before `Generic`, whose
    /// `var_name` is a `ColId` and would otherwise take `SESSION`, `TIME` and
    /// `TRANSACTION` as a bare name.
    #[derive(Debug)]
    pub enum ResetTarget {
        #[token(SESSION AUTHORIZATION)]
        SessionAuth,
        #[token(TIME ZONE)]
        TimeZone,
        #[token(TRANSACTION ISOLATION LEVEL)]
        TransactionIsolationLevel,
        Generic(GenericReset),
    }
}

recursa::ast_node! {
    /// PostgreSQL's `VariableResetStmt`: `RESET reset_rest`.
    #[derive(Debug)]
    #[meta(description = "Restore a run-time parameter to its default value.", docs = "sql-reset")]
    pub struct ResetStmt {
        #[prefix(RESET)]
        pub target: ResetTarget,
    }
}

// --- SHOW ---

recursa::ast_node! {
    /// Target of a SHOW statement.
    ///
    /// Variant ordering: multi-token targets before single-token `Param`
    /// fallback so the specific forms are matched first.
    #[derive(Debug)]
    #[meta(docs = "sql-show: name")]
    pub enum ShowTarget {
        #[token(TRANSACTION ISOLATION LEVEL)]
        TransactionIsolationLevel,
        #[token(SESSION AUTHORIZATION)]
        SessionAuthorization,
        #[token(TIME ZONE)]
        TimeZone,
        #[token(ALL)]
        All,
        Param(crate::ast::shared::names::ParameterName),
    }
}

recursa::ast_node! {
    /// SHOW statement: `SHOW { name | ALL | TIME ZONE | SESSION AUTHORIZATION | TRANSACTION ISOLATION LEVEL }`.
    #[derive(Debug)]
    #[meta(description = "Show the value of a run-time parameter.", docs = "sql-show")]
    pub struct ShowStmt {
        #[prefix(SHOW)]
        pub target: ShowTarget,
    }
}

recursa::ast_node! {
    /// LOAD statement: `LOAD 'filename'` — forces loading of a shared library.
    #[derive(Debug)]
    #[meta(description = "Load a shared library file.", docs = "sql-load")]
    pub struct LoadStmt {
        #[prefix(LOAD)]
        pub filename: crate::ast::shared::expr::Sconst,
    }
}
