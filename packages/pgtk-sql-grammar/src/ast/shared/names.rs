/// Name-shaped AST primitives: qualified names, role names, type names,
/// operator names, and the rename/owner/schema action clauses that bundle them.
use crate::tokens::literal;

recursa::ast_node! {
    /// A comma-separated list of dotted names — Postgres' `any_name_list`.
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct NameList {
        #[sep(COMMA)]
        pub names: one_or_many!(AnyName),
    }
}

impl<'input> NameList<'input> {
    /// Number of names in the list.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether the list is empty (always false — `Seq1` requires one entry).
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

recursa::ast_node! {
    /// gram.y `name_list: name | name_list ',' name`, where `name` is a
    /// `ColId`: a list of plain names, which take no dot (issue #50).
    ///
    /// The objects that have no schema take it: `DROP` of an access method,
    /// an event trigger, an extension, a foreign-data wrapper, a language, a
    /// publication, a schema or a server (`drop_type_name`, REL_17_11 gram.y
    /// 6980), the `GRANT` targets `DATABASE`, `FOREIGN DATA WRAPPER`,
    /// `FOREIGN SERVER`, `LANGUAGE`, `SCHEMA`, `TABLESPACE` and `ALL ... IN
    /// SCHEMA`, and `ALTER DEFAULT PRIVILEGES IN SCHEMA`.
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct ColIdList {
        #[sep(COMMA)]
        pub names: one_or_many!(crate::tokens::ColId),
    }
}

impl<'input> ColIdList<'input> {
    /// Number of names in the list.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether the list is empty (always false — `Seq1` requires one entry).
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

recursa::ast_node! {
    /// A single role reference — gram.y `RoleSpec: NonReservedWord |
    /// CURRENT_ROLE | CURRENT_USER | SESSION_USER` (REL_17_11 17346).
    ///
    /// `public` is no keyword; gram.y's action recognises it by string, so it
    /// arrives through `Name`.
    ///
    /// Variant ordering: the three pseudo-roles lead with their own reserved
    /// keywords, which `NonReservedWord` does not admit.
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub enum RoleSpec {
        #[tok(CURRENT_ROLE)]
        CurrentRole,
        #[tok(CURRENT_USER)]
        CurrentUser,
        #[tok(SESSION_USER)]
        SessionUser,
        Name(RoleName),
    }
}

recursa::ast_node! {
    /// The `NonReservedWord` arm of gram.y `RoleSpec`. Its action rejects the
    /// name `none` (REL_17_11 gram.y 17361; REL_14_24 gram.y 15303), which it
    /// compares as a string, so a quoted `"none"` is rejected too.
    #[classify(name, fold = crate::ident::fold_role_name)]
    #[reject(
        one_of(name, "none"),
        code = "42939",
        message = "role name \"none\" is reserved",
        cite = "REL_17_11 gram.y 17361, RoleSpec",
    )]
    #[derive(Debug, PartialEq, Eq, Hash, derive_more :: Deref)]
    pub struct RoleName {
        #[deref]
        pub name: crate::tokens::NonReservedWord,
    }
}

recursa::ast_node! {
    /// gram.y `RoleId: RoleSpec` (REL_17_11 gram.y 17305-17344): a role name
    /// that a statement creates or renames. `CREATE ROLE`, `CREATE USER`,
    /// `CREATE GROUP` and the `RENAME TO` forms of `ALTER ROLE`, `ALTER
    /// USER` and `ALTER GROUP` take it.
    ///
    /// The action rejects every `RoleSpec` that is no plain name: `public`
    /// and the three pseudo-roles, each with its own message, and `RoleSpec`
    /// itself rejects `none` (issue #53). The word is a `RoleSpec` word, so
    /// the pseudo-role keywords reach the action and get its message.
    /// PostgreSQL 14 has the same checks (REL_14_24 gram.y 15249-15328).
    #[classify(name, fold = crate::ident::fold_role_name)]
    #[reject(
        one_of(name, "none"),
        code = "42939",
        message = "role name \"none\" is reserved",
        cite = "REL_17_11 gram.y 17361, RoleSpec",
    )]
    #[reject(
        one_of(name, "public"),
        code = "42939",
        message = "role name \"public\" is reserved",
        cite = "REL_17_11 gram.y 17315, RoleId",
    )]
    #[reject(
        one_of(name, "SESSION_USER"),
        code = "42939",
        message = "SESSION_USER cannot be used as a role name here",
        cite = "REL_17_11 gram.y 17322, RoleId",
    )]
    #[reject(
        one_of(name, "CURRENT_USER"),
        code = "42939",
        message = "CURRENT_USER cannot be used as a role name here",
        cite = "REL_17_11 gram.y 17329, RoleId",
    )]
    #[reject(
        one_of(name, "CURRENT_ROLE"),
        code = "42939",
        message = "CURRENT_ROLE cannot be used as a role name here",
        cite = "REL_17_11 gram.y 17336, RoleId",
    )]
    #[derive(Debug, PartialEq, Eq, Hash, derive_more :: Deref)]
    pub struct RoleId {
        #[deref]
        pub name: crate::tokens::RoleSpecWord,
    }
}

recursa::ast_node! {
    /// A comma-separated list of roles — Postgres' `role_list`.
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct RoleList {
        #[sep(COMMA)]
        pub roles: one_or_many!(RoleSpec),
    }
}

impl<'input> RoleList<'input> {
    /// Number of roles in the list.
    pub fn len(&self) -> usize {
        self.roles.len()
    }

    /// Whether the list is empty (always false — `Seq1` requires one entry).
    pub fn is_empty(&self) -> bool {
        self.roles.is_empty()
    }
}

/// A type-name reference — Postgres' `Typename` as it appears in
/// `DROP TYPE` / `DROP DOMAIN` / `DROP CAST`.
///
/// The corpus only exercises simple (possibly qualified) type names and
/// keyword-spelled built-in types in these positions, so this delegates to
/// the expression-level `TypeName`. Array suffixes and `%TYPE` are not used
/// by any DROP corpus statement.
pub use crate::ast::shared::expr::TypeName;

recursa::ast_node! {
    /// A comma-separated list of type names — Postgres' `type_name_list`.
    ///
    /// Items are `CastType` rather than bare `TypeName` so the array suffix
    /// (`int[]`, `text[]`) survives. PG's `type_name_list` is built from
    /// `Typename`, which includes the `[]`/`[N]` array suffix(es) — the bare
    /// `TypeName` enum in pgtk-sql models only `SimpleTypename`.
    #[derive(Debug, PartialEq, Eq)]
    pub struct TypeNameList {
        #[sep(COMMA)]
        pub types: one_or_many!(crate::ast::shared::expr::CastType),
    }
}

recursa::ast_node! {
    /// The `(...)` argument signature on `DROP AGGREGATE name(...)`.
    ///
    /// The corpus only exercises `(*)` (zero-argument aggregate) and a plain
    /// comma-separated type list. The ordered-set `(... ORDER BY ...)` forms and
    /// named/moded `aggr_arg`s are not used by any DROP corpus statement.
    #[derive(Debug, PartialEq, Eq)]
    pub enum AggregateArgs {
        #[tok(LPAREN, STAR, RPAREN)]
        /// `(*)` — the zero-argument aggregate (spelled like `COUNT(*)`).
        Star,
        /// `(type, ...)` — explicit argument type list.
        Types(AggregateArgTypeList),
    }
}

recursa::ast_node! {
    /// The parenthesized type list of `aggregate_with_argtypes`.
    ///
    /// The parentheses surround the whole list; a field-level attachment would
    /// bind to each element and declare `(int), (text)`.
    #[derive(Debug, PartialEq, Eq, derive_more :: Deref)]
    #[tok(LPAREN, this, RPAREN)]
    pub struct AggregateArgTypeList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(TypeName),
    );
}

recursa::ast_node! {
    /// gram.y `qualified_name: ColId | ColId indirection` (REL_17_11 gram.y
    /// 17153): `name`, `schema.name` or `catalog.schema.name`. The name of a
    /// relation.
    ///
    /// The action of the second form (`makeRangeVarFromQualifiedName`,
    /// REL_17_11 gram.y 19205-19236) rejects a name of more than three parts
    /// ("improper qualified name (too many dotted names)"), so the type has
    /// at most three (issue #50). The rejection is structural: a declared
    /// rejection reads one item of a list, and has no rule that counts the
    /// items. PostgreSQL 14 makes the same check in the `qualified_name`
    /// action itself (REL_14_24 gram.y 15103).
    ///
    /// Must NOT collide with `Expr::QualRef` because `QualifiedName` is only
    /// used in non-expression positions (FROM targets, DROP targets, ALTER
    /// targets, etc.).
    ///
    /// kwlist.h makes `current_schema` a `TYPE_FUNC_NAME_KEYWORD`, so it is no
    /// `ColId`, and an unquoted `CURRENT_SCHEMA` cannot start a name: the
    /// [`crate::tokens::ColId`] of `first` does not admit it (issues #95 and
    /// #103).
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct QualifiedName {
        /// The first part is a `ColId`, so `verbose`, `full` and the other
        /// `type_func_name` keywords are not object names.
        pub first: crate::tokens::ColId,
        /// The second and the third part.
        pub rest: Option<boxed!(QualifiedNameRest)>,
    }
}

recursa::ast_node! {
    /// The parts of a [`QualifiedName`] after its first: `.name` or
    /// `.schema.name`.
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct QualifiedNameRest {
        pub second: QualifiedNamePart,
        pub third: Option<QualifiedNamePart>,
    }
}

recursa::ast_node! {
    /// One `'.' attr_name` of gram.y `indirection` or `attrs`: each part
    /// after a dot is `attr_name`, a `ColLabel` (any keyword class).
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct QualifiedNamePart {
        #[tok(DOT, this)]
        pub name: crate::tokens::ColLabel,
    }
}

impl<'input> QualifiedName<'input> {
    /// The parts, the first one first.
    pub fn parts(&self) -> Vec<&str> {
        let mut parts = vec![self.first.text()];
        if let Some(rest) = &self.rest {
            parts.push(rest.second.name.text());
            if let Some(third) = &rest.third {
                parts.push(third.name.text());
            }
        }
        parts
    }

    /// Returns the final (object) name part.
    pub fn object(&self) -> &str {
        match &self.rest {
            Some(rest) => match &rest.third {
                Some(third) => third.name.text(),
                None => rest.second.name.text(),
            },
            None => self.first.text(),
        }
    }

    /// Number of dotted parts, `catalog.schema.name` being three.
    pub fn len(&self) -> usize {
        match &self.rest {
            None => 1,
            Some(rest) => 2 + usize::from(rest.third.is_some()),
        }
    }

    /// A qualified name always has one part.
    pub fn is_empty(&self) -> bool {
        false
    }
}

recursa::ast_node! {
    /// gram.y `any_name: ColId | ColId attrs` (REL_17_11 gram.y 7003): a
    /// dotted name with any number of parts. The raw parser takes every
    /// length; only the catalog lookup rejects a name that is too long.
    ///
    /// Variant ordering: both start with the same three parts; `Long` takes
    /// the `.` after the third.
    ///
    /// `Long` is `#[implausible]`: `DeconstructQualifiedName` (`namespace.c`)
    /// refuses every name of four parts or more with `42601 improper qualified
    /// name (too many dotted names)`, so a plausible sample does not choose it
    /// (issue #116). The round trip still samples it.
    ///
    /// Where the last part names a column, four parts are correct, and the
    /// type is [`AnyColumnName`].
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub enum AnyName {
        /// Four parts or more.
        #[implausible]
        Long(boxed!(LongAnyName)),
        /// One, two or three parts.
        Short(QualifiedName),
    }
}

recursa::ast_node! {
    /// An [`AnyName`] of four parts or more.
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct LongAnyName {
        pub first: crate::tokens::ColId,
        pub second: QualifiedNamePart,
        pub third: QualifiedNamePart,
        pub more: one_or_many!(QualifiedNamePart),
    }
}

impl<'input> LongAnyName<'input> {
    /// The parts, the first one first.
    pub fn parts(&self) -> Vec<&str> {
        let mut parts = vec![
            self.first.text(),
            self.second.name.text(),
            self.third.name.text(),
        ];
        parts.extend(self.more.iter().map(|part| part.name.text()));
        parts
    }
}

impl<'input> AnyName<'input> {
    /// The parts, the first one first.
    pub fn parts(&self) -> Vec<&str> {
        match self {
            Self::Long(name) => name.parts(),
            Self::Short(name) => name.parts(),
        }
    }

    /// Returns the final (object) name part.
    pub fn object(&self) -> &str {
        match self {
            Self::Long(name) => name.more.last().name.text(),
            Self::Short(name) => name.object(),
        }
    }

    /// Number of dotted parts.
    pub fn len(&self) -> usize {
        match self {
            Self::Long(name) => 3 + name.more.len(),
            Self::Short(name) => name.len(),
        }
    }

    /// A name always has one part.
    pub fn is_empty(&self) -> bool {
        false
    }
}

recursa::ast_node! {
    /// gram.y `any_name` where the last part names a column: `COMMENT ON
    /// COLUMN`, `SECURITY LABEL ON COLUMN` and the `OWNED BY` of a sequence.
    /// The raw parser takes every length, as it does for an [`AnyName`].
    ///
    /// The parts before the column are the name of its relation, so
    /// `database.schema.table.column` is correct (issue #203).
    ///
    /// Variant ordering: all start with the same parts, and the longest is
    /// first.
    ///
    /// `Long` is `#[implausible]`: `makeRangeVarFromNameList` (`namespace.c`)
    /// refuses a relation of four parts or more with `42601 improper relation
    /// name (too many dotted names)`.
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub enum AnyColumnName {
        /// Five parts or more.
        #[implausible]
        Long(boxed!(LongColumnName)),
        /// `database.schema.table.column`.
        Database(boxed!(DatabaseColumnName)),
        /// One, two or three parts.
        Short(QualifiedName),
    }
}

recursa::ast_node! {
    /// An [`AnyColumnName`] of four parts: `database.schema.table.column`.
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct DatabaseColumnName {
        pub database: crate::tokens::ColId,
        pub schema: QualifiedNamePart,
        pub table: QualifiedNamePart,
        pub column: QualifiedNamePart,
    }
}

recursa::ast_node! {
    /// An [`AnyColumnName`] of five parts or more.
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub struct LongColumnName {
        pub first: crate::tokens::ColId,
        pub second: QualifiedNamePart,
        pub third: QualifiedNamePart,
        pub fourth: QualifiedNamePart,
        pub more: one_or_many!(QualifiedNamePart),
    }
}

impl<'input> AnyColumnName<'input> {
    /// The parts, the first one first.
    pub fn parts(&self) -> Vec<&str> {
        match self {
            Self::Long(name) => {
                let mut parts = vec![
                    name.first.text(),
                    name.second.name.text(),
                    name.third.name.text(),
                    name.fourth.name.text(),
                ];
                parts.extend(name.more.iter().map(|part| part.name.text()));
                parts
            }
            Self::Database(name) => vec![
                name.database.text(),
                name.schema.name.text(),
                name.table.name.text(),
                name.column.name.text(),
            ],
            Self::Short(name) => name.parts(),
        }
    }

    /// The last part: the name of the column.
    pub fn column(&self) -> &str {
        match self {
            Self::Long(name) => name.more.last().name.text(),
            Self::Database(name) => name.column.name.text(),
            Self::Short(name) => name.object(),
        }
    }

    /// Number of dotted parts.
    pub fn len(&self) -> usize {
        match self {
            Self::Long(name) => 4 + name.more.len(),
            Self::Database(_) => 4,
            Self::Short(name) => name.len(),
        }
    }

    /// A name always has one part.
    pub fn is_empty(&self) -> bool {
        false
    }
}

recursa::ast_node! {
    /// `. ColId` — one more part of a [`ParameterName`].
    #[derive(Debug, derive_more :: Deref)]
    #[tok(DOT, this)]
    pub struct ParameterNamePart(#[deref] pub crate::tokens::ColId);
}

recursa::ast_node! {
    /// The name of a configuration parameter: gram.y `var_name: ColId |
    /// var_name '.' ColId` (`SET`, `SHOW`, `RESET`), and `parameter_name`,
    /// which has the same form (`GRANT ... ON PARAMETER`, added in 15).
    ///
    /// Each part is a `ColId`, not the `ColLabel` of an [`AnyName`], so
    /// `SET a.select = 1` is a syntax error (issue #204). PostgreSQL accepts a
    /// name of any length: `SET a.b.c.d = 1` sets a parameter.
    #[derive(Debug)]
    pub struct ParameterName {
        pub first: crate::tokens::ColId,
        pub rest: zero_or_many!(ParameterNamePart),
    }
}

impl<'input> ParameterName<'input> {
    /// The parts, the first one first.
    pub fn parts(&self) -> Vec<&str> {
        let mut parts = vec![self.first.text()];
        parts.extend(self.rest.iter().map(|part| part.0.text()));
        parts
    }
}

recursa::ast_node! {
    /// `RENAME TO new_name` — the rename action shared by many ALTER
    /// statements. Postgres routes most of these through `RenameStmt`, but
    /// pgtk-sql keeps one LR production family per leading `ALTER objtype ...`
    /// form, so each `Alter*Stmt` re-models its own rename branch.
    #[derive(Debug)]
    pub struct RenameTo {
        #[tok(RENAME, TO, this)]
        pub new_name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// `OWNER TO RoleSpec` — the owner-change action shared by many ALTER
    /// statements. Postgres routes most of these through `AlterOwnerStmt`,
    /// but pgtk-sql keeps one LR production family per leading
    /// `ALTER objtype ...` form, so each `Alter*Stmt` re-models its own owner
    /// branch.
    #[derive(Debug)]
    pub struct OwnerTo {
        #[tok(OWNER, TO, this)]
        pub new_owner: RoleSpec,
    }
}

recursa::ast_node! {
    /// `SET SCHEMA name` — the set-schema action shared by ALTER FOREIGN
    /// TABLE, ALTER TABLE, ALTER VIEW, ALTER MATERIALIZED VIEW, etc.
    /// Postgres routes most of these through `AlterObjectSchemaStmt`, but
    /// pgtk-sql keeps one LR production family per leading `ALTER objtype ...`
    /// form, so each `Alter*Stmt` re-models its own set-schema branch.
    #[derive(Debug)]
    pub struct SetSchemaClause {
        #[tok(SET, SCHEMA, this)]
        pub new_schema: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// A single (unqualified) operator name — Postgres' `all_Op` rule
    /// (`Op | MathOp`).
    ///
    /// `all_Op` is a lexer class in PG that absorbs any operator-character
    /// sequence, plus the single-char `MathOp`s (`+ - * / % ^ < > =`) and the
    /// 2-char comparisons `<= >= <>`. In recursa's logos token model every
    /// distinct multi-char operator gets its own punct token (`Lte`, `Gte`,
    /// `Neq`, `TripleEq`, `BangEqEq`, `BangEqMinus`, `LtLtLt`, …), so this enum
    /// must enumerate every punct token whose spelling is made of operator
    /// characters (`+ - * / % ^ < > = ~ ! @ # & | ?`). Anything else falls into
    /// the multi-char catch-all `CustomOp`.
    ///
    /// Variant ordering: peek regexes are exact per-variant (each variant maps
    /// to exactly one token kind), so disambiguation is unambiguous regardless
    /// of order. Variants are grouped by leading char for readability.
    ///
    /// `FatArrow` (`=>`) is deliberately omitted: PG explicitly rejects `=>` as
    /// an operator name, and excluding it lets the few corpus `CREATE OPERATOR
    /// =>` lines surface as file-level parse errors, matching
    /// PG's rejection on both sides of the differential oracle.
    #[derive(Debug)]
    pub enum OperatorName {
        // Multi-char tokens whose spelling is purely operator chars. Each is
        // a single logos token kind so their peek regexes are disjoint.
        #[tok(STARLTE)]
        StarLte,
        #[tok(STARGTE)]
        StarGte,
        #[tok(STARNEQ)]
        StarNeq,
        #[tok(STARLT)]
        StarLt,
        #[tok(STARGT)]
        StarGt,
        #[tok(STAREQ)]
        StarEq,
        #[tok(TRIPLEEQ)]
        TripleEq,
        #[tok(BANGEQEQ)]
        BangEqEq,
        #[tok(BANGEQMINUS)]
        BangEqMinus,
        #[tok(BANGEQ)]
        BangEq,
        #[tok(LTLTLT)]
        LtLtLt,
        #[tok(LTLTEQ)]
        LtLtEq,
        #[tok(LTLTPIPE)]
        LtLtPipe,
        #[tok(LTMINUSGT)]
        LtMinusGt,
        #[tok(LTLT)]
        LtLt,
        #[tok(LTCARET)]
        LtCaret,
        #[tok(LTAT)]
        LtAt,
        #[tok(GTGTGT)]
        GtGtGt,
        #[tok(GTGTEQ)]
        GtGtEq,
        #[tok(GTGT)]
        GtGt,
        #[tok(GTCARET)]
        GtCaret,
        #[tok(HASHARROWARROW)]
        HashArrowArrow,
        #[tok(HASHARROW)]
        HashArrow,
        #[tok(HASHHASH)]
        HashHash,
        #[tok(HASHMINUS)]
        HashMinus,
        #[tok(ARROWARROW)]
        ArrowArrow,
        #[tok(ARROW)]
        Arrow,
        #[tok(MINUSPIPEMINUS)]
        MinusPipeMinus,
        #[tok(PIPEGTGT)]
        PipeGtGt,
        #[tok(PIPEAMPGT)]
        PipeAmpGt,
        #[tok(PIPEPIPESLASH)]
        PipePipeSlash,
        #[tok(CONCAT)]
        Concat,
        #[tok(PIPESLASH)]
        PipeSlash,
        #[tok(QUESTIONPIPEPIPE)]
        QuestionPipePipe,
        #[tok(QUESTIONDASHPIPE)]
        QuestionDashPipe,
        #[tok(QUESTIONPIPE)]
        QuestionPipe,
        #[tok(QUESTIONAMP)]
        QuestionAmp,
        #[tok(QUESTIONHASH)]
        QuestionHash,
        #[tok(QUESTIONDASH)]
        QuestionDash,
        #[tok(ATATAT)]
        AtAtAt,
        #[tok(ATMINUSAT)]
        AtMinusAt,
        #[tok(ATHASHAT)]
        AtHashAt,
        #[tok(ATPLUSAT)]
        AtPlusAt,
        #[tok(ATAT)]
        AtAt,
        #[tok(ATQUESTION)]
        AtQuestion,
        #[tok(ATGT)]
        AtGt,
        #[tok(AMPLTPIPE)]
        AmpLtPipe,
        #[tok(AMPAMP)]
        AmpAmp,
        #[tok(AMPLT)]
        AmpLt,
        #[tok(AMPGT)]
        AmpGt,
        #[tok(TILDELEQTILDE)]
        TildeLeqTilde,
        #[tok(TILDEGEQTILDE)]
        TildeGeqTilde,
        #[tok(TILDELTTILDE)]
        TildeLtTilde,
        #[tok(TILDEGTTILDE)]
        TildeGtTilde,
        #[tok(BANGTILDETILDESTAR)]
        BangTildeTildeStar,
        #[tok(TILDETILDESTAR)]
        TildeTildeStar,
        #[tok(BANGTILDETILDE)]
        BangTildeTilde,
        #[tok(TILDETILDE)]
        TildeTilde,
        #[tok(BANGTILDESTAR)]
        BangTildeStar,
        #[tok(TILDESTAR)]
        TildeStar,
        #[tok(BANGTILDE)]
        BangTilde,
        #[tok(TILDEEQ)]
        TildeEq,
        #[tok(CARETAT)]
        CaretAt,
        // Single-char punct tokens (the `MathOp` set plus the bare operator
        // characters PG treats as operator chars).
        #[tok(LTE)]
        Lte,
        #[tok(GTE)]
        Gte,
        #[tok(NEQ)]
        Neq,
        #[tok(PLUS)]
        Plus,
        #[tok(MINUS)]
        Minus,
        #[tok(STAR)]
        Star,
        #[tok(SLASH)]
        Slash,
        #[tok(PERCENT)]
        Percent,
        #[tok(CARET)]
        Caret,
        #[tok(LT)]
        Lt,
        #[tok(GT)]
        Gt,
        #[tok(EQ)]
        Eq,
        #[tok(TILDE)]
        Tilde,
        #[tok(ATSIGN)]
        At,
        #[tok(POUND)]
        Pound,
        #[tok(AMP)]
        Amp,
        #[tok(PIPE)]
        Pipe,
        #[tok(QUESTION)]
        Question,
        // Multi-char catch-all. Listed last because each of the specific punct
        // tokens above wins at the lexer level (logos longest-match-wins with
        // declaration order tiebreaker); only operator names that don't match
        // any specific token end up as `CustomOp`.
        Custom(literal::CustomOp),
    }
}

recursa::ast_node! {
    /// A possibly schema-qualified operator name — Postgres' `any_operator`.
    ///
    /// Postgres allows arbitrary prefixes of `ColId.` parts (e.g., `pg_catalog.+`,
    /// `schema_op1.#*#`). Modelled as an enum so the peek set covers both the
    /// `Ident.` qualified path and every bare-operator first-token from
    /// [`OperatorName`].
    ///
    /// Variant ordering: `Qualified` starts with `Ident`, `Plain` starts with a
    /// punct/operator token. Their first sets are disjoint, so order is for
    /// clarity.
    #[derive(Debug)]
    pub enum QualifiedOperatorName {
        /// `[schema.]op` — at least one `Ident.` segment followed by an
        /// `OperatorName`.
        Qualified(QualifiedOperatorPath),
        /// Bare operator name with no schema qualifier.
        Plain(OperatorName),
    }
}

recursa::ast_node! {
    /// A schema-qualified operator name: one or more `Ident.` segments followed
    /// by an `OperatorName`.
    #[derive(Debug)]
    pub struct QualifiedOperatorPath {
        pub first: QualifiedOperatorPrefix,
        pub rest: zero_or_many!(QualifiedOperatorPrefix),
        pub name: OperatorName,
    }
}

recursa::ast_node! {
    /// One `Ident.` segment of a qualified operator name's schema prefix.
    #[derive(Debug)]
    pub struct QualifiedOperatorPrefix {
        #[tok(this, DOT)]
        pub name: crate::tokens::ColId,
    }
}

recursa::ast_node! {
    /// One side of an `oper_argtypes` pair: a type name, or `NONE` —
    /// PostgreSQL's missing-operand marker on a unary operator.
    ///
    /// `NONE` is a `COL_NAME` keyword, and `Typename`'s `type_function_name`
    /// path admits only `UNRESERVED` and `TYPE_FUNC_NAME` keywords, so
    /// [`TypeName`] does not reach it. gram.y likewise spells
    /// `'(' NONE ',' Typename ')'` as its own `oper_argtypes` alternative rather
    /// than widening the type name.
    ///
    /// Variant ordering: `None` first, because the literal `NONE` keyword is the
    /// specific match and `Type` would otherwise have to reject it.
    #[derive(Debug)]
    pub enum OperatorArgType {
        #[tok(NONE)]
        None,
        Type(TypeName),
    }
}

impl<'input> OperatorArgType<'input> {
    /// Returns the named type, or `None` for the `NONE` marker.
    pub fn type_name(&self) -> Option<&TypeName<'input>> {
        match self {
            OperatorArgType::None => Option::None,
            OperatorArgType::Type(type_name) => Some(type_name),
        }
    }
}

recursa::ast_node! {
    /// `(left, right)` argument-type signature on `operator_with_argtypes` —
    /// Postgres' `oper_argtypes` (REL_17_11 gram.y 8987-9002):
    ///
    /// ```text
    /// '(' Typename ',' Typename ')'
    /// | '(' NONE ',' Typename ')'    /* left unary */
    /// | '(' Typename ',' NONE ')'    /* right unary */
    /// ```
    ///
    /// gram.y has no `(NONE, NONE)` alternative, so that pair is a syntax
    /// error (issue #54). `Prefix` is the left-unary form. `Pair` parses the
    /// other two once and lets [`OperatorArgType`] carry the right `NONE`;
    /// [`Self::left`] and [`Self::right`] read the operands back.
    ///
    /// Variant ordering: the forms part on the token after `(`, where only
    /// `Prefix` takes `NONE`.
    #[derive(Debug)]
    pub enum OperatorArgtypes {
        /// `(NONE, right)`.
        Prefix(#[tok(LPAREN, NONE, COMMA, this, RPAREN)] TypeName),
        /// `(left, right)` or `(left, NONE)`.
        Pair(OperatorArgPair),
    }
}

recursa::ast_node! {
    /// `(Typename, Typename)` or `(Typename, NONE)` of gram.y `oper_argtypes`.
    #[derive(Debug)]
    #[tok(LPAREN, this, RPAREN)]
    pub struct OperatorArgPair {
        pub left_type: TypeName,
        #[tok(COMMA, this)]
        pub right_type: OperatorArgType,
    }
}

impl<'input> OperatorArgtypes<'input> {
    /// Returns the left operand type, or `None` for PostgreSQL's unary
    /// `(NONE, right)` spelling.
    pub fn left(&self) -> Option<&TypeName<'input>> {
        match self {
            Self::Prefix(_) => None,
            Self::Pair(pair) => Some(&pair.left_type),
        }
    }

    /// Returns the right operand type, or `None` for PostgreSQL's unary
    /// `(left, NONE)` spelling.
    pub fn right(&self) -> Option<&TypeName<'input>> {
        match self {
            Self::Prefix(right) => Some(right),
            Self::Pair(pair) => pair.right_type.type_name(),
        }
    }
}

recursa::ast_node! {
    /// `any_operator oper_argtypes` — Postgres' `operator_with_argtypes`. The
    /// full reference to a specific operator (including overload signature)
    /// used by `DROP OPERATOR`, `ALTER OPERATOR`, `COMMENT ON OPERATOR`,
    /// `SECURITY LABEL ON OPERATOR`, etc.
    #[derive(Debug)]
    pub struct OperatorWithArgtypes {
        pub name: QualifiedOperatorName,
        pub args: OperatorArgtypes,
    }
}

recursa::ast_node! {
    /// gram.y:13757 `relation_expr: qualified_name | extended_relation_expr`
    /// with gram.y:13771 `extended_relation_expr: qualified_name '*' | ONLY
    /// qualified_name | ONLY '(' qualified_name ')'`: the table a statement
    /// names, with its inheritance marker.
    ///
    /// `ONLY` excludes inheritance children, and a trailing `*` states the
    /// default, that they are included. The two never combine: `ONLY t *` is a
    /// syntax error, which a pair of flags cannot say. Every statement that
    /// gram.y gives a `relation_expr` holds this one node: `LOCK`, `TRUNCATE`,
    /// `ALTER TABLE`, `ALTER FOREIGN TABLE`, `CREATE INDEX`, `UPDATE`,
    /// `DELETE`, `MERGE`, `TABLE` and the publication table list. A `FROM`
    /// item has the same forms, written with its alias and sample in
    /// `crate::ast::dml::select`.
    ///
    /// Variant ordering: `Only` leads with the keyword, `Named` with a name.
    #[derive(Debug)]
    pub enum RelationExpr {
        /// `ONLY name` or `ONLY ( name )`.
        Only(OnlyRelation),
        /// `name` or `name *`.
        Named(InheritedRelation),
    }
}

recursa::ast_node! {
    /// gram.y `extended_relation_expr`'s two `ONLY` forms: `ONLY
    /// qualified_name | ONLY '(' qualified_name ')'`. Neither takes a `*`.
    ///
    /// Variant ordering: the forms part on the `(` after `ONLY`.
    #[derive(Debug)]
    pub enum OnlyRelation {
        Parens(#[tok(ONLY, this)] ParenthesizedQualifiedName),
        Plain(#[tok(ONLY, this)] QualifiedName),
    }
}

recursa::ast_node! {
    /// `'(' qualified_name ')'` after `ONLY`.
    #[derive(Debug, derive_more :: Deref)]
    pub struct ParenthesizedQualifiedName {
        #[tok(LPAREN, this, RPAREN)]
        #[deref]
        pub name: QualifiedName,
    }
}

recursa::ast_node! {
    /// `name [*]`: a relation with its inheritance children, the default.
    #[derive(Debug)]
    pub struct InheritedRelation {
        pub name: QualifiedName,
        #[presence(STAR)]
        #[pretty(break_before = soft)]
        pub star: bool,
    }
}

impl<'input> RelationExpr<'input> {
    /// The relation's name, whichever form wraps it.
    pub fn name(&self) -> &QualifiedName<'input> {
        match self {
            Self::Only(only) => only.name(),
            Self::Named(relation) => &relation.name,
        }
    }

    /// Whether `ONLY` excludes the inheritance children.
    pub fn is_only(&self) -> bool {
        matches!(self, Self::Only(_))
    }
}

impl<'input> OnlyRelation<'input> {
    /// The relation's name, with or without its parentheses.
    pub fn name(&self) -> &QualifiedName<'input> {
        match self {
            Self::Parens(name) => &name.name,
            Self::Plain(name) => name,
        }
    }
}
