//! SQL expression AST: gram.y's `a_expr` as an ordinary left-recursive enum,
//! plus `b_expr` as the restricted expression `BExpr`.
//!
//! Holds atoms, prefix operators (`NOT`, unary minus, the prefix operator
//! spellings), infix operators (`AND`, `OR`, comparisons, arithmetic) and
//! postfix operators (`::` cast, `IS [NOT] TRUE/FALSE/UNKNOWN/NULL`,
//! `IN (list)`). Which of two operators binds tighter is decided only by the
//! `precedence { ... }` block of [`crate::tokens`], which mirrors
//! `gram.y:829-908`.
use crate::ast::dml::values::Subquery;
use crate::tokens::literal;

recursa::ast_node! {
    /// One PostgreSQL string value, either a single literal or a scanner-valid
    /// newline-concatenated sequence. The sequence is one lexical token so ignored
    /// block-comment trivia cannot disappear between its fragments.
    #[derive(Debug)]
    #[meta(name = "Plain String Literal")]
    pub enum StringLitSeq0 {
        Sequence(literal::StringLitSequence),
        Single(literal::StringLit),
    }
}

recursa::ast_node! {
    /// gram.y `Sconst`: a string constant in each of its spellings. gram.y
    /// `Sconst` is `SCONST` (REL_17_11 gram.y 17297), which scan.l gives for
    /// the plain `'…'` form, a continued `'…'` form (`quotecontinue`), the
    /// `E'…'` (escape) form and a dollar-quoted `$tag$…$tag$` form. scan.l
    /// gives `USCONST` for `U&'…'`, and parser.c (`base_yylex`) makes it
    /// `SCONST` after it reads an optional `UESCAPE` clause (REL_17_11
    /// parser.c 316-319, gram.y 686-687). So a `U&'…'` string is an `Sconst`
    /// in each rule, with its `UESCAPE` clause (issues #74 and #93).
    ///
    /// A bit string (`B'…'`) and a hex string (`X'…'`) are not an `Sconst`:
    /// scan.l makes them `BCONST` and `XCONST` tokens. So they have no variant
    /// here (issue #52).
    #[derive(Debug)]
    #[meta(docs = "sql-syntax-strings")]
    pub enum Sconst {
        Unicode(UnicodeStringLitWithEscape),
        /// scan.l refuses an incorrect Unicode escape (issue #95).
        #[validate(crate::ast::validation::escape_sconst)]
        Escape(literal::EscapeStringLit),
        Dollar(literal::DollarStringLit),
        Sequence(literal::StringLitSequence),
        Plain(literal::StringLit),
    }
}

recursa::ast_node! {
    /// Content inside IN parentheses: either a subquery or expression list.
    ///
    /// PG's `in_expr` is either `select_with_parens` or `'(' expr_list ')'`.
    /// pgtk-sql shares the enclosing delimiters: the `Subquery` arm is
    /// `select_no_parens`, and a `select_with_parens` written inside it is
    /// absorbed by the sub-select, the way gram.y absorbs it (REL_17_11
    /// gram.y 12652-12656). This keeps both the expression-list form
    /// (`IN ((SELECT 1), (SELECT 2))`) and the grouped set query
    /// (`IN ((SELECT 1) UNION SELECT 2)`) reachable.
    ///
    /// The bare `Subquery` branch still wins on its non-`(` leading tokens
    /// (`SELECT`, `VALUES`, `TABLE`, `WITH`), where only `Subquery` has an LR
    /// action.
    #[derive(Debug)]
    #[meta(name = "IN Operand")]
    pub enum InContent {
        Exprs(#[sep(COMMA)] one_or_many!(Expr)),
        Subquery(boxed!(Subquery)),
    }
}

recursa::ast_node! {
    /// `IN (expr, ...)` or `IN (subquery)` postfix suffix.
    #[derive(Debug, derive_more :: Deref)]
    #[meta(docs = "functions-comparisons-in-scalar")]
    pub struct InList(
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        #[deref]
        pub InContent,
    );
}

recursa::ast_node! {
    /// `'(' Iconst ')'`: the precision of `TIMESTAMP`, `TIME`, `INTERVAL` and
    /// `SECOND` (REL_17_11 gram.y `ConstDatetime` 14622, `ConstInterval '('
    /// Iconst ')'` 14350 and 17274, `interval_second` 14737). Unlike the
    /// `expr_list` of [`TypePrecision`], it takes one unsigned integer that
    /// fits in `int32` (issue #88).
    #[derive(Debug, PartialEq, Eq, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    #[meta(name = "Integer Precision")]
    pub struct IconstPrecision {
        #[deref]
        pub value: literal::IntegerLit,
    }
}

recursa::ast_node! {
    /// gram.y `opt_type_modifiers: '(' expr_list ')'`: `(10,2)`, `(3,-6)`,
    /// `(Point,4326)`. PostgreSQL refuses a modifier that is no constant and no
    /// identifier when it analyzes the statement, not when it parses it.
    #[derive(Debug, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct TypePrecision {
        #[sep(COMMA)]
        #[deref]
        pub args: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// gram.y `Numeric` (REL_17_11 14407-14465): the numeric and boolean type
    /// names. Only `FLOAT` takes a precision, which is one `Iconst`
    /// (`opt_float`); only `DECIMAL`, `DEC` and `NUMERIC` take type modifiers
    /// (`opt_type_modifiers`). The others take none, so `int(5)` is a syntax
    /// error (issue #88).
    #[derive(Debug)]
    #[meta(docs = "datatype-numeric")]
    pub enum NumericType {
        #[token(INT)]
        Int,
        #[token(INTEGER)]
        Integer,
        #[token(SMALLINT)]
        Smallint,
        #[token(BIGINT)]
        Bigint,
        #[token(REAL)]
        Real,
        Float(FloatType),
        #[token(DOUBLE PRECISION)]
        DoublePrecision,
        Decimal(DecimalType),
        #[token(BOOLEAN)]
        Boolean,
    }
}

recursa::ast_node! {
    /// gram.y `FLOAT_P opt_float`.
    #[derive(Debug, PartialEq, Eq)]
    #[prefix(FLOAT)]
    #[meta(docs = "datatype-float")]
    pub struct FloatType {
        pub precision: Option<FloatPrecision>,
    }
}

recursa::ast_node! {
    /// gram.y `opt_float: '(' Iconst ')'` (REL_17_11 14467-14487). The action
    /// refuses a precision below 1 or above 53, each with its own message, at
    /// the `Iconst` (`parser_errposition(@2)`). The fold reads the value, so
    /// leading zeros, and from 16 a radix prefix and `_` separators, give the
    /// same answer as the decimal spelling (issue #88). PostgreSQL 14 has the
    /// same check (REL_14_24 gram.y 12948 and 12957).
    #[classify(value, fold = crate::tokens::literal::float_precision_class)]
    #[reject(
        one_of(value, "below_1"),
        code = "22023",
        message = "precision for type float must be at least 1 bit",
        cite = "REL_17_11 gram.y 14474, opt_float",
    )]
    #[reject(
        one_of(value, "above_53"),
        code = "22023",
        message = "precision for type float must be less than 54 bits",
        cite = "REL_17_11 gram.y 14483, opt_float",
    )]
    #[derive(Debug, PartialEq, Eq, derive_more :: Deref)]
    #[prefix(LPAREN)]
    #[suffix(RPAREN)]
    pub struct FloatPrecision {
        #[deref]
        pub value: literal::IntegerLit,
    }
}

recursa::ast_node! {
    /// gram.y `DECIMAL_P opt_type_modifiers | DEC opt_type_modifiers |
    /// NUMERIC opt_type_modifiers`.
    #[derive(Debug)]
    #[meta(docs = "datatype-numeric-decimal")]
    pub struct DecimalType {
        pub name: DecimalTypeName,
        pub modifiers: Option<TypePrecision>,
    }
}

recursa::ast_node! {
    /// The three spellings of gram.y's `numeric` type.
    #[derive(Debug, PartialEq, Eq)]
    pub enum DecimalTypeName {
        #[token(DECIMAL)]
        Decimal,
        #[token(DEC)]
        Dec,
        #[token(NUMERIC)]
        Numeric,
    }
}

recursa::ast_node! {
    /// gram.y `Bit` and `ConstBit`: `BIT opt_varying ['(' expr_list ')']`
    /// (REL_17_11 14498-14553).
    #[derive(Debug)]
    #[prefix(BIT)]
    #[meta(docs = "datatype-bit")]
    pub struct BitType {
        #[presence(VARYING)]
        pub varying: bool,
        pub modifiers: Option<TypePrecision>,
    }
}

recursa::ast_node! {
    /// gram.y `Character` and `ConstCharacter`: `character ['(' Iconst ')']`
    /// (REL_17_11 14555-14598). The length is one unsigned `Iconst`, so
    /// `varchar(3000000000)` and `char(1, 2)` are syntax errors (issue #88).
    #[derive(Debug, PartialEq, Eq)]
    #[meta(docs = "datatype-character")]
    pub struct CharacterType {
        pub name: CharacterTypeName,
        pub length: Option<IconstPrecision>,
    }
}

recursa::ast_node! {
    /// gram.y `character` (REL_17_11 14600-14612) with `opt_varying`.
    ///
    /// Variant ordering: the longer spellings first.
    #[derive(Debug, PartialEq, Eq)]
    pub enum CharacterTypeName {
        #[token(NATIONAL CHARACTER VARYING)]
        NationalCharacterVarying,
        #[token(NATIONAL CHARACTER)]
        NationalCharacter,
        #[token(NATIONAL CHAR VARYING)]
        NationalCharVarying,
        #[token(NATIONAL CHAR)]
        NationalChar,
        #[token(CHARACTER VARYING)]
        CharacterVarying,
        #[token(CHARACTER)]
        Character,
        #[token(CHAR VARYING)]
        CharVarying,
        #[token(CHAR)]
        Char,
        #[token(NCHAR VARYING)]
        NcharVarying,
        #[token(NCHAR)]
        Nchar,
        #[token(VARCHAR)]
        Varchar,
    }
}

recursa::ast_node! {
    /// Identifier-spelled type name: gram.y `GenericType`'s
    /// `type_function_name attrs`. Fixed legacy spellings are excluded from
    /// the first part so they retain their public enum variants. From 17,
    /// `json` is a `COL_NAME` keyword, so it is no first part (gram.y
    /// `JsonType` has its own variants) but stays a later one.
    #[derive(Debug)]
    pub struct TypeNameIdent {
        pub first: crate::tokens::type_name_ident,
        /// gram.y `attrs`: each part after a dot is `attr_name`, a `ColLabel`.
        pub rest: zero_or_many!(TypeNameAttr),
    }
}

recursa::ast_node! {
    /// One `'.' attr_name` of gram.y `attrs` inside a [`TypeNameIdent`].
    #[derive(Debug, PartialEq, Eq)]
    pub struct TypeNameAttr {
        #[prefix(DOT)]
        pub name: crate::tokens::ColLabel,
    }
}

impl<'input> TypeNameIdent<'input> {
    /// The text of each dotted part, the first part included.
    pub fn parts(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.first.text()).chain(self.rest.iter().map(|part| part.name.text()))
    }

    pub fn object(&self) -> &str {
        match self.rest.last() {
            Some(part) => part.name.text(),
            None => self.first.text(),
        }
    }
}

impl PartialEq for TypeNameIdent<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.parts().eq(other.parts())
    }
}

impl Eq for TypeNameIdent<'_> {}

recursa::ast_node! {
    /// Boolean test suffix: the part after `IS` in `expr IS [NOT] TRUE/FALSE/UNKNOWN/NULL`.
    ///
    /// NOT variants are listed first so the combined peek regex disambiguates
    /// via longest match (e.g., `NOT TRUE` is longer than `TRUE`).
    #[derive(Debug)]
    pub enum BoolTestKind {
        #[token(NOT TRUE)]
        IsNotTrue,
        #[token(NOT FALSE)]
        IsNotFalse,
        #[token(NOT UNKNOWN)]
        IsNotUnknown,
        #[token(NOT NULL)]
        IsNotNull,
        #[token(TRUE)]
        IsTrue,
        #[token(FALSE)]
        IsFalse,
        #[token(UNKNOWN)]
        IsUnknown,
        #[token(NULL)]
        IsNull,
    }
}

recursa::ast_node! {
    /// Unicode normalisation form keyword — gram.y `unicode_normal_form`.
    /// Used by `expr IS [NOT] [NFx] NORMALIZED` and `NORMALIZE(expr, NFx)`.
    #[derive(Debug)]
    pub enum UnicodeNormalForm {
        #[token(NFKC)]
        Nfkc,
        #[token(NFKD)]
        Nfkd,
        #[token(NFC)]
        Nfc,
        #[token(NFD)]
        Nfd,
    }
}

recursa::ast_node! {
    /// Tail of `expr IS [NOT] [NFx] NORMALIZED` — the `[NOT] [NFx] NORMALIZED`
    /// part after the leading `IS`. Modelled as an enum so that
    /// `IsNormalized(_, IS, IsNormalizedTail)` can dispatch on the second token.
    ///
    /// Variant ordering: NOT-leading forms first (longer prefix), and within
    /// each NOT/non-NOT bucket the form-prefixed variants come before the bare
    /// `NORMALIZED` so the peek regex prefers the longer match.
    #[derive(Debug)]
    #[meta(docs = "functions-string: normalized")]
    pub enum IsNormalizedTail {
        NotForm(IsNotFormNormalizedTail),
        #[token(NOT NORMALIZED)]
        Not,
        Form(IsFormNormalizedTail),
        #[token(NORMALIZED)]
        Plain,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct IsFormNormalizedTail {
        #[suffix(NORMALIZED)]
        pub form: UnicodeNormalForm,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct IsNotFormNormalizedTail {
        #[prefix(NOT)]
        #[suffix(NORMALIZED)]
        pub form: UnicodeNormalForm,
    }
}

// --- Atom wrapper structs ---

recursa::ast_node! {
    /// Dotted or subscripted column reference: `table.column`,
    /// `schema.table.column`, or `schema.table.*`.
    ///
    /// gram.y spells this `columnref: ColId indirection`, so the qualifier is a
    /// `ColId`: unreserved and column-name keywords (`EXCLUDED`, `NEW`, `OLD`, ...)
    /// but never a reserved one. The attribute after the dot stays `AliasName`,
    /// matching gram.y's `attr_name: ColLabel`.
    ///
    /// The qualifier's admission set is load-bearing beyond this node. `Expr` is
    /// the head of every SELECT target list, so FIRST(`Expr`) is the selector that
    /// decides whether a `SelectStmt` has a target list at all. A qualifier that
    /// admitted every keyword would put `UNION`, `EXCEPT`, `INTERSECT` and every
    /// other reserved word into that selector and make a targetless `SELECT`
    /// unusable as a set-operation operand (issue #55).
    ///
    /// The forms after the first `.` follow gram.y and the checks of its
    /// actions (issues #55 and #59):
    ///
    /// - `check_indirection` refuses a `.*` that is not the last element
    ///   ("improper use of *", REL_17_11 gram.y 18779), so a star ends the
    ///   chain ([`QualifiedPath::Star`], [`QualifiedTail::Star`] and
    ///   [`Indirection`]).
    /// - `check_func_name` refuses a function name with a `.*` or a subscript
    ///   (a syntax error, REL_17_11 gram.y 18759), so a call or a typed
    ///   literal follows the dotted attribute names only
    ///   ([`QualifiedTail::Call`] and [`QualifiedTail::TypedLiteral`]).
    #[derive(Debug)]
    pub struct QualifiedRef {
        pub table: crate::tokens::ColId,
        pub path: QualifiedPath,
    }
}

impl<'input> QualifiedRef<'input> {
    /// The call or the typed literal of a dotted function name: `s.f(x)`,
    /// `s.t(10) 'v'`. `None` for a column reference.
    pub fn call(&self) -> Option<&FunctionCallTail<'input>> {
        match &self.path {
            QualifiedPath::Attrs(attrs) => match &attrs.tail {
                Some(QualifiedTail::Call(call)) => Some(call),
                _ => None,
            },
            QualifiedPath::Star(_) => None,
        }
    }
}

recursa::ast_node! {
    /// What follows the `ColId` of a [`QualifiedRef`]: `.*`, or one or more
    /// `.attr_name` and an optional tail.
    #[derive(Debug)]
    pub enum QualifiedPath {
        /// `t.*`.
        Star(ParenthesizedDotStar),
        /// `t.a`, `s.t.a[1]`, `s.f(x)`.
        Attrs(boxed!(QualifiedAttrs)),
    }
}

recursa::ast_node! {
    /// The dotted attribute names of a [`QualifiedRef`] and what follows them.
    #[derive(Debug)]
    pub struct QualifiedAttrs {
        pub attrs: one_or_many!(IndirectionField),
        pub tail: Option<QualifiedTail>,
    }
}

recursa::ast_node! {
    /// What follows the dotted attribute names of a [`QualifiedRef`].
    ///
    /// Only the dotted names make a gram.y `func_name`, so only this position
    /// takes a call or a typed literal.
    #[derive(Debug)]
    pub enum QualifiedTail {
        /// `func_name '(' ...`: a call, or the typed literal
        /// `func_name '(' func_arg_list ')' Sconst`.
        Call(FunctionCallTail),
        /// gram.y `AexprConst: func_name Sconst` (REL_17_11 gram.y 17223):
        /// `pg_catalog.int4 '1'`.
        TypedLiteral(Sconst),
        /// `t.a.*`, the last element of the chain.
        Star(ParenthesizedDotStar),
        /// `t.a[1]` and the elements after the subscript.
        Subscripted(SubscriptedIndirection),
    }
}

recursa::ast_node! {
    /// A subscript and the indirection elements after it.
    #[derive(Debug)]
    pub struct SubscriptedIndirection {
        pub subscript: BracketSubscript,
        pub rest: Option<Indirection>,
    }
}

recursa::ast_node! {
    /// gram.y `indirection` with the rule of `check_indirection`: a `.*` is
    /// the last element only (REL_17_11 gram.y 18779).
    #[derive(Debug)]
    pub enum Indirection {
        /// `.*` alone.
        Star(ParenthesizedDotStar),
        /// Fields and subscripts.
        Elements(one_or_many!(IndirectionEl)),
        /// Fields and subscripts, then `.*`.
        ElementsStar(one_or_many!(IndirectionEl), ParenthesizedDotStar),
    }
}

recursa::ast_node! {
    /// gram.y `columnref: ColId | ColId indirection` for an unqualified name
    /// whose indirection starts with a subscript: `a`, `a[1]`, `a[1].b`,
    /// `a[1].*`. An indirection that starts with `.` makes a
    /// [`QualifiedRef`]. Subscripts are not a postfix operator of every
    /// expression: gram.y attaches `indirection` only to `columnref`,
    /// `PARAM`, `'(' a_expr ')'` and `select_with_parens`, so `x::int[1]` is a
    /// cast to an array type and `f(x)[1]` is rejected, as PostgreSQL has it.
    #[derive(Debug)]
    #[meta(docs = "sql-expressions-column-refs")]
    pub struct ColumnRef {
        pub name: crate::tokens::ColId,
        /// The subscript and the elements after it. A `.*` is the last
        /// element only (`check_indirection`, REL_17_11 gram.y 18779; issue
        /// #87).
        pub indirection: Option<boxed!(SubscriptedIndirection)>,
    }
}

recursa::ast_node! {
    /// gram.y `c_expr: PARAM opt_indirection` (REL_17_11 gram.y 15357):
    /// `$1`, `$1[1]`, `$1.a`, `$1.*`.
    #[derive(Debug)]
    #[meta(docs = "sql-expressions-parameters-positional")]
    pub struct PositionalParam {
        #[lex(matcher)]
        pub param: literal::DollarNum,
        /// gram.y `opt_indirection`, with a `.*` as the last element only
        /// (`check_indirection`, REL_17_11 gram.y 15368; issue #87).
        pub indirection: Option<Indirection>,
    }
}

recursa::ast_node! {
    /// Window specification: `OVER window_name` or `OVER (inline_spec)`.
    #[derive(Debug)]
    #[prefix(OVER)]
    #[meta(docs = "syntax-window-functions")]
    pub struct WindowSpec {
        pub body: WindowSpecBody,
    }
}

recursa::ast_node! {
    /// Body of an OVER clause.
    ///
    /// Variant ordering: Inline (starts with `(`) before Named (starts with an
    /// identifier). They start with different tokens so peek disambiguation is
    /// trivial.
    #[derive(Debug)]
    pub enum WindowSpecBody {
        Inline(#[prefix(LPAREN)] #[suffix(RPAREN)] InlineWindowSpec),
        Named(crate::tokens::ColId),
    }
}

recursa::ast_node! {
    /// Interior of an inline window spec (between the parens).
    ///
    /// The optional `ref_name` is an existing-window reference (e.g.
    /// `WINDOW w2 AS (w1 ORDER BY x)`). It relies on `Option<literal::Ident>`
    /// peek-disambiguating cleanly against `PARTITION`/`ORDER`/`ROWS`/etc.
    /// because keywords are rejected by `literal::Ident`.
    #[derive(Debug)]
    #[meta(docs = "sql-window")]
    pub struct InlineWindowSpec {
        pub ref_name: Option<literal::WindowRefNameIdent>,
        pub partition_by: Option<WindowPartitionBy>,
        #[pretty(break_before = soft)]
        pub order_by: Option<crate::ast::dml::select::OrderByClause>,
        #[pretty(break_before = soft)]
        pub frame: Option<WindowFrameClause>,
    }
}

recursa::ast_node! {
    /// PARTITION BY in window: `PARTITION BY expr, ...`
    #[derive(Debug)]
    #[prefix(PARTITION BY)]
    pub struct WindowPartitionBy {
        /// `ORDER` is reserved, so a `ColId`-qualified `QualifiedRef` cannot begin
        /// an expression with it and the overlap no longer contains it.
        /// gram.y `opt_partition_clause: PARTITION BY expr_list`: one or more.
        #[sep(COMMA)]
        pub exprs: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// Frame unit: `ROWS | RANGE | GROUPS`.
    #[derive(Debug)]
    pub enum WindowFrameUnit {
        #[token(ROWS)]
        Rows,
        #[token(RANGE)]
        Range,
        #[token(GROUPS)]
        Groups,
    }
}

recursa::ast_node! {
    /// `WINDOW` frame clause: `unit (BETWEEN start AND end | bound) [EXCLUDE ...]`.
    /// The common unit prefix is represented once so the two LR productions part
    /// at `BETWEEN` versus the first bound token.
    #[derive(Debug)]
    #[meta(docs = "syntax-window-functions")]
    pub struct WindowFrameClause {
        pub unit: WindowFrameUnit,
        pub body: WindowFrameBody,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum WindowFrameBody {
        Between(WindowFrameBetween),
        Single(WindowFrameSingle),
    }
}

// The frame extent. gram.y `frame_extent` (REL_17_11 gram.y 16327-16383)
// takes `frame_bound` or `BETWEEN frame_bound AND frame_bound`, and its
// actions refuse five combinations with ereport (issue #55):
//
// - "frame start cannot be UNBOUNDED FOLLOWING" (16335, 16359);
// - "frame starting from following row cannot end with current row", for a
//   single `offset FOLLOWING` (16340);
// - "frame end cannot be UNBOUNDED PRECEDING" (16364);
// - "frame starting from current row cannot have preceding rows" (16370);
// - "frame starting from following row cannot have preceding rows", for an
//   end of `offset PRECEDING` or `CURRENT ROW` after `offset FOLLOWING`
//   (16377).
//
// Each start bound is complete before `AND`, so the shapes below admit only
// the combinations that the actions keep, the end bound of each start with its
// own type, except two. A start of `UNBOUNDED FOLLOWING` and an end of
// `UNBOUNDED PRECEDING` stay, because the keyword must shift there as in
// gram.y (`%nonassoc UNBOUNDED`): without the arm, `unbounded` reduces as a
// column name and the bound reads as an offset. A declared rejection of the
// variant (`#[reject(variant(...))]`) refuses each of them when it is reduced,
// with the message and the SQLSTATE of the action.

recursa::ast_node! {
    /// `unit BETWEEN start AND end [EXCLUDE ...]`
    #[derive(Debug)]
    pub struct WindowFrameBetween {
        #[prefix(BETWEEN)]
        pub extent: WindowFrameBetweenExtent,
        pub exclude: Option<WindowFrameExclude>,
    }
}

recursa::ast_node! {
    /// `start AND end` of a `BETWEEN` frame, one variant for each kind of
    /// start bound. `UNBOUNDED FOLLOWING` is no start bound.
    #[derive(Debug)]
    #[reject(
        variant(FromUnboundedFollowing),
        code = "42P20",
        message = "frame start cannot be UNBOUNDED FOLLOWING",
        cite = "gram.y REL_17_11 16359, frame_extent: BETWEEN frame_bound AND frame_bound",
    )]
    pub enum WindowFrameBetweenExtent {
        /// `UNBOUNDED FOLLOWING AND end`, which the gram.y action refuses:
        /// "frame start cannot be UNBOUNDED FOLLOWING". The arm stays so that
        /// the keyword shifts (see the note above), and the declared rule
        /// refuses it when it is reduced. Its end takes every bound, because
        /// the action reports the start before it reads the end.
        FromUnboundedFollowing(
            #[prefix(UNBOUNDED FOLLOWING AND)] WindowFrameEndAfterUnboundedFollowing,
        ),
        /// `UNBOUNDED PRECEDING AND end`.
        FromUnboundedPreceding(#[prefix(UNBOUNDED PRECEDING AND)] WindowFrameEnd),
        /// `offset PRECEDING AND end`.
        FromPreceding(WindowFrameFromPreceding),
        /// `CURRENT ROW AND end`, where the end is no `offset PRECEDING`.
        FromCurrentRow(#[prefix(CURRENT ROW AND)] WindowFrameEndAfterCurrentRow),
        /// `offset FOLLOWING AND end`, where the end follows too.
        FromFollowing(WindowFrameFromFollowing),
    }
}

recursa::ast_node! {
    /// `offset PRECEDING AND end`.
    #[derive(Debug)]
    pub struct WindowFrameFromPreceding {
        pub start: WindowFramePreceding,
        #[prefix(AND)]
        pub end: WindowFrameEnd,
    }
}

recursa::ast_node! {
    /// `offset FOLLOWING AND end`.
    #[derive(Debug)]
    pub struct WindowFrameFromFollowing {
        pub start: WindowFrameFollowing,
        #[prefix(AND)]
        pub end: WindowFrameEndAfterFollowing,
    }
}

recursa::ast_node! {
    /// The end bound after an `UNBOUNDED PRECEDING` or an `offset PRECEDING`
    /// start: each bound. The gram.y action refuses `UNBOUNDED PRECEDING`
    /// ("frame end cannot be UNBOUNDED PRECEDING"); the arm stays so that the
    /// keyword shifts (see the note above `WindowFrameBetween`).
    ///
    /// `UNBOUNDED` is an unreserved keyword, so `unbounded PRECEDING` is also
    /// the spelling of an offset with a column named `unbounded`. gram.y
    /// settles it with `%nonassoc UNBOUNDED` one level under `PRECEDING` and
    /// `FOLLOWING` (gram.y:861-868, 886), which `crate::tokens` declares the
    /// same way: the keyword shifts. A quoted `"unbounded" PRECEDING` is an
    /// offset.
    #[derive(Debug)]
    #[reject(
        variant(UnboundedPreceding),
        code = "42P20",
        message = "frame end cannot be UNBOUNDED PRECEDING",
        cite = "gram.y REL_17_11 16364, frame_extent: BETWEEN frame_bound AND frame_bound",
    )]
    pub enum WindowFrameEnd {
        #[token(CURRENT ROW)]
        CurrentRow,
        #[token(UNBOUNDED PRECEDING)]
        UnboundedPreceding,
        #[token(UNBOUNDED FOLLOWING)]
        UnboundedFollowing,
        Preceding(WindowFramePreceding),
        Following(WindowFrameFollowing),
    }
}

recursa::ast_node! {
    /// The end bound after an `UNBOUNDED FOLLOWING` start: each bound. The
    /// start refuses the frame, and the gram.y action reports the start
    /// first, so this end refuses none of them.
    #[derive(Debug)]
    pub enum WindowFrameEndAfterUnboundedFollowing {
        #[token(CURRENT ROW)]
        CurrentRow,
        #[token(UNBOUNDED PRECEDING)]
        UnboundedPreceding,
        #[token(UNBOUNDED FOLLOWING)]
        UnboundedFollowing,
        Preceding(WindowFramePreceding),
        Following(WindowFrameFollowing),
    }
}

recursa::ast_node! {
    /// The end bound after a `CURRENT ROW` start: no `offset PRECEDING`.
    /// `UNBOUNDED PRECEDING` stays so that the keyword shifts, and the
    /// declared rule refuses it, because the gram.y action checks the end
    /// before it checks the start against the end.
    #[derive(Debug)]
    #[reject(
        variant(UnboundedPreceding),
        code = "42P20",
        message = "frame end cannot be UNBOUNDED PRECEDING",
        cite = "gram.y REL_17_11 16364, frame_extent: BETWEEN frame_bound AND frame_bound",
    )]
    pub enum WindowFrameEndAfterCurrentRow {
        #[token(CURRENT ROW)]
        CurrentRow,
        #[token(UNBOUNDED PRECEDING)]
        UnboundedPreceding,
        #[token(UNBOUNDED FOLLOWING)]
        UnboundedFollowing,
        Following(WindowFrameFollowing),
    }
}

recursa::ast_node! {
    /// The end bound after an `offset FOLLOWING` start: a bound that follows.
    /// `UNBOUNDED PRECEDING` stays so that the keyword shifts, and the
    /// declared rule refuses it, as for [`WindowFrameEndAfterCurrentRow`].
    #[derive(Debug)]
    #[reject(
        variant(UnboundedPreceding),
        code = "42P20",
        message = "frame end cannot be UNBOUNDED PRECEDING",
        cite = "gram.y REL_17_11 16364, frame_extent: BETWEEN frame_bound AND frame_bound",
    )]
    pub enum WindowFrameEndAfterFollowing {
        #[token(UNBOUNDED PRECEDING)]
        UnboundedPreceding,
        #[token(UNBOUNDED FOLLOWING)]
        UnboundedFollowing,
        Following(WindowFrameFollowing),
    }
}

recursa::ast_node! {
    /// `unit start [EXCLUDE ...]`
    #[derive(Debug)]
    pub struct WindowFrameSingle {
        pub bound: WindowFrameSingleBound,
        pub exclude: Option<WindowFrameExclude>,
    }
}

recursa::ast_node! {
    /// The bound of a frame without `BETWEEN`, which also ends the frame at
    /// the current row: no bound that follows. `UNBOUNDED FOLLOWING` stays so
    /// that the keyword shifts, and the declared rule refuses it as the gram.y
    /// action does.
    #[derive(Debug)]
    #[reject(
        variant(UnboundedFollowing),
        code = "42P20",
        message = "frame start cannot be UNBOUNDED FOLLOWING",
        cite = "gram.y REL_17_11 16335, frame_extent: frame_bound",
    )]
    pub enum WindowFrameSingleBound {
        #[token(CURRENT ROW)]
        CurrentRow,
        #[token(UNBOUNDED PRECEDING)]
        UnboundedPreceding,
        #[token(UNBOUNDED FOLLOWING)]
        UnboundedFollowing,
        Preceding(WindowFramePreceding),
    }
}

recursa::ast_node! {
    /// gram.y `frame_bound: a_expr PRECEDING`.
    #[derive(Debug)]
    pub struct WindowFramePreceding {
        #[suffix(PRECEDING)]
        pub offset: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// gram.y `frame_bound: a_expr FOLLOWING`.
    #[derive(Debug)]
    pub struct WindowFrameFollowing {
        #[suffix(FOLLOWING)]
        pub offset: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `EXCLUDE { CURRENT ROW | GROUP | TIES | NO OTHERS }` frame exclusion.
    #[derive(Debug)]
    pub struct WindowFrameExclude {
        #[prefix(EXCLUDE)]
        pub target: WindowFrameExcludeTarget,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum WindowFrameExcludeTarget {
        #[token(CURRENT ROW)]
        CurrentRow,
        #[token(GROUP)]
        Group,
        #[token(TIES)]
        Ties,
        #[token(NO OTHERS)]
        NoOthers,
    }
}

recursa::ast_node! {
    /// PostgreSQL's `func_arg_expr`: a named or positional function argument.
    ///
    /// `VARIADIC` is deliberately not an argument variant. PostgreSQL admits it
    /// only as the sole argument or after the final comma, so the surrounding
    /// application states own that token and make its cardinality structural.
    #[derive(Debug)]
    pub enum FuncArg {
        Named(NamedFuncArg),
        Plain(boxed!(Expr)),
    }
}

recursa::ast_node! {
    /// `=>` or `:=` — the two named-argument operators PostgreSQL accepts.
    ///
    /// Variant ordering: both are distinct two-character punctuation tokens,
    /// no ambiguity.
    #[derive(Debug)]
    pub enum NamedArgOp {
        #[token(FATARROW)]
        FatArrow,
        #[token(COLONEQUALS)]
        ColonEquals,
    }
}

recursa::ast_node! {
    /// Named function argument: `name => value` or `name := value` (Postgres).
    #[derive(Debug)]
    #[meta(docs = "sql-syntax-calling-funcs-named")]
    pub struct NamedFuncArg {
        pub name: crate::tokens::type_function_name,
        pub arrow: NamedArgOp,
        pub value: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// The `VARIADIC func_arg_expr` at either legal variadic site.
    #[derive(Debug)]
    #[meta(docs = "xfunc-sql-variadic-functions")]
    pub struct FunctionVariadicArgument {
        #[prefix(VARIADIC)]
        pub argument: FuncArg,
    }
}

recursa::ast_node! {
    /// One or more ordinary PostgreSQL `func_arg_expr` values.
    ///
    /// The comma belongs to the list, not to a modifier such as `ALL` or
    /// `DISTINCT`. Keeping the repetition in its own node is significant for the
    /// LR lowering: a token attachment on a repeated field is repeated
    /// with that field, whereas these modifiers occur exactly once before the
    /// complete list.
    #[derive(Debug, derive_more :: Deref)]
    pub struct FunctionArgumentList(
        #[sep(COMMA)]
        #[deref]
        pub one_or_many!(FuncArg),
    );
}

recursa::ast_node! {
    /// The sole `VARIADIC func_arg_expr` application form.
    #[derive(Debug)]
    pub struct FunctionLeadingVariadicArguments {
        pub variadic: FunctionVariadicArgument,
        pub order_by: Option<boxed!(crate::ast::dml::select::OrderByClause)>,
    }
}

recursa::ast_node! {
    /// gram.y `func_arg_list ',' VARIADIC func_arg_expr opt_sort_clause`.
    ///
    /// The list lowering recognises that its separator is also the first token
    /// of `variadic`, and that `VARIADIC` cannot start a [`FuncArg`].
    #[derive(Debug)]
    pub struct FunctionTrailingVariadicArguments {
        #[sep(COMMA)]
        pub args: one_or_many!(FuncArg),
        #[prefix(COMMA)]
        pub variadic: FunctionVariadicArgument,
        pub order_by: Option<boxed!(crate::ast::dml::select::OrderByClause)>,
    }
}

recursa::ast_node! {
    /// gram.y `func_arg_list opt_sort_clause`: a plain non-empty argument
    /// list and the aggregate's optional inner `ORDER BY`.
    ///
    /// A call ([`FunctionCallApplication::Args`]) and a typed literal
    /// ([`FunctionTypedLiteralTail`]) share it, as they do in gram.y. So the
    /// parser reads the `)` before it decides between the two.
    #[derive(Debug)]
    pub struct FunctionOrdinaryArguments {
        #[sep(COMMA)]
        pub args: one_or_many!(FuncArg),
        pub order_by: Option<boxed!(crate::ast::dml::select::OrderByClause)>,
    }
}

recursa::ast_node! {
    /// `ALL` followed by a required ordinary argument list and optional order.
    #[derive(Debug)]
    pub struct FunctionAllArguments {
        #[prefix(ALL)]
        pub args: FunctionArgumentList,
        pub order_by: Option<boxed!(crate::ast::dml::select::OrderByClause)>,
    }
}

recursa::ast_node! {
    /// `DISTINCT` followed by a required ordinary argument list and optional
    /// aggregate order.
    #[derive(Debug)]
    pub struct FunctionDistinctArguments {
        #[prefix(DISTINCT)]
        pub args: FunctionArgumentList,
        pub order_by: Option<boxed!(crate::ast::dml::select::OrderByClause)>,
    }
}

recursa::ast_node! {
    /// gram.y `func_application` after its `func_name` (REL_17_11 gram.y
    /// 15457): one variant for each production, each with its own parentheses.
    ///
    /// The parentheses are in the variants, and not around one shared body,
    /// because [`FunctionTypedLiteralTail`] starts with the same text as
    /// [`Args`](Self::Args). A shared body would make the parser choose
    /// between the two before the `)`, but only the token after the `)` tells
    /// them apart.
    ///
    /// A wildcard is not an expression in PostgreSQL, so `f(*, 1)` and
    /// `f(DISTINCT *)` have no variant.
    #[derive(Debug)]
    #[meta(docs = "sql-expressions-function-calls")]
    pub enum FunctionCallApplication {
        #[token(LPAREN RPAREN)]
        Empty,
        #[token(LPAREN STAR RPAREN)]
        Star,
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        All(FunctionAllArguments),
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        Distinct(FunctionDistinctArguments),
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        LeadingVariadic(FunctionLeadingVariadicArguments),
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        TrailingVariadic(FunctionTrailingVariadicArguments),
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        Args(FunctionOrdinaryArguments),
    }
}

recursa::ast_node! {
    /// A named `func_application` without aggregate/window suffixes.
    ///
    /// PostgreSQL reuses this exact grammar in function-table positions.
    #[derive(Debug)]
    #[meta(docs = "sql-expressions-function-calls")]
    pub struct FunctionApplicationExpr {
        pub name: FuncCallName,
        pub application: FunctionCallApplication,
    }
}

recursa::ast_node! {
    /// Function name in call position: gram.y `func_name`.
    ///
    /// PostgreSQL's `func_name` admits a `type_function_name` directly, while a
    /// dotted name begins with `ColId`. Keeping those two admission sets here is
    /// important: `QualifiedName` is intentionally broader and would also admit
    /// every `COL_NAME` keyword, making the dedicated XML/JSON expression forms
    /// indistinguishable from an ordinary function call.
    ///
    /// This stays its own node because gram.y writes it as one:
    /// `func_name: type_function_name | ColId indirection`. The dispatch bug
    /// that once forced the shape is gone -- recursa #127 makes enum dispatch
    /// commit where the variants part, so inlining the two names into the call
    /// variants would no longer break `f(a + b)` (see
    /// `parse_create_index_bare_func_with_operator_argument`) -- and the
    /// LR cost of the separate node, `$end` in its FOLLOW set, is now
    /// settled by declaration order without a diagnostic (recursa #125).
    /// Inlining would duplicate the call tail across both name shapes and part
    /// from gram.y, so the node stays.
    ///
    /// Variant ordering: `Qualified` needs a dotted tail, `Name` a single
    /// `type_function_name`; they share their first token and part on the dot.
    #[derive(Debug)]
    pub enum FuncCallName {
        Qualified(FuncCallQualifiedName),
        Name(crate::tokens::type_function_name),
    }
}

impl<'input> FuncCallName<'input> {
    /// The last part of the name: the function name without its schema.
    pub fn object(&self) -> &str {
        match self {
            FuncCallName::Qualified(name) => name.tail.last().name.text(),
            FuncCallName::Name(name) => name.text(),
        }
    }
}

recursa::ast_node! {
    /// `WITHIN GROUP (ORDER BY ...)` clause for ordered-set aggregate functions.
    #[derive(Debug)]
    #[prefix(WITHIN GROUP)]
    #[meta(docs = "syntax-aggregates")]
    pub struct WithinGroupClause {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        #[pretty(break_before = soft)]
        pub order_by: boxed!(crate::ast::dml::select::OrderByClause),
    }
}

recursa::ast_node! {
    /// `FILTER (WHERE condition)` clause for filtered aggregates.
    #[derive(Debug)]
    #[prefix(FILTER)]
    #[meta(docs = "syntax-aggregates")]
    pub struct FilterClause {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        #[pretty(break_before = soft)]
        pub body: boxed!(crate::ast::dml::select::WhereClause),
    }
}

recursa::ast_node! {
    /// A dotted function name — the `ColId indirection` arm of gram.y's
    /// `func_name`. At least one dotted tail is required so this does not
    /// overlap the unqualified `type_function_name` arm of [`FuncCallName`].
    #[derive(Debug)]
    pub struct FuncCallQualifiedName {
        pub first: crate::tokens::ColId,
        pub tail: one_or_many!(FuncCallNamePart),
    }
}

recursa::ast_node! {
    /// `.attr_name` of a dotted name: gram.y `indirection_el: '.' attr_name`
    /// with `attr_name: ColLabel` (REL_17_11 gram.y 16783 and 17200), so it
    /// takes every keyword: `pg_catalog.left(...)`, `s.select()`.
    #[derive(Debug)]
    pub struct FuncCallNamePart {
        #[prefix(DOT)]
        pub name: crate::tokens::ColLabel,
    }
}

recursa::ast_node! {
    /// gram.y `func_expr: func_application within_group_clause filter_clause
    /// over_clause`: the argument list and every optional suffix in one shape.
    /// One shape rather than a "plain" and a "within group" tail: the two ended
    /// the argument list on the same `)` and could only be told apart after it,
    /// which a one-token parser cannot do.
    ///
    /// The action refuses an argument `ORDER BY`, `DISTINCT` or `VARIADIC`
    /// with `WITHIN GROUP` (issue #95).
    #[derive(Debug)]
    #[validate(crate::ast::validation::within_group)]
    pub struct FunctionCallSuffix {
        pub application: FunctionCallApplication,
        pub within_group: Option<WithinGroupClause>,
        pub filter: Option<FilterClause>,
        /// Added in 19: gram.y `func_expr ... filter_clause null_treatment
        /// over_clause` (b73d13c:16017, `null_treatment` 16668; research
        /// PostgreSQL 19, "Queries and expressions", commit 25a30bbd4).
        #[config(since = pg19)]
        pub null_treatment: Option<NullTreatment>,
        pub window: Option<boxed!(WindowSpec)>,
    }
}

#[cfg(feature = "since-pg19")]
recursa::ast_node! {
    /// `IGNORE NULLS | RESPECT NULLS` — gram.y `null_treatment` (b73d13c:16668).
    /// Added in 19 (research PostgreSQL 19, "Queries and expressions").
    #[derive(Debug)]
    pub enum NullTreatment {
        #[token(IGNORE NULLS)]
        Ignore,
        #[token(RESPECT NULLS)]
        Respect,
    }
}

recursa::ast_node! {
    /// gram.y `AexprConst: func_name '(' func_arg_list opt_sort_clause ')'
    /// Sconst`: a typed literal spelled like a call, `char(20) 'x'`. The
    /// argument list is [`FunctionOrdinaryArguments`] and nothing more: `*`,
    /// `DISTINCT`, `ALL` and `VARIADIC` belong to `func_application` and are
    /// syntax errors here. As in gram.y, the grammar takes a named argument and
    /// an `ORDER BY`, and the rule action refuses each with its own message.
    /// It parts from [`FunctionCallSuffix`] on the string after `)`.
    #[derive(Debug)]
    #[validate(crate::ast::validation::typed_literal_arguments)]
    pub struct FunctionTypedLiteralTail {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub args: FunctionOrdinaryArguments,
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// What follows a function name in call position.
    ///
    /// Variant ordering: both start with `(`; `TypedLiteral` is decided by the
    /// string after the closing parenthesis.
    #[derive(Debug)]
    pub enum FunctionCallTail {
        TypedLiteral(FunctionTypedLiteralTail),
        Call(FunctionCallSuffix),
    }
}

recursa::ast_node! {
    /// Unqualified function expression with a staged, state-valid continuation.
    ///
    /// Dotted function calls are represented by [`QualifiedRef`], which owns the
    /// common unbounded dotted prefix shared with qualified column references.
    #[derive(Debug)]
    #[meta(docs = "sql-expressions-function-calls")]
    pub struct FuncCall {
        pub name: crate::tokens::type_function_name,
        pub tail: FunctionCallTail,
    }
}

recursa::ast_node! {
    /// Single identifier retained for the standalone quoted-call compatibility surface.
    ///
    /// Expression parsing admits quoted names through [`FuncCallName`] and
    /// [`Expr::Func`]; this wrapper remains public for callers that parse or
    /// construct [`QuotedFuncCall`] directly.
    #[derive(Debug)]
    pub enum QuotedFuncName {
        Name(crate::tokens::literal::Ident),
    }
}

recursa::ast_node! {
    /// `"name"(...)` as a standalone quoted-call compatibility surface.
    ///
    /// [`Expr`] routes quoted function names through [`Expr::Func`] and
    /// [`FuncCallName`]. This public type remains available to callers that use
    /// the narrower unqualified quoted-call grammar directly.
    #[derive(Debug)]
    pub struct QuotedFuncCall {
        pub name: QuotedFuncName,
        pub tail: FunctionCallTail,
    }
}

recursa::ast_node! {
    /// gram.y `implicit_row: '(' expr_list ',' a_expr ')'` (REL_17_11 gram.y
    /// 16466): a row of two or more values without `ROW`. It takes no
    /// indirection: `(a, b).x` is a syntax error, because only `'(' a_expr ')'
    /// opt_indirection` has one (gram.y 15378).
    ///
    /// A row of two values has its own variant, because `OVERLAPS` takes only
    /// those ([`RowPair`]).
    #[derive(Debug)]
    #[meta(docs = "sql-syntax-row-constructors")]
    pub enum ImplicitRow {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        Two(boxed!(Expr), #[prefix(COMMA)] boxed!(Expr)),
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        More(boxed!(Expr), #[prefix(COMMA)] boxed!(Expr), MoreRowValues),
    }
}

impl<'input> ImplicitRow<'input> {
    /// The values of the row, in order.
    pub fn values(&self) -> Vec<&Expr<'input>> {
        match self {
            ImplicitRow::Two(first, second) => vec![first, second],
            ImplicitRow::More(first, second, more) => more.after(first, second),
        }
    }
}

recursa::ast_node! {
    /// The values of a row after the second one.
    #[derive(Debug)]
    pub struct MoreRowValues {
        #[prefix_each(COMMA)]
        pub values: one_or_many!(Expr),
    }
}

impl<'input> MoreRowValues<'input> {
    /// The two first values of the row, and then these.
    fn after<'a>(
        &'a self,
        first: &'a Expr<'input>,
        second: &'a Expr<'input>,
    ) -> Vec<&'a Expr<'input>> {
        [first, second].into_iter().chain(&*self.values).collect()
    }
}

recursa::ast_node! {
    /// The operand of `a_expr: row OVERLAPS row`: a gram.y `row` (REL_17_11
    /// gram.y 16457-16460) of two values, `ROW(a, b)` or `(a, b)`. gram.y
    /// refuses a row of any other number of values (14997-15012).
    #[derive(Debug)]
    pub enum RowPair {
        #[prefix(ROW LPAREN)]
        #[suffix(RPAREN)]
        Explicit(boxed!(Expr), #[prefix(COMMA)] boxed!(Expr)),
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        Implicit(boxed!(Expr), #[prefix(COMMA)] boxed!(Expr)),
    }
}

impl<'input> RowPair<'input> {
    /// The two values of the row.
    pub fn values(&self) -> [&Expr<'input>; 2] {
        let (RowPair::Explicit(first, second) | RowPair::Implicit(first, second)) = self;
        [first, second]
    }
}

recursa::ast_node! {
    /// A gram.y `row` that `OVERLAPS` refuses, because it doesn't hold two
    /// values. The grammar matches it to give PostgreSQL's error, so no parsed
    /// statement holds one.
    #[derive(Debug)]
    pub enum OtherRow {
        #[token(ROW LPAREN RPAREN)]
        Empty,
        #[prefix(ROW LPAREN)]
        #[suffix(RPAREN)]
        One(boxed!(Expr)),
        #[prefix(ROW LPAREN)]
        #[suffix(RPAREN)]
        Explicit(boxed!(Expr), #[prefix(COMMA)] boxed!(Expr), MoreRowValues),
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        Implicit(boxed!(Expr), #[prefix(COMMA)] boxed!(Expr), MoreRowValues),
    }
}

recursa::ast_node! {
    /// Terminal dot-star indirection.
    #[derive(Debug)]
    pub enum ParenthesizedDotStar {
        #[token(DOT STAR)]
        Value,
    }
}

recursa::ast_node! {
    /// gram.y:15403 `select_with_parens indirection`: a sub-select with a
    /// field, wildcard or subscript chain applied to its result.
    #[derive(Debug)]
    pub struct SubSelectIndirectionExpr {
        pub query: crate::ast::dml::values::SelectWithParens,
        /// gram.y `indirection`, with a `.*` as the last element only
        /// (`check_indirection`, REL_17_11 gram.y 18779; issue #55).
        pub indirection: Indirection,
    }
}

recursa::ast_node! {
    /// gram.y `c_expr: '(' a_expr ')' opt_indirection` (REL_17_11 gram.y
    /// 15378): one parenthesized value, optionally followed by a field,
    /// wildcard or subscript indirection chain. A row of two or more values
    /// is an [`ImplicitRow`].
    ///
    /// A parenthesized query is not this form. gram.y is "careful to use
    /// `select_with_parens`, never `'(' SelectStmt ')'`, in the expression
    /// grammar" (gram.y 12658-12661), and [`Expr::SubSelect`] mirrors that.
    #[derive(Debug)]
    pub struct ParenthesizedExpr {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub expr: ParenthesizedValue,
        /// gram.y `opt_indirection`, with a `.*` as the last element only
        /// (`check_indirection`, REL_17_11 gram.y 18779; issue #55).
        pub indirection: Option<Indirection>,
    }
}

recursa::ast_node! {
    /// The `a_expr` between the parentheses of a [`ParenthesizedExpr`].
    ///
    /// [`Expr`] opens no layout group, and this Node opens one. So the breaks of
    /// the value do not depend on the break after the `(`, and a parsed
    /// parenthesis renders as one that Pretty adds for precedence.
    #[derive(Debug, derive_more :: Deref)]
    pub struct ParenthesizedValue(
        #[deref]
        pub boxed!(Expr),
    );
}

recursa::ast_node! {
    /// Required `:` plus the optional upper bound of an array slice.
    #[derive(Debug)]
    pub struct SubscriptSliceSuffix {
        pub colon: SubscriptColon,
        pub upper: Option<boxed!(Expr)>,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum SubscriptColon {
        #[token(COLON)]
        Value,
    }
}

recursa::ast_node! {
    /// Content between subscript brackets — gram.y `indirection_el`'s
    /// `'[' a_expr ']'` and `'[' opt_slice_bound ':' opt_slice_bound ']'`
    /// (gram.y:16801), where `opt_slice_bound` is `a_expr` or empty
    /// (gram.y:16812).
    ///
    /// The empty lower bound is its own variant, as gram.y has it. It used to
    /// reach the `Bounded` path instead, by reading the colon and its upper
    /// bound as one `PsqlVariableExpr`: that gave `[:2]` and `:'name'` a single
    /// representation and so avoided an overlap between a slice colon and a
    /// psql-variable colon. With psql gone from this grammar there is no
    /// overlap to avoid, and the two bounds are simply optional the way
    /// PostgreSQL writes them.
    ///
    /// Variant ordering: only the lower-unbounded forms can begin with a colon,
    /// and no expression can, so the two are disjoint.
    #[derive(Debug)]
    pub enum BracketSubscriptValue {
        /// `[:]` and `[: upper]` — the lower `opt_slice_bound` is empty.
        LowerUnbounded(SubscriptSliceSuffix),
        /// `[lower]`, `[lower :]` and `[lower : upper]`.
        Bounded(BracketSubscriptBounds),
    }
}

recursa::ast_node! {
    /// `lower [: [upper]]` inside subscript brackets.
    #[derive(Debug)]
    pub struct BracketSubscriptBounds {
        pub lower: boxed!(Expr),
        pub slice: Option<SubscriptSliceSuffix>,
    }
}

recursa::ast_node! {
    /// Shared payload for both an index and a slice.
    #[derive(Debug)]
    #[prefix(LBRACKET)]
    #[suffix(RBRACKET)]
    #[meta(docs = "sql-expressions-subscripts")]
    pub struct BracketSubscript {
        pub content: BracketSubscriptValue,
    }
}

recursa::ast_node! {
    /// `.field` accessor in an indirection chain.
    #[derive(Debug)]
    #[meta(docs = "field-selection")]
    pub struct IndirectionField {
        #[prefix(DOT)]
        pub name: literal::AliasName,
    }
}

recursa::ast_node! {
    /// One element of an [`Indirection`] other than its last `.*`: `[idx]`,
    /// `[low:high]`, or `.field` (gram.y `indirection_el`).
    #[derive(Debug)]
    pub enum IndirectionEl {
        Subscript(BracketSubscript),
        Field(IndirectionField),
    }
}

// Operators of PostgreSQL's `subquery_Op` production, split into six enums.
// gram.y writes one production, `a_expr subquery_Op sub_type ... %prec Op`
// (gram.y:15152, 15164), and every `Expr::QuantifiedComparison*` variant
// takes that same `Op` level through `#[parse(prec = Op)]`. The split is an
// AST commitment, not a precedence one: each suffix names the operator family
// its variant holds, and collapsing them would change the public AST. Together
// the six enums cover `OperatorName`, `OPERATOR(...)` and the LIKE family
// exactly once.

recursa::ast_node! {
    /// `subquery_Op`'s comparison spellings: gram.y `MathOp`'s
    /// `< > = <= >= <>` and the operator spellings pgtk-sql parses as
    /// comparisons.
    #[derive(Debug)]
    pub enum QuantifiedCmpOperator {
        #[token(STARLTE)]
        StarLte,
        #[token(STARGTE)]
        StarGte,
        #[token(STARNEQ)]
        StarNeq,
        #[token(STARLT)]
        StarLt,
        #[token(STARGT)]
        StarGt,
        #[token(STAREQ)]
        StarEq,
        #[token(TRIPLEEQ)]
        TripleEq,
        #[token(BANGEQEQ)]
        BangEqEq,
        #[token(BANGEQ)]
        BangEq,
        #[token(LTLTLT)]
        LtLtLt,
        #[token(LTLTEQ)]
        LtLtEq,
        #[token(LTLTPIPE)]
        LtLtPipe,
        #[token(LTLT)]
        LtLt,
        #[token(LTCARET)]
        LtCaret,
        #[token(GTGTGT)]
        GtGtGt,
        #[token(GTGTEQ)]
        GtGtEq,
        #[token(GTGT)]
        GtGt,
        #[token(GTCARET)]
        GtCaret,
        #[token(HASHHASH)]
        HashHash,
        #[token(MINUSPIPEMINUS)]
        MinusPipeMinus,
        #[token(PIPEGTGT)]
        PipeGtGt,
        #[token(PIPEAMPGT)]
        PipeAmpGt,
        #[token(QUESTIONPIPEPIPE)]
        QuestionPipePipe,
        #[token(QUESTIONDASHPIPE)]
        QuestionDashPipe,
        #[token(QUESTIONHASH)]
        QuestionHash,
        #[token(QUESTIONDASH)]
        QuestionDash,
        #[token(ATATAT)]
        AtAtAt,
        #[token(ATAT)]
        AtAt,
        #[token(ATQUESTION)]
        AtQuestion,
        #[token(AMPLTPIPE)]
        AmpLtPipe,
        #[token(AMPLT)]
        AmpLt,
        #[token(AMPGT)]
        AmpGt,
        #[token(TILDELEQTILDE)]
        TildeLeqTilde,
        #[token(TILDEGEQTILDE)]
        TildeGeqTilde,
        #[token(TILDELTTILDE)]
        TildeLtTilde,
        #[token(TILDEGTTILDE)]
        TildeGtTilde,
        #[token(BANGTILDETILDESTAR)]
        BangTildeTildeStar,
        #[token(TILDETILDESTAR)]
        TildeTildeStar,
        #[token(BANGTILDETILDE)]
        BangTildeTilde,
        #[token(TILDETILDE)]
        TildeTilde,
        #[token(BANGTILDESTAR)]
        BangTildeStar,
        #[token(TILDESTAR)]
        TildeStar,
        #[token(BANGTILDE)]
        BangTilde,
        #[token(TILDEEQ)]
        TildeEq,
        #[token(LTE)]
        Lte,
        #[token(GTE)]
        Gte,
        #[token(NEQ)]
        Neq,
        #[token(LT)]
        Lt,
        #[token(GT)]
        Gt,
        #[token(EQ)]
        Eq,
        #[token(TILDE)]
        Tilde,
    }
}

recursa::ast_node! {
    /// `subquery_Op`'s `LIKE | NOT_LA LIKE | ILIKE | NOT_LA ILIKE`.
    #[derive(Debug)]
    pub enum QuantifiedLikeOperator {
        #[token(NOT LIKE)]
        NotLike,
        #[token(NOT ILIKE)]
        NotIlike,
        #[token(LIKE)]
        Like,
        #[token(ILIKE)]
        Ilike,
    }
}

recursa::ast_node! {
    /// A prefix operator that has no [`Expr`] variant of its own: gram.y
    /// `qual_Op a_expr` takes every operator, also the ones that PostgreSQL
    /// defines only as infix. The variants have the names of the characters.
    #[derive(Debug)]
    pub enum PrefixOperator {
        #[token(CONCAT)]
        PipePipe,
        #[token(CARETAT)]
        CaretAt,
        #[token(STARLTE)]
        StarLtEq,
        #[token(STARGTE)]
        StarGtEq,
        #[token(STARNEQ)]
        StarLtGt,
        #[token(STARLT)]
        StarLt,
        #[token(STARGT)]
        StarGt,
        #[token(STAREQ)]
        StarEq,
        #[token(TRIPLEEQ)]
        EqEqEq,
        #[token(BANGEQEQ)]
        BangEqEq,
        #[token(LTLTLT)]
        LtLtLt,
        #[token(LTLTEQ)]
        LtLtEq,
        #[token(LTLTPIPE)]
        LtLtPipe,
        #[token(LTMINUSGT)]
        LtMinusGt,
        #[token(LTLT)]
        LtLt,
        #[token(LTCARET)]
        LtCaret,
        #[token(LTAT)]
        LtAt,
        #[token(GTGTGT)]
        GtGtGt,
        #[token(GTGTEQ)]
        GtGtEq,
        #[token(GTGT)]
        GtGt,
        #[token(GTCARET)]
        GtCaret,
        #[token(MINUSPIPEMINUS)]
        MinusPipeMinus,
        #[token(PIPEGTGT)]
        PipeGtGt,
        #[token(PIPEAMPGT)]
        PipeAmpGt,
        #[token(PIPE)]
        Pipe,
        #[token(HASHARROWARROW)]
        HashGtGt,
        #[token(HASHARROW)]
        HashGt,
        #[token(HASHHASH)]
        HashHash,
        #[token(HASHMINUS)]
        HashMinus,
        #[token(ARROWARROW)]
        MinusGtGt,
        #[token(ARROW)]
        MinusGt,
        #[token(QUESTIONPIPEPIPE)]
        QuestionPipePipe,
        #[token(QUESTIONDASHPIPE)]
        QuestionMinusPipe,
        #[token(QUESTIONAMP)]
        QuestionAmp,
        #[token(QUESTIONHASH)]
        QuestionHash,
        #[token(QUESTION)]
        Question,
        #[token(ATATAT)]
        AtAtAt,
        #[token(ATPLUSAT)]
        AtPlusAt,
        #[token(ATQUESTION)]
        AtQuestion,
        #[token(ATGT)]
        AtGt,
        #[token(AMPLTPIPE)]
        AmpLtPipe,
        #[token(AMPAMP)]
        AmpAmp,
        #[token(AMPLT)]
        AmpLt,
        #[token(AMPGT)]
        AmpGt,
        #[token(AMP)]
        Amp,
        #[token(TILDELEQTILDE)]
        TildeLtEqTilde,
        #[token(TILDEGEQTILDE)]
        TildeGtEqTilde,
        #[token(TILDELTTILDE)]
        TildeLtTilde,
        #[token(TILDEGTTILDE)]
        TildeGtTilde,
        #[token(BANGTILDETILDESTAR)]
        BangTildeTildeStar,
        #[token(TILDETILDESTAR)]
        TildeTildeStar,
        #[token(BANGTILDETILDE)]
        BangTildeTilde,
        #[token(TILDETILDE)]
        TildeTilde,
        #[token(BANGTILDESTAR)]
        BangTildeStar,
        #[token(TILDESTAR)]
        TildeStar,
        #[token(BANGTILDE)]
        BangTilde,
        #[token(TILDEEQ)]
        TildeEq,
    }
}

recursa::ast_node! {
    /// An infix operator that has no [`Expr`] variant of its own: gram.y
    /// `a_expr qual_Op a_expr` takes every operator, also the ones that
    /// PostgreSQL defines only as prefix.
    #[derive(Debug)]
    pub enum InfixOperator {
        #[token(BANGEQMINUS)]
        BangEqMinus,
        #[token(PIPEPIPESLASH)]
        PipePipeSlash,
        #[token(PIPESLASH)]
        PipeSlash,
        #[token(ATMINUSAT)]
        AtMinusAt,
        #[token(ATHASHAT)]
        AtHashAt,
        #[token(ATPLUSAT)]
        AtPlusAt,
        #[token(ATSIGN)]
        At,
    }
}

recursa::ast_node! {
    /// `subquery_Op`'s generic operator spellings: `||`, `^@`, every spelling
    /// that is only a prefix operator elsewhere in `Expr`, the multi-character
    /// custom operators, and `OPERATOR(any_operator)` (gram.y:889
    /// `%left Op OPERATOR`).
    #[derive(Debug)]
    pub enum QuantifiedOpOperator {
        #[token(CONCAT)]
        Concat,
        #[token(CARETAT)]
        CaretAt,
        #[token(BANGEQMINUS)]
        BangEqMinus,
        #[token(PIPEPIPESLASH)]
        PipePipeSlash,
        #[token(PIPESLASH)]
        PipeSlash,
        #[token(ATMINUSAT)]
        AtMinusAt,
        #[token(ATHASHAT)]
        AtHashAt,
        #[token(ATPLUSAT)]
        AtPlusAt,
        #[token(ATSIGN)]
        At,
        Custom(literal::CustomOp),
        Decorated(DecoratedOperator),
    }
}

recursa::ast_node! {
    /// `subquery_Op`'s `+` and `-`, and the bitwise and JSON operator
    /// spellings PostgreSQL's scanner returns as `Op`.
    #[derive(Debug)]
    pub enum QuantifiedAddOperator {
        #[token(LTMINUSGT)]
        LtMinusGt,
        #[token(LTAT)]
        LtAt,
        #[token(HASHARROWARROW)]
        HashArrowArrow,
        #[token(HASHARROW)]
        HashArrow,
        #[token(HASHMINUS)]
        HashMinus,
        #[token(ARROWARROW)]
        ArrowArrow,
        #[token(ARROW)]
        Arrow,
        #[token(QUESTIONPIPE)]
        QuestionPipe,
        #[token(QUESTIONAMP)]
        QuestionAmp,
        #[token(ATGT)]
        AtGt,
        #[token(AMPAMP)]
        AmpAmp,
        #[token(PLUS)]
        Plus,
        #[token(MINUS)]
        Minus,
        #[token(POUND)]
        Pound,
        #[token(AMP)]
        Amp,
        #[token(PIPE)]
        Pipe,
        #[token(QUESTION)]
        Question,
    }
}

recursa::ast_node! {
    /// `subquery_Op`'s `*`, `/` and `%`.
    #[derive(Debug)]
    pub enum QuantifiedMulOperator {
        #[token(STAR)]
        Star,
        #[token(SLASH)]
        Slash,
        #[token(PERCENT)]
        Percent,
    }
}

recursa::ast_node! {
    /// `subquery_Op`'s `^`.
    #[derive(Debug)]
    pub enum QuantifiedPowOperator {
        #[token(CARET)]
        Caret,
    }
}

recursa::ast_node! {
    /// gram.y:16494 `OPERATOR '(' any_operator ')'`, the explicit spelling
    /// that `qual_Op`, `qual_all_Op` and `subquery_Op` share. It names any
    /// operator, a `MathOp` included, with an optional schema path.
    ///
    /// A string literal can follow the `)`, because `qual_Op a_expr` and
    /// `a_expr qual_Op a_expr` take each `a_expr` (REL_17_11 gram.y 14844,
    /// 14846): `SELECT 1 OPERATOR(+) '2'` (issue #89).
    #[derive(Debug)]
    #[prefix(OPERATOR LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "sql-expressions-operator-calls")]
    pub struct DecoratedOperator {
        pub name: crate::ast::shared::names::QualifiedOperatorName,
    }
}

impl<'input> DecoratedOperator<'input> {
    /// The operator name between the parentheses.
    pub fn name(&self) -> &crate::ast::shared::names::QualifiedOperatorName<'input> {
        &self.name
    }
}

recursa::ast_node! {
    /// `ANY`, `SOME`, or `ALL` following a comparison operator.
    #[derive(Debug)]
    pub enum QuantifiedComparisonKind {
        #[token(ANY)]
        Any,
        #[token(SOME)]
        Some,
        #[token(ALL)]
        All,
    }
}

recursa::ast_node! {
    /// The single expression or query inside a quantified comparison.
    #[derive(Debug)]
    pub enum QuantifiedComparisonOperand {
        Subquery(boxed!(Subquery)),
        Expr(boxed!(Expr)),
    }
}

recursa::ast_node! {
    /// `{ANY|SOME|ALL} (expression-or-query)` — gram.y `sub_type '(' a_expr ')'`
    /// and `sub_type select_with_parens`, shared by every quantified variant.
    #[derive(Debug)]
    #[meta(docs = "functions-subquery-any-some; functions-subquery-all")]
    pub struct QuantifiedComparisonTail {
        pub kind: QuantifiedComparisonKind,
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub operand: QuantifiedComparisonOperand,
    }
}

recursa::ast_node! {
    /// `comparison operator {ANY|SOME|ALL} (expression-or-query)` after a left operand.
    #[derive(Debug)]
    #[pretty(break_before = soft)]
    pub struct QuantifiedComparisonCmpSuffix {
        pub operator: QuantifiedCmpOperator,
        pub tail: QuantifiedComparisonTail,
    }
}

recursa::ast_node! {
    /// `LIKE-family operator {ANY|SOME|ALL} (expression-or-query)` after a left operand.
    #[derive(Debug)]
    #[pretty(break_before = soft)]
    pub struct QuantifiedComparisonLikeSuffix {
        pub operator: QuantifiedLikeOperator,
        pub tail: QuantifiedComparisonTail,
    }
}

recursa::ast_node! {
    /// `generic operator {ANY|SOME|ALL} (expression-or-query)` after a left operand.
    #[derive(Debug)]
    #[pretty(break_before = soft)]
    pub struct QuantifiedComparisonOpSuffix {
        pub operator: QuantifiedOpOperator,
        pub tail: QuantifiedComparisonTail,
    }
}

recursa::ast_node! {
    /// `additive operator {ANY|SOME|ALL} (expression-or-query)` after a left operand.
    #[derive(Debug)]
    #[pretty(break_before = soft)]
    pub struct QuantifiedComparisonAddSuffix {
        pub operator: QuantifiedAddOperator,
        pub tail: QuantifiedComparisonTail,
    }
}

recursa::ast_node! {
    /// `multiplicative operator {ANY|SOME|ALL} (expression-or-query)` after a left operand.
    #[derive(Debug)]
    #[pretty(break_before = soft)]
    pub struct QuantifiedComparisonMulSuffix {
        pub operator: QuantifiedMulOperator,
        pub tail: QuantifiedComparisonTail,
    }
}

recursa::ast_node! {
    /// `exponentiation operator {ANY|SOME|ALL} (expression-or-query)` after a left operand.
    #[derive(Debug)]
    #[pretty(break_before = soft)]
    pub struct QuantifiedComparisonPowSuffix {
        pub operator: QuantifiedPowOperator,
        pub tail: QuantifiedComparisonTail,
    }
}

recursa::ast_node! {
    /// EXISTS subquery: `EXISTS (SELECT ...)`
    #[derive(Debug)]
    #[meta(docs = "functions-subquery-exists")]
    pub struct ExistsExpr {
        #[prefix(EXISTS LPAREN)]
        #[suffix(RPAREN)]
        pub subquery: boxed!(Subquery),
    }
}

recursa::ast_node! {
    /// The elements of an `ARRAY[...]` constructor: gram.y `array_expr: '['
    /// expr_list ']' | '[' array_expr_list ']' | '[' ']'` (REL_17_11 gram.y
    /// 16754-16772). The elements are all expressions or all bracketed
    /// sub-lists (for multi-dimensional literals like `ARRAY[[1,2],[3,4]]`),
    /// never both, so `ARRAY[1, [2]]` is a syntax error (issue #59).
    ///
    /// Variant ordering: `Nested` leads with `[`, which no expression atom
    /// does, so dispatch is unambiguous.
    #[derive(Debug)]
    pub enum ArrayElements {
        Nested(#[sep(COMMA)] one_or_many!(NestedArrayElements)),
        Exprs(#[sep(COMMA)] one_or_many!(Expr)),
    }
}

recursa::ast_node! {
    /// One bracketed sub-list inside a multi-dimensional `ARRAY[...]` literal.
    #[derive(Debug)]
    #[prefix(LBRACKET)]
    #[suffix(RBRACKET)]
    pub struct NestedArrayElements {
        pub elements: Option<ArrayElements>,
    }
}

recursa::ast_node! {
    /// ARRAY bracket constructor: `ARRAY[expr, ...]`, including the
    /// multi-dimensional form `ARRAY[[1,2],[3,4]]` and the empty `ARRAY[]`.
    ///
    /// PostgreSQL's `array_expr` keeps `'[' ']'` as its own alternative, so the
    /// element list is nullable. The `ARRAY` keyword still leads the node, which
    /// keeps the opening bracket visible to FIRST-k analysis, exactly as the
    /// nested `NestedArrayElements` list above already relies on.
    #[derive(Debug)]
    #[prefix(ARRAY LBRACKET)]
    #[suffix(RBRACKET)]
    #[meta(docs = "sql-syntax-array-constructors")]
    pub struct ArrayBracket {
        pub elements: Option<ArrayElements>,
    }
}

recursa::ast_node! {
    /// ARRAY subquery constructor: `ARRAY(subquery)`
    #[derive(Debug)]
    #[meta(docs = "sql-syntax-array-constructors")]
    pub struct ArraySubquery {
        #[prefix(ARRAY LPAREN)]
        #[suffix(RPAREN)]
        pub subquery: boxed!(Subquery),
    }
}

recursa::ast_node! {
    /// ARRAY constructor: `ARRAY[expr, ...]` or `ARRAY(subquery)`
    ///
    /// Variant ordering: Bracket (`ARRAY[`) has a longer first_pattern than
    /// Subquery (`ARRAY(`) because `[` is a different token than `(`.
    #[derive(Debug)]
    #[meta(docs = "sql-syntax-array-constructors")]
    pub enum ArrayExpr {
        Bracket(ArrayBracket),
        Subquery(ArraySubquery),
    }
}

recursa::ast_node! {
    /// `GROUPING(expr, ...)` — the grouping-set membership function.
    ///
    /// gram.y keeps this as `func_expr_common_subexpr: GROUPING '(' expr_list
    /// ')'`. `GROUPING` is a `COL_NAME` keyword, so it is a `ColId` but not a
    /// `type_function_name`: it can be a bare column reference, never an
    /// ordinary function name, and the call form needs its own production.
    #[derive(Debug)]
    #[prefix(GROUPING LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-aggregate: GROUPING")]
    pub struct GroupingCall {
        #[sep(COMMA)]
        pub args: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// `COALESCE(expr, ...)`: gram.y:15848 `func_expr_common_subexpr: COALESCE
    /// '(' expr_list ')'`, PostgreSQL's `CoalesceExpr`.
    ///
    /// `COALESCE` is a `COL_NAME` keyword, so it is a `ColId` but not a
    /// `type_function_name`: a bare `coalesce` is a column reference and
    /// `coalesce(...)` is only ever this production. `expr_list` has neither
    /// `*`, `DISTINCT`, `VARIADIC` nor named arguments, and cannot be empty.
    #[derive(Debug)]
    #[prefix(COALESCE LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-coalesce-nvl-ifnull")]
    pub struct CoalesceExpr {
        #[sep(COMMA)]
        pub args: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// `GREATEST(expr, ...)`: gram.y:15856 `func_expr_common_subexpr: GREATEST
    /// '(' expr_list ')'`, PostgreSQL's `MinMaxExpr` with `IS_GREATEST`.
    /// `GREATEST` is a `COL_NAME` keyword, as [`CoalesceExpr`] describes.
    #[derive(Debug)]
    #[prefix(GREATEST LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-greatest-least")]
    pub struct GreatestExpr {
        #[sep(COMMA)]
        pub args: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// `LEAST(expr, ...)`: gram.y:15865 `func_expr_common_subexpr: LEAST '('
    /// expr_list ')'`, PostgreSQL's `MinMaxExpr` with `IS_LEAST`. `LEAST` is a
    /// `COL_NAME` keyword, as [`CoalesceExpr`] describes.
    #[derive(Debug)]
    #[prefix(LEAST LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-greatest-least")]
    pub struct LeastExpr {
        #[sep(COMMA)]
        pub args: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// `NULLIF(left, right)`: gram.y:15844 `func_expr_common_subexpr: NULLIF
    /// '(' a_expr ',' a_expr ')'`, PostgreSQL's `A_Expr` of kind
    /// `AEXPR_NULLIF`. It takes exactly two arguments. `NULLIF` is a
    /// `COL_NAME` keyword, as [`CoalesceExpr`] describes.
    #[derive(Debug)]
    #[prefix(NULLIF LPAREN)]
    #[suffix(RPAREN)]
    #[meta(name = "NULLIF Expression", docs = "functions-nullif")]
    pub struct NullIfExpr {
        pub left: boxed!(Expr),
        #[prefix(COMMA)]
        pub right: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `XMLCONCAT(expr, ...)`: gram.y:15874 `func_expr_common_subexpr:
    /// XMLCONCAT '(' expr_list ')'`, PostgreSQL's `XmlExpr` with
    /// `IS_XMLCONCAT`. `XMLCONCAT` is a `COL_NAME` keyword, as
    /// [`CoalesceExpr`] describes.
    #[derive(Debug)]
    #[prefix(XMLCONCAT LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-producing-xml-xmlconcat")]
    pub struct XmlConcatExpr {
        #[sep(COMMA)]
        pub args: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// `NORMALIZE(expr [, form])`: gram.y:15730 `NORMALIZE '(' a_expr ')'` and
    /// gram.y:15737 `NORMALIZE '(' a_expr ',' unicode_normal_form ')'`.
    ///
    /// PostgreSQL builds a call of `pg_catalog.normalize` whose second
    /// argument is the string constant `'NFC'`, `'NFD'`, `'NFKC'` or `'NFKD'`
    /// (`makeStringConst`), so the form is a keyword here and never a column
    /// reference. `NORMALIZE` is a `COL_NAME` keyword, as [`CoalesceExpr`]
    /// describes. The form enum is the one `IS [NOT] [form] NORMALIZED` uses.
    #[derive(Debug)]
    #[prefix(NORMALIZE LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-string: normalize")]
    pub struct NormalizeExpr {
        pub arg: boxed!(Expr),
        #[prefix(COMMA)]
        pub form: Option<UnicodeNormalForm>,
    }
}

recursa::ast_node! {
    /// ROW constructor: `ROW(expr, ...)` or the empty `ROW()`.
    ///
    /// PostgreSQL's `row` production keeps `ROW '(' expr_list ')'` and
    /// `ROW '(' ')'` as separate alternatives. A row of two values has its own
    /// variant, because `OVERLAPS` takes only those ([`RowPair`]).
    #[derive(Debug)]
    #[meta(docs = "sql-syntax-row-constructors")]
    pub enum RowExpr {
        #[token(ROW LPAREN RPAREN)]
        Empty,
        #[prefix(ROW LPAREN)]
        #[suffix(RPAREN)]
        One(boxed!(Expr)),
        #[prefix(ROW LPAREN)]
        #[suffix(RPAREN)]
        Two(boxed!(Expr), #[prefix(COMMA)] boxed!(Expr)),
        #[prefix(ROW LPAREN)]
        #[suffix(RPAREN)]
        More(boxed!(Expr), #[prefix(COMMA)] boxed!(Expr), MoreRowValues),
    }
}

impl<'input> RowExpr<'input> {
    /// The values of the row, in order.
    pub fn values(&self) -> Vec<&Expr<'input>> {
        match self {
            RowExpr::Empty => Vec::new(),
            RowExpr::One(value) => vec![value],
            RowExpr::Two(first, second) => vec![first, second],
            RowExpr::More(first, second, more) => more.after(first, second),
        }
    }
}

recursa::ast_node! {
    /// `WHEN cond THEN result` arm of a CASE expression.
    #[derive(Debug)]
    pub struct CaseWhenArm {
        #[prefix(WHEN)]
        pub condition: boxed!(Expr),
        #[prefix(THEN)]
        pub result: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `ELSE result` clause of a CASE expression.
    #[derive(Debug)]
    pub struct CaseElse {
        #[prefix(ELSE)]
        pub result: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// Searched CASE body: `WHEN cond THEN result [...] [ELSE result]`.
    ///
    /// The body opens no group: a CASE too wide for one line puts each arm on
    /// its own line, one level in ([`CaseExpr`]).
    #[derive(Debug)]
    #[pretty(group = none)]
    #[meta(docs = "functions-case")]
    pub struct CaseSearched {
        #[pretty(indent, break_before = soft)]
        pub first_arm: CaseWhenArm,
        #[pretty(indent, break_before = soft)]
        pub rest_arms: zero_or_many!(CaseWhenArm),
        #[pretty(indent, break_before = soft)]
        pub else_clause: Option<CaseElse>,
    }
}

recursa::ast_node! {
    /// Simple CASE body: `operand WHEN val THEN result [...] [ELSE result]`.
    ///
    /// The operand stays on the line of `CASE`; the arms break as in
    /// [`CaseSearched`].
    #[derive(Debug)]
    #[pretty(group = none)]
    #[meta(docs = "functions-case")]
    pub struct CaseSimple {
        pub operand: boxed!(Expr),
        #[pretty(indent, break_before = soft)]
        pub first_arm: CaseWhenArm,
        #[pretty(indent, break_before = soft)]
        pub rest_arms: zero_or_many!(CaseWhenArm),
        #[pretty(indent, break_before = soft)]
        pub else_clause: Option<CaseElse>,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    #[pretty(group = none)]
    pub enum CaseBody {
        Searched(CaseSearched),
        Simple(CaseSimple),
    }
}

recursa::ast_node! {
    /// CASE expression with its common `CASE` / `END` delimiters factored out.
    #[derive(Debug)]
    #[meta(docs = "functions-case")]
    pub struct CaseExpr {
        #[prefix(CASE)]
        #[suffix(END)]
        pub body: CaseBody,
    }
}

recursa::ast_node! {
    /// One `opt_array_bounds` element: `[]` or `[N]`.
    ///
    /// Postgres syntax: `Typename opt_array_bounds` allows arbitrary repetition
    /// of either form (`int4[]`, `int4[1]`, `varchar(4)[2][3]`, …). Variant
    /// ordering: `Sized` (`[N]`, 3 tokens) before `Empty` (`[]`, 2 tokens) so
    /// longest-match-wins picks the longer form when an integer literal is
    /// present between the brackets.
    #[derive(Debug, PartialEq, Eq)]
    #[meta(docs = "arrays-declaration")]
    pub enum ArraySuffix {
        Sized(ArraySuffixSized),
        Empty(ArraySuffixEmpty),
    }
}

recursa::ast_node! {
    /// `[N]` array bound.
    #[derive(Debug, PartialEq, Eq)]
    pub struct ArraySuffixSized {
        #[prefix(LBRACKET)]
        #[suffix(RBRACKET)]
        pub bounds: literal::IntegerLit,
    }
}

recursa::ast_node! {
    /// `[]` array suffix (unbounded).
    #[derive(Debug, PartialEq, Eq)]
    pub enum ArraySuffixEmpty {
        #[token(LBRACKET RBRACKET)]
        Value,
    }
}

recursa::ast_node! {
    /// gram.y `Typename` (REL_17_11 14294-14327): a `SimpleTypename` with an
    /// optional `SETOF` and an optional array decoration. Examples:
    /// `numeric(10,0)`, `timestamp with time zone`, `interval day to minute`,
    /// `integer[]`, `int4[][][]`, `varchar(4)[2][3]`, `text ARRAY[4]`.
    #[derive(Debug)]
    #[meta(docs = "datatype")]
    pub struct CastType {
        /// `SETOF`. PostgreSQL refuses it after the parse where it has no
        /// meaning, and ignores it in a cast.
        #[presence(SETOF)]
        pub setof: bool,
        pub head: CastTypeHead,
        pub array: Option<TypeArray>,
    }
}

recursa::ast_node! {
    /// The array decoration of gram.y `Typename` (REL_17_11 14294-14327):
    /// `opt_array_bounds` (one or more `[]` or `[n]`) or the SQL-standard
    /// `ARRAY` or `ARRAY[n]`, never both. So `int[0] ARRAY` is a syntax error
    /// (issue #51).
    #[derive(Debug, PartialEq, Eq)]
    #[meta(docs = "arrays-declaration")]
    pub enum TypeArray {
        Bounds(one_or_many!(ArraySuffix)),
        Keyword(ArrayKwSuffix),
    }
}

impl<'input> TypeArray<'input> {
    /// The `[]` and `[n]` bounds. The `ARRAY` form has none.
    pub fn bounds(&self) -> &[ArraySuffix<'input>] {
        match self {
            TypeArray::Bounds(bounds) => bounds,
            TypeArray::Keyword(_) => &[],
        }
    }

    /// The `ARRAY` or `ARRAY[n]` form, if it is this form.
    pub fn keyword(&self) -> Option<&ArrayKwSuffix<'input>> {
        match self {
            TypeArray::Bounds(_) => None,
            TypeArray::Keyword(keyword) => Some(keyword),
        }
    }
}

recursa::ast_node! {
    /// The modifier-bearing portion of a cast type.
    ///
    /// PostgreSQL gives date/time and interval types dedicated productions. In
    /// particular, `WITH/WITHOUT TIME ZONE` is not a suffix on an arbitrary type;
    /// keeping it structural prevents a following `WITH UNIQUE KEYS` JSON clause
    /// from being consumed as part of a `json` cast.
    ///
    /// The arms are gram.y `SimpleTypename` (REL_17_11 14339-14368).
    #[derive(Debug)]
    pub enum CastTypeHead {
        Numeric(NumericType),
        Bit(BitType),
        Character(CharacterType),
        DateTime(DateTimeCastType),
        Interval(IntervalCastType),
        Generic(GenericType),
        /// gram.y `JsonType`: `json`, which takes no type modifiers, so
        /// `json(1)` is a syntax error.
        // From 17, `json` is a COL_NAME keyword with its own `JsonType`
        // production (research, PostgreSQL 17, "Keywords"; REL_17_11 gram.y
        // 14744). Before 17 it is an identifier-spelled type name that
        // `Generic` takes. Every version has the type, so this gate only moves
        // the word and records no version: a plain `cfg`, not `config(since)`.
        #[cfg(feature = "since-pg17")]
        #[token(JSON)]
        Json,
    }
}

recursa::ast_node! {
    /// `TIMESTAMP` or `TIME`, with their optional precision and timezone suffix.
    #[derive(Debug, PartialEq, Eq)]
    #[meta(docs = "datatype-datetime")]
    pub struct DateTimeCastType {
        pub base: DateTimeCastTypeName,
        pub precision: Option<IconstPrecision>,
        pub tz: Option<TimeZoneQualifier>,
    }
}

recursa::ast_node! {
    #[derive(Debug, PartialEq, Eq)]
    pub enum DateTimeCastTypeName {
        #[token(TIMESTAMP)]
        Timestamp,
        #[token(TIME)]
        Time,
    }
}

recursa::ast_node! {
    /// `INTERVAL`, optionally with either a full-type precision or a field range.
    #[derive(Debug, PartialEq, Eq)]
    #[prefix(INTERVAL)]
    #[meta(docs = "datatype-interval-input")]
    pub struct IntervalCastType {
        pub modifier: Option<IntervalCastTypeModifier>,
    }
}

recursa::ast_node! {
    #[derive(Debug, PartialEq, Eq)]
    pub enum IntervalCastTypeModifier {
        Precision(IconstPrecision),
        Qualifier(IntervalQualifier),
    }
}

recursa::ast_node! {
    /// gram.y `GenericType: type_function_name [attrs] opt_type_modifiers`
    /// (REL_17_11 14385-14398).
    #[derive(Debug)]
    pub struct GenericType {
        pub name: GenericTypeName,
        pub modifiers: Option<TypePrecision>,
    }
}

recursa::ast_node! {
    /// A keyword with a fixed variant in [`GenericTypeName`], as the first part
    /// of a dotted name.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum TypeNameKeyword {
        #[token(BOOL)]
        Bool,
        #[token(TEXT)]
        Text,
        #[token(SERIAL)]
        Serial,
        #[token(UNKNOWN)]
        Unknown,
    }
}

recursa::ast_node! {
    /// A dotted type name that starts with a [`TypeNameKeyword`].
    #[derive(Debug, PartialEq, Eq)]
    pub struct KeywordQualifiedTypeName {
        pub first: TypeNameKeyword,
        pub rest: one_or_many!(TypeNameAttr),
    }
}

recursa::ast_node! {
    /// The `type_function_name [attrs]` of a [`GenericType`]. `bool`, `text`,
    /// `serial` and `unknown` are pgtk-sql keywords that keep fixed variants;
    /// to gram.y they are ordinary `type_function_name`s.
    #[derive(Debug, PartialEq, Eq)]
    pub enum GenericTypeName {
        #[token(BOOL)]
        Bool,
        #[token(TEXT)]
        Text,
        #[token(SERIAL)]
        Serial,
        #[token(UNKNOWN)]
        Unknown,
        /// `text.a`: one of these words as a schema name.
        Qualified(KeywordQualifiedTypeName),
        Ident(TypeNameIdent),
    }
}

recursa::ast_node! {
    /// `ARRAY` or `ARRAY[N]` post-type-name array suffix
    /// (PG gram.y: `SimpleTypename ARRAY | SimpleTypename ARRAY '[' Iconst ']'`).
    #[derive(Debug, PartialEq, Eq)]
    #[prefix(ARRAY)]
    #[meta(docs = "arrays-declaration")]
    pub struct ArrayKwSuffix {
        pub bound: Option<ArraySuffixSized>,
    }
}

recursa::ast_node! {
    /// NOT IN list: `expr NOT IN (val, ...)` suffix.
    #[derive(Debug)]
    #[meta(docs = "functions-comparisons-not-in")]
    pub struct NotInSuffix {
        #[prefix(NOT IN)]
        pub list: InList,
    }
}

recursa::ast_node! {
    /// gram.y `ConstTypename` without `ConstDatetime` and `JsonType`, which
    /// have their own literal nodes (REL_17_11 14370-14376).
    ///
    /// These are `COL_NAME` keywords and therefore cannot also be generic
    /// function names. `double precision '1'` is `Numeric`: the two-token
    /// spelling wins over `double` as an identifier-spelled type name.
    #[derive(Debug)]
    pub enum FixedTypeCastFuncName {
        Numeric(NumericType),
        Bit(BitType),
        Character(CharacterType),
    }
}

recursa::ast_node! {
    /// gram.y `AexprConst: ConstTypename Sconst` (REL_17_11 17263) for a
    /// fixed-keyword type: `numeric '1'`, `numeric(10, 2) '1.00'`,
    /// `varchar(3) 'x'`.
    #[derive(Debug)]
    pub struct FixedTypeCastFunc {
        pub type_name: FixedTypeCastFuncName,
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// Function-style typed literal for an identifier-spelled type without
    /// typmods: `bool 'value'` or `text 'hello'`.
    ///
    /// The payload is PostgreSQL's `Sconst` and nothing else, as
    /// `AexprConst: func_name Sconst` has it: nothing stands between the name
    /// and the string, and in particular no colon. pgtk-sql used to admit psql's
    /// `:'var'` here and in the keyword-named form, which collided with the
    /// SQL/JSON `key : value` entry of `JSON_OBJECT` and `JSON_OBJECTAGG`; psql
    /// now has its own grammar, so a colon after a type name is only ever that
    /// entry separator.
    #[derive(Debug)]
    pub struct NamedTypeCastFunc {
        /// gram.y `AexprConst: func_name Sconst` — nothing stands between the
        /// name and the string. `double precision '1'` is
        /// `NumericType::DoublePrecision` in a `FixedTypeCastFunc`; a `PRECISION` admitted
        /// here would follow `type_function_name` where gram.y never has it,
        /// and `precision` is also an operator class after a column in an
        /// index element, which the LR parser could not tell apart.
        pub type_name: crate::tokens::type_function_name,
        pub value: Sconst,
    }
}

// Added in 17: `JsonType` (research, PostgreSQL 17, "Queries and expressions";
// REL_17_11 gram.y 14744). In 16, `json` is an unreserved keyword, so
// `json '...'` is a `NamedTypeCastFunc`.
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// Function-style typed literal for `json`: `json '{"a": 1}'`.
    ///
    /// `JSON` is a `COL_NAME` keyword with its own `JsonType` production in
    /// gram.y, so it reaches neither `NamedTypeCastFunc` (whose name is a
    /// `type_function_name`) nor the typmod form. `JsonType` takes no type
    /// modifiers, so none are modelled here — which also keeps this node
    /// disjoint from the `JSON ( ... )` SQL/JSON value constructor at the second
    /// token.
    #[derive(Debug)]
    #[meta(since = "pg14")]
    pub struct JsonTypeCastFunc {
        #[prefix(JSON)]
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// Function-style typed literal. Fixed-keyword type names can carry typmods
    /// directly; identifier-spelled types with typmods use
    /// [`FunctionCallTail::TypedLiteral`], where the complete call/typmod prefix
    /// is shared.
    ///
    /// Variant ordering is immaterial: `Fixed` leads with one of its own
    /// keywords, `Json` with `JSON`, and `Named` with a `type_function_name`,
    /// which admits neither.
    #[derive(Debug)]
    #[meta(docs = "sql-syntax-constants-generic")]
    pub enum TypeCastFunc {
        Fixed(FixedTypeCastFunc),
        // From 17: see `JsonTypeCastFunc`. Every version accepts
        // `json '...'`, so this gate only moves the word and records no
        // version: a plain `cfg`, not `config(since)`.
        #[cfg(feature = "since-pg17")]
        Json(JsonTypeCastFunc),
        Named(NamedTypeCastFunc),
    }
}

recursa::ast_node! {
    /// `WITH TIME ZONE` or `WITHOUT TIME ZONE` suffix for `TIMESTAMP`/`TIME`.
    #[derive(Debug, PartialEq, Eq)]
    pub enum TimeZoneQualifier {
        #[token(WITH TIME ZONE)]
        With,
        #[token(WITHOUT TIME ZONE)]
        Without,
    }
}

recursa::ast_node! {
    /// `TIMESTAMP [WITH|WITHOUT TIME ZONE] 'string'`.
    #[derive(Debug)]
    #[prefix(TIMESTAMP)]
    #[meta(docs = "datatype-datetime-input")]
    pub struct TimestampLit {
        /// Optional precision, e.g., `timestamp(6)`.
        pub precision: Option<IconstPrecision>,
        pub tz: Option<TimeZoneQualifier>,
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// `TIME [WITH|WITHOUT TIME ZONE] 'string'`.
    #[derive(Debug)]
    #[prefix(TIME)]
    #[meta(docs = "datatype-datetime-input")]
    pub struct TimeLit {
        /// Optional precision, e.g., `time(2)`.
        pub precision: Option<IconstPrecision>,
        pub tz: Option<TimeZoneQualifier>,
        pub value: Sconst,
    }
}

recursa::ast_node! {
    /// `SECOND [(p)]` — the SECOND keyword with optional fractional-second
    /// precision. Used in interval qualifiers like `SECOND(2)` or
    /// `DAY TO SECOND(2)`.
    #[derive(Debug, PartialEq, Eq)]
    #[prefix(SECOND)]
    pub struct SecondWithPrecision {
        pub precision: Option<IconstPrecision>,
    }
}

recursa::ast_node! {
    /// Optional qualifier after `INTERVAL 'str'`.
    ///
    /// Variant ordering: multi-keyword `X TO Y` forms must come before the
    /// single-keyword forms so longest-match-wins picks the fuller qualifier
    /// when available. `*ToSecond` variants use `SecondWithPrecision` which
    /// allows optional `(p)` precision.
    #[derive(Debug, PartialEq, Eq)]
    pub enum IntervalQualifier {
        #[token(YEAR TO MONTH)]
        YearToMonth,
        #[token(DAY TO HOUR)]
        DayToHour,
        #[token(DAY TO MINUTE)]
        DayToMinute,
        DayToSecond(#[prefix(DAY TO)] SecondWithPrecision),
        #[token(HOUR TO MINUTE)]
        HourToMinute,
        HourToSecond(#[prefix(HOUR TO)] SecondWithPrecision),
        MinuteToSecond(#[prefix(MINUTE TO)] SecondWithPrecision),
        #[token(YEAR)]
        Year,
        #[token(MONTH)]
        Month,
        #[token(DAY)]
        Day,
        #[token(HOUR)]
        Hour,
        #[token(MINUTE)]
        Minute,
        Second(SecondWithPrecision),
    }
}

recursa::ast_node! {
    /// gram.y `AexprConst: ConstInterval Sconst opt_interval | ConstInterval
    /// '(' Iconst ')' Sconst` (REL_17_11 17267 and 17274): `INTERVAL 'str'
    /// [qualifier]` or `INTERVAL(p) 'str'`. The form with a precision takes
    /// no qualifier, so `INTERVAL(0) '' YEAR` is a syntax error (issue #51).
    #[derive(Debug)]
    #[meta(docs = "datatype-interval-input")]
    pub struct IntervalLit {
        pub interval: IntervalKeyword,
        pub form: IntervalLitForm,
    }
}

recursa::ast_node! {
    /// The two forms of an [`IntervalLit`] after `INTERVAL`.
    #[derive(Debug)]
    pub enum IntervalLitForm {
        /// `'str' [qualifier]`.
        Qualified(IntervalLitQualified),
        /// `(p) 'str'`, e.g. `interval(2) '1 s'`.
        Precision(IntervalLitPrecision),
    }
}

recursa::ast_node! {
    /// `'str' [qualifier]` after `INTERVAL`.
    #[derive(Debug)]
    pub struct IntervalLitQualified {
        pub value: Sconst,
        pub qualifier: Option<IntervalQualifier>,
    }
}

recursa::ast_node! {
    /// `(p) 'str'` after `INTERVAL`.
    #[derive(Debug)]
    pub struct IntervalLitPrecision {
        pub precision: IconstPrecision,
        pub value: Sconst,
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub enum IntervalKeyword {
        #[token(INTERVAL)]
        Value,
    }
}

// --- XML function atoms ---
//
// Postgres `xmlelement` / `xmlattributes` / `xmlforest` use special syntax
// that does not fit a plain `FuncCall` (positional comma-separated exprs):
//
//   xmlelement(NAME ident [, xmlattributes(...)] [, content_exprs])
//   xmlattributes(expr [AS alias] [, ...])
//   xmlforest(expr [AS alias] [, ...])
//
// They are modeled here as dedicated atoms declared before `FuncCall`.

recursa::ast_node! {
    /// A `name [AS alias]` argument to `xmlattributes` / `xmlforest`.
    #[derive(Debug)]
    pub struct XmlNamedArg {
        pub value: boxed!(Expr),
        pub alias: Option<XmlNamedArgAlias>,
    }
}

recursa::ast_node! {
    /// `AS alias` suffix on an XML named argument.
    #[derive(Debug)]
    pub struct XmlNamedArgAlias {
        #[prefix(AS)]
        pub name: literal::AliasName,
    }
}

recursa::ast_node! {
    /// `xmlattributes(expr [AS alias], ...)`: gram.y `xml_attributes`, which
    /// only `xmlelement` takes, as its first argument after the name
    /// (REL_17_11 gram.y 15882-15893 and 16128). It is no expression, so
    /// `SELECT xmlattributes(1)` is a syntax error (issue #59).
    #[derive(Debug)]
    #[prefix(XMLATTRIBUTES LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-producing-xml-xmlelement")]
    pub struct XmlAttributes {
        #[sep(COMMA)]
        pub args: one_or_many!(XmlNamedArg),
    }
}

recursa::ast_node! {
    /// Optional `, xmlattributes(...) [, content_exprs]` tail of `xmlelement`.
    #[derive(Debug)]
    pub struct XmlElementAttrsTail {
        #[prefix(COMMA)]
        pub attrs: XmlAttributes,
        pub content: Option<XmlElementContentTail>,
    }
}

recursa::ast_node! {
    /// Optional `, content_exprs` tail of `xmlelement`.
    #[derive(Debug)]
    #[prefix(COMMA)]
    pub struct XmlElementContentTail {
        #[sep(COMMA)]
        pub exprs: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// What follows the name of an `xmlelement`: `, xmlattributes(...) [,
    /// content_exprs]` or `, content_exprs`.
    #[derive(Debug)]
    pub enum XmlElementTail {
        Attrs(XmlElementAttrsTail),
        Content(XmlElementContentTail),
    }
}

recursa::ast_node! {
    /// Inner contents of an `xmlelement(...)` call.
    #[derive(Debug)]
    pub struct XmlElementInner {
        #[prefix(NAME)]
        pub element_name: literal::AliasName,
        pub tail: Option<XmlElementTail>,
    }
}

recursa::ast_node! {
    /// `xmlelement(NAME ident [, xmlattributes(...)] [, content_exprs])`.
    #[derive(Debug)]
    #[meta(docs = "functions-producing-xml-xmlelement")]
    pub struct XmlElement {
        #[prefix(XMLELEMENT LPAREN)]
        #[suffix(RPAREN)]
        pub inner: XmlElementInner,
    }
}

recursa::ast_node! {
    /// `xmlforest(expr [AS alias], ...)`.
    #[derive(Debug)]
    #[prefix(XMLFOREST LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-producing-xml-xmlforest")]
    pub struct XmlForest {
        #[sep(COMMA)]
        pub args: one_or_many!(XmlNamedArg),
    }
}

recursa::ast_node! {
    /// `xmlpi(NAME ident [, content])`.
    #[derive(Debug)]
    #[meta(name = "XML Processing Instruction", docs = "functions-producing-xml-xmlpi")]
    pub struct XmlPi {
        #[prefix(XMLPI LPAREN)]
        #[suffix(RPAREN)]
        pub inner: XmlPiInner,
    }
}

recursa::ast_node! {
    /// Inner contents of an `xmlpi(...)` call.
    #[derive(Debug)]
    #[meta(name = "XML Processing Instruction Inner")]
    pub struct XmlPiInner {
        #[prefix(NAME)]
        pub target: literal::AliasName,
        pub content: Option<XmlPiContentTail>,
    }
}

recursa::ast_node! {
    /// Optional `, content_expr` tail of `xmlpi`.
    #[derive(Debug)]
    #[meta(name = "XML Processing Instruction Content Tail")]
    pub struct XmlPiContentTail {
        #[prefix(COMMA)]
        pub expr: boxed!(Expr),
    }
}

// --- More XML function atoms: XMLSERIALIZE / XMLPARSE / XMLROOT / XMLEXISTS ---
//
// Like `xmlelement` etc. these use keyword-laced syntax (`DOCUMENT`/`CONTENT`,
// `VERSION`, `PASSING BY REF`, …) that a plain `FuncCall` cannot express.

recursa::ast_node! {
    /// `DOCUMENT` / `CONTENT` — the XML value category in `XMLSERIALIZE` / `XMLPARSE`.
    #[derive(Debug)]
    #[meta(name = "XML Document Or Content")]
    pub enum XmlDocOrContent {
        #[token(DOCUMENT)]
        Document,
        #[token(CONTENT)]
        Content,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `xml_indent_option`).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `INDENT` / `NO INDENT` — output indentation option of `XMLSERIALIZE`.
    ///
    /// Variant ordering: `NoIndent` (`NO INDENT`, two tokens) before `Indent`.
    #[derive(Debug)]
    pub enum XmlIndentOption {
        #[token(NO INDENT)]
        NoIndent,
        #[token(INDENT)]
        Indent,
    }
}

recursa::ast_node! {
    /// Inner of `XMLSERIALIZE ( {DOCUMENT|CONTENT} ‹expr› AS ‹type› [[NO] INDENT] )`.
    #[derive(Debug)]
    pub struct XmlSerializeInner {
        pub which: XmlDocOrContent,
        pub value: boxed!(Expr),
        /// gram.y `AS SimpleTypename`, with no array decoration (REL_17_11
        /// 15930; issue #51).
        #[prefix(AS)]
        pub ty: CastTypeHead,
        // Added in 16: see `XmlIndentOption`.
        #[config(since = pg16)]
        pub indent: Option<XmlIndentOption>,
    }
}

recursa::ast_node! {
    /// `XMLSERIALIZE ( {DOCUMENT|CONTENT} ‹expr› AS ‹type› [[NO] INDENT] )`.
    #[derive(Debug)]
    #[meta(docs = "datatype-xml-creating")]
    pub struct XmlSerialize {
        #[prefix(XMLSERIALIZE LPAREN)]
        #[suffix(RPAREN)]
        pub inner: XmlSerializeInner,
    }
}

recursa::ast_node! {
    /// Inner of `XMLPARSE ( {DOCUMENT|CONTENT} ‹expr› [{PRESERVE|STRIP} WHITESPACE] )`.
    #[derive(Debug)]
    pub struct XmlParseInner {
        pub which: XmlDocOrContent,
        pub value: boxed!(Expr),
        pub whitespace: Option<XmlWhitespaceOption>,
    }
}

recursa::ast_node! {
    /// gram.y `xml_whitespace_option`. `STRIP WHITESPACE` is the default.
    #[derive(Debug)]
    pub enum XmlWhitespaceOption {
        #[token(PRESERVE WHITESPACE)]
        Preserve,
        #[token(STRIP WHITESPACE)]
        Strip,
    }
}

recursa::ast_node! {
    /// `XMLPARSE ( {DOCUMENT|CONTENT} ‹expr› [{PRESERVE|STRIP} WHITESPACE] )`.
    #[derive(Debug)]
    #[meta(docs = "datatype-xml-creating")]
    pub struct XmlParse {
        #[prefix(XMLPARSE LPAREN)]
        #[suffix(RPAREN)]
        pub inner: XmlParseInner,
    }
}

recursa::ast_node! {
    /// `VERSION {‹expr› | NO VALUE}` — the version argument of `XMLROOT`.
    ///
    /// Variant ordering: `NoValue` (`NO VALUE`) before the catch-all `Expr`.
    #[derive(Debug)]
    pub enum XmlVersionValue {
        #[token(NO VALUE)]
        NoValue,
        Expr(boxed!(Expr)),
    }
}

recursa::ast_node! {
    /// `VERSION {…}` clause of `XMLROOT`.
    #[derive(Debug)]
    pub struct XmlRootVersion {
        #[prefix(VERSION)]
        pub value: XmlVersionValue,
    }
}

recursa::ast_node! {
    /// `STANDALONE {YES | NO [VALUE]}`.
    ///
    /// Variant ordering: `NoValue` (`NO VALUE`) before bare `No`.
    #[derive(Debug)]
    pub enum XmlStandaloneValue {
        #[token(YES)]
        Yes,
        #[token(NO VALUE)]
        NoValue,
        #[token(NO)]
        No,
    }
}

recursa::ast_node! {
    /// `, STANDALONE {…}` clause of `XMLROOT`.
    #[derive(Debug)]
    pub struct XmlRootStandalone {
        #[prefix(COMMA STANDALONE)]
        pub value: XmlStandaloneValue,
    }
}

recursa::ast_node! {
    /// Inner of `XMLROOT ( ‹xml› , VERSION {…} [, STANDALONE {…}] )`.
    #[derive(Debug)]
    pub struct XmlRootInner {
        pub value: boxed!(Expr),
        #[prefix(COMMA)]
        pub version: XmlRootVersion,
        pub standalone: Option<XmlRootStandalone>,
    }
}

recursa::ast_node! {
    /// `XMLROOT ( ‹xml› , VERSION {…} [, STANDALONE {…}] )`.
    #[derive(Debug)]
    #[meta(docs = "functions-producing-xml-xmlroot")]
    pub struct XmlRoot {
        #[prefix(XMLROOT LPAREN)]
        #[suffix(RPAREN)]
        pub inner: XmlRootInner,
    }
}

recursa::ast_node! {
    /// `BY REF` / `BY VALUE` qualifier of an `XMLEXISTS` / `XMLTABLE` PASSING clause.
    #[derive(Debug)]
    pub enum XmlRefOrValue {
        #[token(REF)]
        Ref,
        #[token(VALUE)]
        Value,
    }
}

recursa::ast_node! {
    /// `BY {REF|VALUE}` qualifier.
    #[derive(Debug)]
    pub struct XmlPassingBy {
        #[prefix(BY)]
        pub which: XmlRefOrValue,
    }
}

recursa::ast_node! {
    /// Inner of `XMLEXISTS ( ‹xpath› PASSING [BY {REF|VALUE}] ‹doc› [BY {REF|VALUE}] )`.
    ///
    /// gram.y `XMLEXISTS '(' c_expr xmlexists_argument ')'` and
    /// `xmlexists_argument: PASSING ... c_expr ...` (REL_17_11 15894 and
    /// 16168-16185): the path and the document are each a `c_expr`, so an
    /// operator expression needs parentheses (issue #59).
    #[derive(Debug)]
    pub struct XmlExistsInner {
        pub xpath: boxed!(CExpr),
        pub passing: XmlExistsPassing,
    }
}

recursa::ast_node! {
    /// Required `PASSING` clause of `XMLEXISTS`.
    #[derive(Debug)]
    pub struct XmlExistsPassing {
        #[prefix(PASSING)]
        pub document: XmlExistsDocument,
        pub by_after: Option<XmlPassingBy>,
    }
}

recursa::ast_node! {
    /// The document expression, optionally introduced by `BY REF` / `BY VALUE`.
    #[derive(Debug)]
    pub enum XmlExistsDocument {
        Qualified(XmlExistsQualifiedDocument),
        Plain(boxed!(CExpr)),
    }
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct XmlExistsQualifiedDocument {
        pub by: XmlPassingBy,
        pub doc: boxed!(CExpr),
    }
}

recursa::ast_node! {
    /// `XMLEXISTS ( ‹xpath› PASSING [BY {REF|VALUE}] ‹doc› [BY {REF|VALUE}] )`.
    #[derive(Debug)]
    #[meta(docs = "xml-exists")]
    pub struct XmlExists {
        #[prefix(XMLEXISTS LPAREN)]
        #[suffix(RPAREN)]
        pub inner: XmlExistsInner,
    }
}

recursa::ast_node! {
    /// The tail of an `IS DOCUMENT` predicate: `[NOT] DOCUMENT`.
    #[derive(Debug)]
    #[meta(docs = "functions-producing-xml-is-document")]
    pub struct IsDocumentTail {
        #[suffix(DOCUMENT)]
        #[presence(NOT)]
        pub not: bool,
    }
}

// --- SQL-standard string function atoms ---
//
// TRIM/SUBSTRING/POSITION/OVERLAY use special syntax with FROM/IN/PLACING/FOR
// separators inside parens that don't fit a comma-separated FuncCall.

recursa::ast_node! {
    /// Trim direction: `LEADING | TRAILING | BOTH`.
    #[derive(Debug)]
    pub enum TrimDir {
        #[token(LEADING)]
        Leading,
        #[token(TRAILING)]
        Trailing,
        #[token(BOTH)]
        Both,
    }
}

recursa::ast_node! {
    /// Inside of `TRIM(...)`. Forms per gram.y `trim_list`:
    ///   `[LEADING|TRAILING|BOTH] [chars] FROM source`  — explicit FROM form
    ///   `[LEADING|TRAILING|BOTH] expr_list`            — direction + bare args
    ///                                                    (gram.y `a_expr FROM
    ///                                                    expr_list | FROM
    ///                                                    expr_list | expr_list`)
    ///   (a fully-positional `TRIM(src, chars)` form is left to ordinary FuncCall.)
    ///
    /// `from_args` carries the explicit-FROM tail when present; otherwise
    /// `bare_args` carries the bare expression list (single expr in PG's
    /// regression corpus, but PG admits multiple).
    #[derive(Debug)]
    pub struct TrimInner {
        pub dir: Option<TrimDir>,
        pub tail: TrimTail,
    }
}

recursa::ast_node! {
    /// Tail of `TRIM(...)` after the optional direction keyword.
    ///
    /// Variant ordering: `FromArgs` first because its leading `FROM` token is
    /// distinct from any `Expr` atom; `WithChars` second because the `[chars]
    /// FROM source` form starts with an Expr; `BareArgs` last as the catch-all
    /// `[expr, ...]` (no `FROM`) form for `trim(LEADING ' foo ')` shapes.
    #[derive(Debug)]
    pub enum TrimTail {
        /// `FROM expr_list` — explicit-FROM, no leading chars.
        FromArgs(TrimFromArgs),
        /// `chars FROM source` — explicit-FROM with leading chars.
        Values(TrimValues),
    }
}

recursa::ast_node! {
    /// `FROM expr_list` tail of `TRIM(...)`.
    #[derive(Debug)]
    #[prefix(FROM)]
    pub struct TrimFromArgs {
        #[sep(COMMA)]
        pub args: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// `chars FROM source` tail of `TRIM(...)`.
    #[derive(Debug)]
    pub struct TrimWithChars {
        pub chars: boxed!(Expr),
        /// `prefix_each` states the element-wise attachment this site already
        /// lowers to: `FROM` wraps every value, so `FROM a FROM b` is accepted
        /// where gram.y `trim_list: a_expr FROM expr_list` (REL_17_11 gram.y
        /// 16710) reads it once. Every real `TRIM` form is single-element, so
        /// the site is latent; #59 section C records that and leaves the
        /// container repair open.
        #[prefix_each(FROM)]
        #[sep(COMMA)]
        pub args: one_or_many!(Expr),
    }
}

recursa::ast_node! {
    /// A value-led TRIM tail. A following `FROM` turns the first value into the
    /// trim character; comma suffixes represent the ordinary function form.
    #[derive(Debug)]
    pub struct TrimValues {
        pub first: boxed!(Expr),
        /// gram.y `trim_list: a_expr FROM expr_list | expr_list`: after the first
        /// expression either `FROM expr_list` or the rest of one `expr_list`,
        /// never both, so a comma after `FROM b` continues that list.
        pub rest: Option<TrimValuesRest>,
    }
}

recursa::ast_node! {
    /// What follows the first expression of a `trim_list`.
    ///
    /// Variant ordering: `From` starts with `FROM`, `More` with a comma.
    #[derive(Debug)]
    pub enum TrimValuesRest {
        From(TrimFromArgs),
        More(TrimMoreArgs),
    }
}

recursa::ast_node! {
    /// `, expr [, expr ...]`.
    #[derive(Debug, derive_more :: Deref)]
    pub struct TrimMoreArgs(#[deref] pub one_or_many!(TrimMoreArg));
}

recursa::ast_node! {
    #[derive(Debug)]
    pub struct TrimMoreArg {
        #[prefix(COMMA)]
        pub value: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `TRIM([LEADING|TRAILING|BOTH] [chars] FROM source)`.
    #[derive(Debug)]
    #[meta(docs = "functions-string: trim")]
    pub struct TrimCall {
        #[prefix(TRIM LPAREN)]
        #[suffix(RPAREN)]
        pub inner: TrimInner,
    }
}

recursa::ast_node! {
    /// `FOR len` suffix in `SUBSTRING(... FROM ... FOR ...)` / `OVERLAY(...)`.
    #[derive(Debug)]
    pub struct ForCount {
        #[prefix(FOR)]
        pub count: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `FROM start [FOR len]` form for SUBSTRING.
    #[derive(Debug)]
    pub struct SubstringFromFor {
        #[prefix(FROM)]
        pub start: boxed!(Expr),
        pub for_count: Option<ForCount>,
    }
}

recursa::ast_node! {
    /// `SIMILAR pattern ESCAPE escape` form for SUBSTRING.
    #[derive(Debug)]
    pub struct SubstringSimilar {
        #[prefix(SIMILAR)]
        pub pattern: boxed!(Expr),
        #[prefix(ESCAPE)]
        pub escape: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `FOR len [FROM start]` form for SUBSTRING.
    #[derive(Debug)]
    pub struct SubstringForFrom {
        #[prefix(FOR)]
        pub count: boxed!(Expr),
        #[prefix(FROM)]
        pub start: Option<boxed!(Expr)>,
    }
}

recursa::ast_node! {
    /// The tail of gram.y `substr_list` after its first expression.
    ///
    /// Variant ordering is immaterial: the alternatives lead with `SIMILAR`,
    /// `FROM` and `FOR`.
    #[derive(Debug)]
    pub enum SubstringTail {
        Similar(SubstringSimilar),
        FromFor(SubstringFromFor),
        ForFrom(SubstringForFrom),
    }
}

recursa::ast_node! {
    /// gram.y `substr_list`: the SQL-standard argument of `SUBSTRING`.
    #[derive(Debug)]
    pub struct SubstringSpecial {
        pub source: boxed!(Expr),
        pub tail: SubstringTail,
    }
}

recursa::ast_node! {
    /// Inner of `SUBSTRING(...)`.
    ///
    /// Besides the SQL-standard forms, gram.y keeps `SUBSTRING '('
    /// func_arg_list_opt ')'` so that a function named `substring` can be
    /// called without the special syntax — the `substring(x, 3, 1)` spelling.
    /// `SUBSTRING` is a `COL_NAME` keyword and can never be an ordinary
    /// `FuncCall` name, so that form belongs here.
    #[derive(Debug)]
    pub enum SubstringInner {
        Special(SubstringSpecial),
        Args(FunctionArgumentList),
    }
}

recursa::ast_node! {
    /// `COLLATION FOR (expr)` — SQL-standard collation introspection.
    #[derive(Debug)]
    #[meta(docs = "functions-info: COLLATION FOR")]
    pub struct CollationForCall {
        #[prefix(COLLATION FOR LPAREN)]
        #[suffix(RPAREN)]
        pub arg: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `expr AS cast_type` — inner of `CAST(...)`. gram.y's rule is `CAST '('
    /// a_expr AS Typename ')'`, with no collation: PostgreSQL rejects `CAST(x
    /// AS text COLLATE "C")`.
    #[derive(Debug)]
    pub struct CastAsInner {
        pub value: boxed!(Expr),
        #[prefix(AS)]
        pub target: CastType,
    }
}

recursa::ast_node! {
    /// `TREAT(expr AS type)`: gram.y:15797 `func_expr_common_subexpr: TREAT
    /// '(' a_expr AS Typename ')'`. PostgreSQL turns it into a call of the
    /// function named after the type. `TREAT` is a `COL_NAME` keyword, as
    /// [`CoalesceExpr`] describes.
    #[derive(Debug)]
    pub struct TreatCall {
        #[prefix(TREAT LPAREN)]
        #[suffix(RPAREN)]
        pub inner: CastAsInner,
    }
}

recursa::ast_node! {
    /// `CAST(expr AS type)` — SQL-standard cast form.
    #[derive(Debug)]
    #[meta(docs = "sql-syntax-type-casts")]
    pub struct CastCall {
        #[prefix(CAST LPAREN)]
        #[suffix(RPAREN)]
        pub inner: CastAsInner,
    }
}

recursa::ast_node! {
    /// `SUBSTRING(source FROM start [FOR len])` /
    /// `SUBSTRING(source SIMILAR pattern ESCAPE escape)` /
    /// `SUBSTRING([arg, ...])`.
    #[derive(Debug)]
    #[prefix(SUBSTRING LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-string: substring")]
    pub struct SubstringCall {
        #[pretty(indent, break_before = soft, break_after = soft)]
        pub inner: Option<SubstringInner>,
    }
}

recursa::ast_node! {
    /// Inner of `POSITION(needle IN haystack)`.
    ///
    /// PostgreSQL's `position_list` parses the needle as `b_expr`, its restricted
    /// expression grammar, so the delimiter `IN` cannot be consumed as the
    /// ordinary expression-level `IN` extender. The exclusions below are the
    /// infix/postfix productions present in `a_expr` but absent from `b_expr` in
    /// the vendored PostgreSQL 17 grammar. Symbolic operators, comparisons,
    /// casts, `IS [NOT] DISTINCT FROM`, and `IS [NOT] DOCUMENT` remain enabled.
    /// Parentheses start a fresh unrestricted expression, matching PostgreSQL's
    /// rule that `(a_expr)` is itself a `b_expr` atom.
    #[derive(Debug)]
    pub struct PositionInner {
        // gram.y `position_list: b_expr IN_P b_expr`: the restricted
        // expression stops the needle before `IN`, so `IN` can only be the
        // delimiter here. The haystack is a `b_expr` too, so `NOT`, `IS`
        // and the other boolean forms need parentheses there (issue #60).
        pub needle: boxed!(BExpr),
        #[prefix(IN)]
        pub haystack: boxed!(BExpr),
    }
}

recursa::ast_node! {
    /// `POSITION(needle IN haystack)`.
    #[derive(Debug)]
    #[meta(docs = "functions-string: position")]
    pub struct PositionCall {
        #[prefix(POSITION LPAREN)]
        #[suffix(RPAREN)]
        pub inner: PositionInner,
    }
}

recursa::ast_node! {
    /// Inner of `OVERLAY(...)`: gram.y `overlay_list`, or the
    /// `func_arg_list_opt` of an ordinary call.
    #[derive(Debug)]
    pub enum OverlayInner {
        Placing(OverlayPlacing),
        Args(FunctionArgumentList),
    }
}

recursa::ast_node! {
    /// `source PLACING new FROM start [FOR len]`.
    #[derive(Debug)]
    pub struct OverlayPlacing {
        pub source: boxed!(Expr),
        #[prefix(PLACING)]
        pub new: boxed!(Expr),
        #[prefix(FROM)]
        pub start: boxed!(Expr),
        pub for_count: Option<ForCount>,
    }
}

recursa::ast_node! {
    /// `OVERLAY(source PLACING new FROM start [FOR len])` / `OVERLAY([arg, ...])`.
    #[derive(Debug)]
    #[prefix(OVERLAY LPAREN)]
    #[suffix(RPAREN)]
    #[meta(docs = "functions-string: overlay")]
    pub struct OverlayCall {
        #[pretty(indent, break_before = soft, break_after = soft)]
        pub inner: Option<OverlayInner>,
    }
}

recursa::ast_node! {
    /// Field argument of `EXTRACT(field FROM source)`: gram.y `extract_arg`,
    /// whose string arm is `Sconst` (REL_17_11 gram.y 16620). Its other arms
    /// are `IDENT` and six keywords, so `EXTRACT(abort FROM a)` is a syntax
    /// error (issue #262).
    ///
    /// Variant ordering: `StringLit` before `Ident` — string literal has a
    /// distinct first token (`'`) so order is not strictly required; listed
    /// first to match the Postgres docs ordering.
    #[derive(Debug)]
    pub enum ExtractField {
        StringLit(Sconst),
        Ident(literal::ExtractFieldWord),
    }
}

recursa::ast_node! {
    /// Inner of `EXTRACT(field FROM source)`.
    #[derive(Debug)]
    pub struct ExtractInner {
        pub field: ExtractField,
        #[prefix(FROM)]
        pub source: boxed!(Expr),
    }
}

recursa::ast_node! {
    /// `EXTRACT(field FROM source)` — Postgres-specific function syntax.
    #[derive(Debug)]
    #[meta(docs = "functions-datetime-extract")]
    pub struct ExtractCall {
        #[prefix(EXTRACT LPAREN)]
        #[suffix(RPAREN)]
        pub inner: ExtractInner,
    }
}

recursa::ast_node! {
    /// The string after `UESCAPE`. `base_yylex` (`parser.c`) reads it with
    /// `core_yylex` and asks for an `SCONST` (REL_17_11 parser.c 268-274), so
    /// each spelling of [`Sconst`] except the Unicode one is here: a plain, a
    /// continued, an escape or a dollar-quoted string. A `U&'...'` string is
    /// a `USCONST` there, and `parser.c` refuses it ("UESCAPE must be
    /// followed by a simple string literal").
    #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum UescapeString {
        Escape(literal::EscapeStringLit),
        Dollar(literal::DollarStringLit),
        Sequence(literal::StringLitSequence),
        Plain(literal::StringLit),
    }
}

impl UescapeString<'_> {
    /// The source text of the string.
    pub fn text(&self) -> &str {
        match self {
            Self::Escape(string) => string.text(),
            Self::Dollar(string) => string.text(),
            Self::Sequence(string) => string.text(),
            Self::Plain(string) => string.text(),
        }
    }
}

recursa::ast_node! {
    /// `UESCAPE 'c'` suffix that may follow a `U&'...'` literal.
    ///
    /// `base_yylex` (`parser.c`) rejects an escape whose value is not one
    /// byte, or that `check_uescapechar` refuses: a hex digit, `+`, `'`, `"`
    /// or white space (REL_17_11 parser.c 277-280; issue #55). The error is
    /// at the escape string. The value is the value of the string, so
    /// `UESCAPE E'\x21'` is `!` (`crate::ident::uescape_class`).
    #[classify(escape_char, fold = crate::ident::uescape_class)]
    #[reject(
        one_of(escape_char, "invalid"),
        code = "42601",
        message = "invalid Unicode escape character",
        cite = "REL_17_11 parser.c 278, base_yylex",
    )]
    // A classification of a `crate::tokens::UnicodeIdent` reads the escape
    // string (Recursa `#[classify(via ...)]`).
    #[classify(via = escape_char)]
    #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
    #[meta(docs = "sql-syntax-strings-uescape")]
    pub struct UescapeSuffix {
        #[prefix(UESCAPE)]
        pub escape_char: UescapeString,
    }
}

recursa::ast_node! {
    /// `U&'...'` unicode string literal with optional `UESCAPE 'c'` suffix.
    /// parser.c refuses an incorrect Unicode escape (issue #95).
    ///
    /// After the string, a `UESCAPE` is always the clause (`UNICODE_END` in
    /// `crate::tokens`).
    #[derive(Debug)]
    #[parse(prec = UNICODE_END)]
    #[validate(crate::ast::validation::unicode_string)]
    #[meta(docs = "sql-syntax-strings-uescape")]
    pub struct UnicodeStringLitWithEscape {
        pub lit: literal::UnicodeStringLit,
        pub uescape: Option<UescapeSuffix>,
    }
}

// --- SQL/JSON constructor atoms ---
//
// `JSON()`, `JSON_SCALAR()`, `JSON_SERIALIZE()`, `JSON_OBJECT()` and
// `JSON_ARRAY()` are SQL/JSON *grammar constructs*, not ordinary functions:
// Postgres declares them as `COL_NAME_KEYWORD`s with dedicated `gram.y`
// productions. Their syntax — `FORMAT JSON`, `RETURNING`, `key : value`,
// `KEY`/`VALUE`, `{WITH|WITHOUT} UNIQUE [KEYS]`, `{NULL|ABSENT} ON NULL` —
// cannot be expressed as a function-argument list, so each is modeled as a
// dedicated `Expr` atom declared before `Func`.
//
// Legacy lowercase calls (`json_object(text[])`, `json_build_array(...)`)
// are unaffected: the soft keyword classifies as a token, but `FuncCall`
// reclaims it as an identifier (the JSON keywords are soft), so a plain
// comma-separated call falls through to the ordinary `Func` atom.

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `ENCODING ‹name›` suffix of a `FORMAT JSON` clause (e.g. `ENCODING UTF8`):
    /// gram.y `json_format_clause: FORMAT_LA JSON ENCODING name`. The action
    /// compares the name with `utf8`, `utf16` and `utf32` and ignores case
    /// (`pg_strcasecmp`); it rejects each other name (REL_16_15 gram.y 16388
    /// and makefuncs.c 926, `makeJsonEncoding`; REL_17_11 gram.y 16926;
    /// issue #55).
    #[classify(name, fold = crate::ident::fold_name_caseless)]
    #[reject(
        not_in(name, "utf8", "utf16", "utf32"),
        code = "22023",
        message = "unrecognized JSON encoding",
        cite = "REL_17_11 gram.y 16926, json_format_clause",
    )]
    #[derive(Debug)]
    pub struct JsonEncoding {
        #[prefix(ENCODING)]
        pub name: crate::tokens::ColId,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `FORMAT JSON [ENCODING ‹name›]` — SQL/JSON input/output format specifier.
    #[derive(Debug)]
    #[prefix(FORMAT JSON)]
    pub struct JsonFormat {
        pub encoding: Option<JsonEncoding>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `RETURNING ‹data_type› [FORMAT JSON [ENCODING ...]]` — output type clause.
    #[derive(Debug)]
    pub struct JsonReturning {
        #[prefix(RETURNING)]
        pub ty: CastType,
        pub format: Option<JsonFormat>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `WITH` / `WITHOUT` lead-in of a `UNIQUE KEYS` constraint.
    #[derive(Debug)]
    pub enum WithOrWithout {
        #[token(WITH)]
        With,
        #[token(WITHOUT)]
        Without,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `{WITH|WITHOUT} UNIQUE [KEYS]` — duplicate-key handling for `JSON()` /
    /// `JSON_OBJECT()`.
    ///
    /// gram.y `json_key_uniqueness_constraint_opt`: "KEYS is a noise word here.
    /// To avoid shift/reduce conflicts, assign the KEYS-less productions a
    /// precedence less than IDENT (i.e., less than KEYS). This prevents reducing
    /// them when the next token is KEYS." `UNBOUNDED` (gram.y:886) is that level.
    #[derive(Debug)]
    #[parse(prec = UNBOUNDED)]
    pub struct JsonUniqueKeys {
        #[suffix(UNIQUE)]
        pub with_or_without: WithOrWithout,
        /// Whether the optional `KEYS` noise word occurred, preserved for
        /// round-trip rendering.
        #[presence(KEYS)]
        pub keys: bool,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `NULL` / `ABSENT` lead-in of an `ON NULL` clause.
    #[derive(Debug)]
    pub enum NullOrAbsent {
        #[token(NULL)]
        Null,
        #[token(ABSENT)]
        Absent,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `{NULL|ABSENT} ON NULL` — null-input handling for `JSON_OBJECT()` /
    /// `JSON_ARRAY()`.
    #[derive(Debug)]
    pub struct JsonOnNull {
        #[suffix(ON NULL)]
        pub which: NullOrAbsent,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// Inner contents of `JSON ( ‹expr› [FORMAT JSON ...] [{WITH|WITHOUT} UNIQUE [KEYS]] )`.
    #[derive(Debug)]
    pub struct JsonConstructorInner {
        pub value: boxed!(Expr),
        pub format: Option<JsonFormat>,
        pub unique: Option<JsonUniqueKeys>,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `JSON ( ‹expr› [FORMAT JSON ...] [{WITH|WITHOUT} UNIQUE [KEYS]] )`.
    #[derive(Debug)]
    #[meta(docs = "functions-json: json")]
    pub struct JsonConstructor {
        #[prefix(JSON LPAREN)]
        #[suffix(RPAREN)]
        pub inner: JsonConstructorInner,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (`merge_action()`; REL_17_11 gram.y 16042).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `MERGE_ACTION ( )`: gram.y `func_expr_common_subexpr: MERGE_ACTION '('
    /// ')'`, which takes no arguments.
    #[derive(Debug)]
    #[token(MERGE_ACTION LPAREN RPAREN)]
    #[meta(docs = "functions-merge-support: merge_action")]
    pub struct MergeActionCall;
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `JSON_SCALAR ( ‹expr› )`.
    #[derive(Debug)]
    #[meta(docs = "functions-json: json_scalar")]
    pub struct JsonScalar {
        #[prefix(JSON_SCALAR LPAREN)]
        #[suffix(RPAREN)]
        pub inner: boxed!(Expr),
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// Inner contents of `JSON_SERIALIZE ( ‹expr› [FORMAT JSON ...] [RETURNING ...] )`.
    #[derive(Debug)]
    pub struct JsonSerializeInner {
        pub value: boxed!(Expr),
        pub format: Option<JsonFormat>,
        pub returning: Option<JsonReturning>,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `JSON_SERIALIZE ( ‹expr› [FORMAT JSON ...] [RETURNING ‹type› ...] )`.
    #[derive(Debug)]
    #[meta(docs = "functions-json: json_serialize")]
    pub struct JsonSerialize {
        #[prefix(JSON_SERIALIZE LPAREN)]
        #[suffix(RPAREN)]
        pub inner: JsonSerializeInner,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// gram.y `json_name_and_value` (REL_17_11 gram.y 17006-17017): one
    /// key/value entry of `JSON_OBJECT` or `JSON_OBJECTAGG`. Its two forms
    /// take different keys: `c_expr VALUE_P json_value_expr` and `a_expr ':'
    /// json_value_expr`. So `JSON_OBJECT(DEFAULT VALUE 1)` is a syntax error
    /// (issue #59). The rule is the same in each target version from 16.
    #[derive(Debug)]
    pub enum JsonKeyValue {
        Value(JsonValueKeyValue),
        Colon(JsonColonKeyValue),
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `‹c_expr› VALUE ‹value› [FORMAT JSON ...]`.
    #[derive(Debug)]
    pub struct JsonValueKeyValue {
        pub key: boxed!(CExpr),
        #[prefix(VALUE)]
        pub value: boxed!(Expr),
        pub format: Option<JsonFormat>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `‹a_expr› : ‹value› [FORMAT JSON ...]`.
    #[derive(Debug)]
    pub struct JsonColonKeyValue {
        pub key: boxed!(Expr),
        #[prefix(COLON)]
        pub value: boxed!(Expr),
        pub format: Option<JsonFormat>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// One argument of PostgreSQL's legacy `json_object(text[])` /
    /// `json_object(text[], text[])` function form, gram.y `JSON_OBJECT '('
    /// func_arg_list ')'` (REL_17_11 gram.y 15941). `func_arg_expr` has two
    /// named-argument arms (REL_17_11 gram.y 16549), `name => value` and
    /// `name := value`.
    ///
    /// Variant ordering: `Named` first. Its `type_function_name` and arrow
    /// are the `func_arg_expr` named spelling, which `Positional` would
    /// otherwise start to read as a column reference.
    #[derive(Debug)]
    pub enum JsonObjectLegacyArg {
        Named(NamedFuncArg),
        Positional(boxed!(Expr)),
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// The argument list of the legacy `json_object(...)` function form. It
    /// takes none of the `ON NULL`, `UNIQUE` and `RETURNING` clauses, so
    /// `JSON_OBJECT(a RETURNING text)` is a syntax error (issue #59).
    #[derive(Debug)]
    pub struct JsonObjectLegacyArgs {
        #[sep(COMMA)]
        pub args: one_or_many!(JsonObjectLegacyArg),
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// gram.y `JSON_OBJECT '(' json_name_and_value_list
    /// json_object_constructor_null_clause_opt
    /// json_key_uniqueness_constraint_opt json_returning_clause_opt ')'`
    /// (REL_17_11 gram.y 15947): the key/value entries, followed by the
    /// optional `ON NULL`, `UNIQUE` and `RETURNING` clauses.
    #[derive(Debug)]
    pub struct JsonObjectArgs {
        #[sep(COMMA)]
        pub entries: one_or_many!(JsonKeyValue),
        pub on_null: Option<JsonOnNull>,
        pub unique: Option<JsonUniqueKeys>,
        pub returning: Option<JsonReturning>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `JSON_OBJECT` has distinct PostgreSQL productions for the legacy
    /// function form, for a non-empty key/value list and for the
    /// empty/returning-only form. Keeping those paths distinct prevents the
    /// expression-led entry parser from claiming the reserved `RETURNING`
    /// token as an entry key.
    ///
    /// Every version accepts the legacy form: before 16 it is an ordinary
    /// function call. So the version gates are on the other variants.
    ///
    /// The legacy and the key/value forms share an expression-led prefix of
    /// any length. The LR parser parts them at the token after the first
    /// expression, the way gram.y does.
    #[derive(Debug)]
    #[meta(docs = "functions-json: json_object")]
    pub enum JsonObject {
        Legacy(#[prefix(JSON_OBJECT LPAREN)] #[suffix(RPAREN)] JsonObjectLegacyArgs),
        #[config(since = pg16)]
        Entries(#[prefix(JSON_OBJECT LPAREN)] #[suffix(RPAREN)] JsonObjectArgs),
        #[config(since = pg16)]
        Returning(#[prefix(JSON_OBJECT LPAREN)] #[suffix(RPAREN)] JsonReturning),
        #[config(since = pg16)]
        #[token(JSON_OBJECT LPAREN RPAREN)]
        Empty,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// One `‹expr› [FORMAT JSON ...]` element of a `JSON_ARRAY` element list.
    #[derive(Debug)]
    pub struct JsonArrayElement {
        pub value: boxed!(Expr),
        pub format: Option<JsonFormat>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// The value part of `JSON_ARRAY`: a subquery or a non-empty element list.
    ///
    /// Both variants are non-nullable (a subquery leads with a query keyword,
    /// `Seq1` requires ≥1 element), so the enum is dispatchable. The empty
    /// `JSON_ARRAY()` / returning-only forms are handled by wrapping this in
    /// `Option` at `JsonArrayArgs::body`.
    ///
    /// Variant ordering: `Query` (leads with `SELECT`/`WITH`/`VALUES`/`TABLE`/`(`)
    /// before `Elements` so a subquery is not mis-parsed as a single element.
    /// gram.y `json_array_constructor`'s three argument forms.
    ///
    /// Variant ordering: `Query` starts with a query keyword or `(`,
    /// `Elements` with an expression, `Empty` with `RETURNING` or nothing.
    #[derive(Debug)]
    pub enum JsonArrayArgs {
        Query(JsonArrayQueryArgs),
        Elements(JsonArrayElementsArgs),
        Empty(JsonArrayEmptyArgs),
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `select_no_parens json_format_clause_opt json_returning_clause_opt`: the
    /// query form has no `ON NULL` clause, so the query ends where its own
    /// syntax ends. `FORMAT` is also a table alias in the query's FROM list,
    /// and `base_yylex` tells the two apart: before `JSON` it is `FORMAT_LA`,
    /// which is no alias.
    #[derive(Debug)]
    pub struct JsonArrayQueryArgs {
        pub query: boxed!(Subquery),
        pub format: Option<JsonFormat>,
        pub returning: Option<JsonReturning>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `json_value_expr_list json_array_constructor_null_clause_opt
    /// json_returning_clause_opt`.
    #[derive(Debug)]
    pub struct JsonArrayElementsArgs {
        #[sep(COMMA)]
        pub elements: one_or_many!(JsonArrayElement),
        pub on_null: Option<JsonOnNull>,
        pub returning: Option<JsonReturning>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `json_returning_clause_opt` alone.
    #[derive(Debug)]
    pub struct JsonArrayEmptyArgs {
        pub returning: Option<JsonReturning>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `JSON_ARRAY ( ... )` — element-list or query form.
    #[derive(Debug)]
    #[meta(docs = "functions-json: json_array")]
    pub struct JsonArray {
        #[prefix(JSON_ARRAY LPAREN)]
        #[suffix(RPAREN)]
        pub args: JsonArrayArgs,
    }
}

// --- SQL/JSON query function atoms ---
//
// `JSON_EXISTS()`, `JSON_VALUE()` and `JSON_QUERY()` test/extract values from
// a JSON context item using a jsonpath. Like the constructors they are
// grammar constructs with `PASSING`, `RETURNING`, wrapper/quotes and
// `ON EMPTY`/`ON ERROR` behavior clauses that no function-argument list can
// express. Modeled as dedicated atoms before `Func`.

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// One `‹value› [FORMAT JSON] AS ‹name›` binding of a `PASSING` clause:
    /// gram.y `json_argument: json_value_expr AS ColLabel`.
    #[derive(Debug)]
    pub struct JsonPassingArg {
        pub value: boxed!(Expr),
        pub format: Option<JsonFormat>,
        #[prefix(AS)]
        pub name: literal::AliasName,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `PASSING ‹value› AS ‹name› [, ...]` — jsonpath variable bindings.
    #[derive(Debug)]
    #[prefix(PASSING)]
    pub struct JsonPassing {
        #[sep(COMMA)]
        pub args: one_or_many!(JsonPassingArg),
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `DEFAULT ‹expr›` — the default-value form of an `ON EMPTY`/`ON ERROR` behavior.
    #[derive(Debug)]
    pub struct JsonDefault {
        #[prefix(DEFAULT)]
        pub value: boxed!(Expr),
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// The behavior of an `ON EMPTY` / `ON ERROR` clause — the union of every
    /// query function's accepted behaviors (`JSON_EXISTS` uses the boolean
    /// forms, `JSON_VALUE`/`JSON_QUERY` the rest). Parsed permissively; which
    /// behaviors are valid for which function is Postgres's concern.
    ///
    /// Variant ordering: the two-keyword `EMPTY ARRAY`/`EMPTY OBJECT` forms
    /// before bare `Empty` so longest-match-wins picks them.
    #[derive(Debug)]
    pub enum JsonBehavior {
        #[token(EMPTY ARRAY)]
        EmptyArray,
        #[token(EMPTY OBJECT)]
        EmptyObject,
        #[token(EMPTY)]
        Empty,
        #[token(ERROR)]
        Error,
        #[token(NULL)]
        Null,
        #[token(TRUE)]
        True,
        #[token(FALSE)]
        False,
        #[token(UNKNOWN)]
        Unknown,
        Default(JsonDefault),
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `‹behavior› ON EMPTY`.
    #[derive(Debug)]
    pub struct JsonOnEmpty {
        #[suffix(ON EMPTY)]
        pub behavior: JsonBehavior,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `‹behavior› ON ERROR`: gram.y `json_on_error_clause_opt` (REL_17_11
    /// gram.y 16896), which `JSON_EXISTS` and `JSON_TABLE` take. They take no
    /// `ON EMPTY` (issue #59).
    #[derive(Debug)]
    pub struct JsonOnError {
        #[suffix(ON ERROR)]
        pub behavior: JsonBehavior,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// gram.y `json_behavior_clause_opt` (REL_17_11 gram.y 16885-16894):
    /// `json_behavior ON EMPTY`, `json_behavior ON ERROR`, or the two in
    /// this order. So a second `ON EMPTY`, or `ON EMPTY` after `ON ERROR`, is
    /// a syntax error (issue #59).
    #[derive(Debug)]
    pub enum JsonBehaviorClause {
        Empty(JsonOnEmptyClause),
        Error(JsonOnError),
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `‹behavior› ON EMPTY [‹behavior› ON ERROR]`.
    #[derive(Debug)]
    pub struct JsonOnEmptyClause {
        pub on_empty: JsonOnEmpty,
        pub on_error: Option<JsonOnError>,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `CONDITIONAL` / `UNCONDITIONAL` modifier of a `WITH ... WRAPPER` clause.
    #[derive(Debug)]
    pub enum WrapperBehavior {
        #[token(CONDITIONAL)]
        Conditional,
        #[token(UNCONDITIONAL)]
        Unconditional,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `WITH [CONDITIONAL|UNCONDITIONAL] [ARRAY] WRAPPER` or `WITHOUT [ARRAY]
    /// WRAPPER` — the `JSON_QUERY` array-wrapper clause, gram.y
    /// `json_wrapper_behavior` (REL_17_11 gram.y 16854-16864). `CONDITIONAL`
    /// and `UNCONDITIONAL` follow `WITH` only.
    #[derive(Debug)]
    pub enum JsonWrapper {
        With(#[prefix(WITH)] JsonWrapperWith),
        Without(#[prefix(WITHOUT)] JsonWrapperArray),
    }
}

// Added in 17: see `JsonWrapper`.
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `[CONDITIONAL|UNCONDITIONAL] [ARRAY] WRAPPER` after `WITH`.
    #[derive(Debug)]
    pub struct JsonWrapperWith {
        pub behavior: Option<WrapperBehavior>,
        pub array: JsonWrapperArray,
    }
}

// Added in 17: see `JsonWrapper`.
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `[ARRAY] WRAPPER`.
    #[derive(Debug)]
    pub struct JsonWrapperArray {
        #[suffix(WRAPPER)]
        #[presence(ARRAY)]
        pub array: bool,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `ON SCALAR STRING` suffix of a `JSON_QUERY` quotes clause.
    #[derive(Debug)]
    pub enum JsonQuotesOnScalar {
        #[token(ON SCALAR STRING)]
        Value,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `KEEP` / `OMIT` lead-in of a `JSON_QUERY` quotes clause.
    #[derive(Debug)]
    pub enum KeepOrOmit {
        #[token(KEEP)]
        Keep,
        #[token(OMIT)]
        Omit,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `{KEEP|OMIT} QUOTES [ON SCALAR STRING]` — the `JSON_QUERY` quotes clause.
    #[derive(Debug)]
    pub struct JsonQuotes {
        pub keep_or_omit: KeepOrOmit,
        pub quotes: JsonQuotesKeyword,
        pub on_scalar: Option<JsonQuotesOnScalar>,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// Required `QUOTES` keyword in a `JSON_QUERY` quotes clause.
    #[derive(Debug)]
    pub enum JsonQuotesKeyword {
        #[token(QUOTES)]
        Value,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// Inner contents of `JSON_EXISTS ( ‹context› , ‹path› [PASSING ...] [‹behavior› ON ERROR] )`.
    #[derive(Debug)]
    pub struct JsonExistsInner {
        pub context: boxed!(Expr),
        pub context_format: Option<JsonFormat>,
        #[prefix(COMMA)]
        pub path: boxed!(Expr),
        pub passing: Option<JsonPassing>,
        pub on_error: Option<JsonOnError>,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `JSON_EXISTS ( ... )` — tests whether a jsonpath matches.
    #[derive(Debug)]
    #[meta(docs = "functions-json: json_exists")]
    pub struct JsonExists {
        #[prefix(JSON_EXISTS LPAREN)]
        #[suffix(RPAREN)]
        pub inner: JsonExistsInner,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// Inner contents of `JSON_VALUE`.
    #[derive(Debug)]
    pub struct JsonValueInner {
        pub context: boxed!(Expr),
        pub context_format: Option<JsonFormat>,
        #[prefix(COMMA)]
        pub path: boxed!(Expr),
        pub passing: Option<JsonPassing>,
        pub returning: Option<JsonReturning>,
        /// gram.y `json_behavior_clause_opt`.
        pub on_behavior: Option<JsonBehaviorClause>,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `JSON_VALUE ( ... )` — extracts a scalar SQL value via a jsonpath.
    #[derive(Debug)]
    #[meta(docs = "functions-json: json_value")]
    pub struct JsonValue {
        #[prefix(JSON_VALUE LPAREN)]
        #[suffix(RPAREN)]
        pub inner: JsonValueInner,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// Inner contents of `JSON_QUERY`.
    #[derive(Debug)]
    pub struct JsonQueryInner {
        pub context: boxed!(Expr),
        pub context_format: Option<JsonFormat>,
        #[prefix(COMMA)]
        pub path: boxed!(Expr),
        pub passing: Option<JsonPassing>,
        pub returning: Option<JsonReturning>,
        pub wrapper: Option<JsonWrapper>,
        pub quotes: Option<JsonQuotes>,
        /// gram.y `json_behavior_clause_opt`.
        pub on_behavior: Option<JsonBehaviorClause>,
    }
}

// Added in 17: research, PostgreSQL 17, "Queries and expressions"
// (REL_17_11 gram.y 16014-16107, `func_expr_common_subexpr`).
#[cfg(feature = "since-pg17")]
recursa::ast_node! {
    /// `JSON_QUERY ( ... )` — extracts a JSON value via a jsonpath.
    #[derive(Debug)]
    #[meta(docs = "functions-json: json_query")]
    pub struct JsonQuery {
        #[prefix(JSON_QUERY LPAREN)]
        #[suffix(RPAREN)]
        pub inner: JsonQueryInner,
    }
}

// --- SQL/JSON aggregate atoms ---
//
// `JSON_OBJECTAGG()` and `JSON_ARRAYAGG()` aggregate rows into a JSON object
// or array. They are grammar constructs (the object form takes a `key :
// value` entry, the array form an `ORDER BY`) and, being aggregates, accept
// the ordinary `FILTER (WHERE ...)` and `OVER (...)` suffixes.

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// Inner contents of `JSON_OBJECTAGG`.
    #[derive(Debug)]
    pub struct JsonObjectAggInner {
        pub entry: JsonKeyValue,
        pub on_null: Option<JsonOnNull>,
        pub unique: Option<JsonUniqueKeys>,
        pub returning: Option<JsonReturning>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `JSON_OBJECTAGG ( ‹key› {: | VALUE} ‹value› ... ) [FILTER (...)] [OVER (...)]`.
    #[derive(Debug)]
    #[meta(docs = "functions-aggregate: json_objectagg")]
    pub struct JsonObjectAgg {
        #[prefix(JSON_OBJECTAGG LPAREN)]
        #[suffix(RPAREN)]
        pub inner: JsonObjectAggInner,
        pub filter: Option<FilterClause>,
        pub window: Option<boxed!(WindowSpec)>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// Inner contents of `JSON_ARRAYAGG`.
    #[derive(Debug)]
    pub struct JsonArrayAggInner {
        pub value: boxed!(Expr),
        pub format: Option<JsonFormat>,
        pub order_by: Option<boxed!(crate::ast::dml::select::OrderByClause)>,
        pub on_null: Option<JsonOnNull>,
        pub returning: Option<JsonReturning>,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// `JSON_ARRAYAGG ( ‹value› [ORDER BY ...] ... ) [FILTER (...)] [OVER (...)]`.
    #[derive(Debug)]
    #[meta(docs = "functions-aggregate: json_arrayagg")]
    pub struct JsonArrayAgg {
        #[prefix(JSON_ARRAYAGG LPAREN)]
        #[suffix(RPAREN)]
        pub inner: JsonArrayAggInner,
        pub filter: Option<FilterClause>,
        pub window: Option<boxed!(WindowSpec)>,
    }
}

// Added in 16: see `JsonObjectAgg` and `JsonArrayAgg`.
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// gram.y `json_aggregate_func`: `JSON_OBJECTAGG` or `JSON_ARRAYAGG` with
    /// no `FILTER` and no `OVER`. With `func_expr_common_subexpr` and the
    /// `func_application`, it makes up gram.y `func_expr_windowless`.
    /// PostgreSQL refuses an aggregate in each place that takes one, but only
    /// after the parse.
    #[derive(Debug)]
    pub enum JsonAggregateFunc {
        ObjectAgg(#[prefix(JSON_OBJECTAGG LPAREN)] #[suffix(RPAREN)] JsonObjectAggInner),
        ArrayAgg(#[prefix(JSON_ARRAYAGG LPAREN)] #[suffix(RPAREN)] JsonArrayAggInner),
    }
}

// --- `IS JSON` predicate ---

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// The JSON item type tested by an `IS JSON` predicate.
    #[derive(Debug)]
    pub enum JsonTypeKind {
        #[token(VALUE)]
        Value,
        #[token(SCALAR)]
        Scalar,
        #[token(ARRAY)]
        Array,
        #[token(OBJECT)]
        Object,
    }
}

// Added in 16: research, PostgreSQL 16, "Queries and expressions"
// (REL_16_15 gram.y `json_value_expr`, `json_output_clause_opt` and the
// `JSON_OBJECT`/`JSON_ARRAY` constructors; REL_15_19 gram.y has no SQL/JSON).
#[cfg(feature = "since-pg16")]
recursa::ast_node! {
    /// The tail of an `IS JSON` predicate: `[NOT] JSON [{VALUE|SCALAR|ARRAY|OBJECT}]
    /// [{WITH|WITHOUT} UNIQUE [KEYS]]`.
    ///
    /// gram.y `json_predicate_type_constraint: JSON %prec UNBOUNDED` and
    /// `json_key_uniqueness_constraint_opt: /* EMPTY */ %prec UNBOUNDED`: the
    /// tail-less productions sit below the `IDENT` level that carries `VALUE`,
    /// `SCALAR`, `OBJECT`, `WITH`, `WITHOUT` and `KEYS`, so the parser shifts the
    /// tail rather than ending the predicate.
    #[derive(Debug)]
    #[parse(prec = UNBOUNDED)]
    #[meta(docs = "functions-json: IS JSON")]
    pub struct IsJsonTail {
        #[suffix(JSON)]
        #[presence(NOT)]
        pub not: bool,
        pub type_kind: Option<JsonTypeKind>,
        pub unique: Option<JsonUniqueKeys>,
    }
}

recursa::ast_node! {
    /// `SYMMETRIC | ASYMMETRIC` after `BETWEEN`.
    ///
    /// gram.y has four rules: `BETWEEN opt_asymmetric` and `NOT_LA BETWEEN
    /// opt_asymmetric` (gram.y:15076, 15084), where `ASYMMETRIC` is a noise
    /// word (gram.y:16827), and `BETWEEN SYMMETRIC` and `NOT_LA BETWEEN
    /// SYMMETRIC` (gram.y:15092, 15100). `SYMMETRIC` changes the meaning:
    /// PostgreSQL tests the two bounds in either order.
    #[derive(Debug)]
    pub enum BetweenModifier {
        #[token(SYMMETRIC)]
        Symmetric,
        #[token(ASYMMETRIC)]
        Asymmetric,
    }
}

recursa::ast_node! {
    /// The low bound of a `BETWEEN`, with the modifier that precedes it:
    /// `[SYMMETRIC | ASYMMETRIC] b_expr`.
    ///
    /// Both words are reserved, so neither starts a `b_expr`: before this
    /// node existed `SYMMETRIC '1997-01-01'` read as a typed literal of a
    /// type named `symmetric`.
    #[derive(Debug)]
    pub struct BetweenLow {
        pub modifier: Option<BetweenModifier>,
        pub low: boxed!(BExpr),
    }
}

// --- The expression enum ---
//
// `Expr` is an ordinary left-recursive enum, as gram.y's `a_expr` is an
// ordinary left-recursive nonterminal. Every operator token attaches to the
// operand field it precedes or follows, and the shape of a variant is the
// shape of the gram.y production it mirrors.
//
// Operator conflicts are decided by one model: the `precedence { ... }` block
// in `crate::tokens`, which mirrors `gram.y:829-908` level for level. A rule
// takes the level of its last terminal that has one; a
// `#[parse(prec = NAME)]` on the variant overrides that, exactly as bison
// reads `%prec`.
//
// The overrides below are the ones gram.y needs, for the reason gram.y states
// at gram.y:14774-14778: a production with more than one terminal takes the
// level of its *last* terminal, which is almost never the one you want. Every
// override cites its gram.y line.
//
// gram.y also writes `%prec Op` on `a_expr qual_Op a_expr` (gram.y:14844) and
// on `b_expr qual_Op b_expr` (gram.y:15322) because `qual_Op` is a
// nonterminal, so those rules hold no terminal of their own. pgtk-sql spells
// each operator as its own token, so an infix operator variant already ends
// in a terminal at gram.y's `Op` level and needs no override; the prefix
// forms carry one anyway, because gram.y annotates `qual_Op a_expr`
// (gram.y:14846) and the annotation is where a reader looks for it. The
// variants that genuinely have no terminal -- the `QuantifiedComparison*`
// family and `NotInExpr`, whose operators live in a suffix Node -- carry the
// override because nothing else can give them a level.

recursa::ast_node! {
    /// SQL expression: gram.y's `a_expr`, with `c_expr`'s atoms inlined as
    /// variants. Its operator conflicts are decided by the declared precedence
    /// of `crate::tokens`.
    #[derive(Debug)]
    // An expression opens no group of its own, so the breaks before `AND` and
    // `OR` belong to the clause that holds the condition: a `WHERE` too wide for
    // one line puts each `AND` on its own line, one level in. Each Node inside an
    // expression, such as a function call, still has its own group.
    #[pretty(group = none)]
    #[refused(
        syntax(boxed!(OtherRow), #[prefix(OVERLAPS)] boxed!(RowPair)),
        code = "42601",
        message = "wrong number of parameters on left side of OVERLAPS expression",
        cite = "gram.y REL_17_11 15002, a_expr: row OVERLAPS row",
        at = 0,
    )]
    #[refused(
        syntax(boxed!(OtherRow), #[prefix(OVERLAPS)] boxed!(OtherRow)),
        code = "42601",
        message = "wrong number of parameters on left side of OVERLAPS expression",
        cite = "gram.y REL_17_11 15002, a_expr: row OVERLAPS row",
        at = 0,
    )]
    #[refused(
        syntax(boxed!(RowPair), #[prefix(OVERLAPS)] boxed!(OtherRow)),
        code = "42601",
        message = "wrong number of parameters on right side of OVERLAPS expression",
        cite = "gram.y REL_17_11 15007, a_expr: row OVERLAPS row",
        at = 1,
    )]
    #[meta(description = "A value, or an operation that computes one.", docs = "sql-expressions")]
    pub enum Expr {
        // --- Prefix ---
        /// gram.y:14853 `NOT a_expr` and gram.y:14855 `NOT_LA a_expr %prec NOT`:
        /// the `NOT_LA` twin sits at `BETWEEN`'s level as a token, so the override
        /// is what keeps both spellings at `NOT`'s own level.
        #[parse(prec = NOT)]
        Not(#[prefix(NOT)] boxed!(Self)),
        /// gram.y:14817 `'-' a_expr %prec UMINUS`.
        #[parse(prec = UMINUS)]
        Neg(#[prefix(MINUS)] boxed!(Self)),
        /// Unary plus: `+expr` — identity operator on numeric types.
        /// gram.y:14815 `'+' a_expr %prec UMINUS`.
        #[parse(prec = UMINUS)]
        Pos(#[prefix(PLUS)] boxed!(Self)),
        /// Unary geometric "center point": `@@ expr`. Postgres uses `@@` as
        /// a prefix operator on box / polygon / etc. (in addition to the
        /// text-search infix form).
        #[parse(prec = Op)]
        GeomCenter(#[prefix(ATAT)] boxed!(Self)),
        /// Bitwise NOT: `~ expr` (e.g. inet / bit / int bitwise complement).
        /// Must come before any infix `~` variant so the prefix form wins when
        /// `~` appears at the start of an operand.
        #[parse(prec = Op)]
        BitNot(#[prefix(TILDE)] boxed!(Self)),
        /// Geometric path/lseg length: `@-@ expr`. Must come before `Abs` (`@`)
        /// since `@-@` is longer.
        #[parse(prec = Op)]
        PathLength(#[prefix(ATMINUSAT)] boxed!(Self)),
        /// User-defined prefix: `@#@ expr` (e.g. factorial).
        #[parse(prec = Op)]
        AtHashAtPrefix(#[prefix(ATHASHAT)] boxed!(Self)),
        /// Geometric point-count: `# path` — number of points in a path.
        #[parse(prec = Op)]
        PointCount(#[prefix(POUND)] boxed!(Self)),
        /// Absolute value: `@ expr` (Postgres unary `@` operator).
        #[parse(prec = Op)]
        Abs(#[prefix(ATSIGN)] boxed!(Self)),
        /// User-defined prefix: `!=- expr`.
        #[parse(prec = Op)]
        BangEqMinusPrefix(#[prefix(BANGEQMINUS)] boxed!(Self)),
        /// Square root: `|/ expr` (Postgres unary `|/` operator).
        #[parse(prec = Op)]
        Sqrt(#[prefix(PIPESLASH)] boxed!(Self)),
        /// Cube root: `||/ expr` (Postgres unary `||/` operator).
        #[parse(prec = Op)]
        Cbrt(#[prefix(PIPEPIPESLASH)] boxed!(Self)),

        /// Catch-all prefix: any user-defined prefix operator not matched by a
        /// specific token. Declared LAST among prefixes.
        ///
        /// gram.y:14846 `qual_Op a_expr %prec Op` (gram.y:889
        /// `%left Op OPERATOR`): the operand extends over the operators above
        /// `Op` (`@# a + b` is `@# (a + b)`) and stops at `Op` and below
        /// (`@# a = b` is `(@# a) = b`, `@# a @# b` is `(@# a) @# b`).
        /// `CustomOp` is the content token gram.y calls `qual_Op`, and like
        /// gram.y's nonterminal it gives the rule no level of its own, so the
        /// override is what carries `Op` here.
        #[parse(prec = Op)]
        CustomPrefix(
            literal::CustomOp,
            #[pretty(break_before = soft)] boxed!(Self),
        ),
        /// Any other operator as a prefix: gram.y:14846 `qual_Op a_expr %prec
        /// Op`.
        #[parse(prec = Op)]
        OperatorPrefix(
            PrefixOperator,
            #[pretty(break_before = soft)] boxed!(Self),
        ),
        /// `OPERATOR(schema.op) expr`: gram.y:14846 `qual_Op a_expr %prec Op`
        /// with `qual_Op`'s second alternative. The level is `Op` whatever
        /// operator the parentheses name: `OPERATOR(pg_catalog.-) a * b` is
        /// `OPERATOR(pg_catalog.-) (a * b)`.
        #[parse(prec = Op)]
        DecoratedPrefix(
            boxed!(DecoratedOperator),
            #[pretty(break_before = soft)] boxed!(Self),
        ),

        // --- Postfix ---
        /// Postgres-style cast: `expr::type`
        Cast(boxed!(Self), #[prefix(COLONCOLON)] boxed!(CastType)),
        /// gram.y:14783 `a_expr COLLATE any_name`: the collation may be
        /// schema-qualified (`x COLLATE pg_catalog."C"`). `any_name` is `ColId
        /// attrs`, which is `QualifiedName`. It binds tighter than comparisons
        /// and looser than the `::` cast.
        Collate(boxed!(Self), #[prefix(COLLATE)] crate::ast::shared::names::AnyName),
        /// `lhs operator {ANY|SOME|ALL} (expr-or-query)`: gram.y `a_expr
        /// subquery_Op sub_type '(' a_expr ')' %prec Op` and its
        /// `select_with_parens` twin. gram.y decides the shift before the
        /// gram.y gives every such production one level, `%prec Op`, and so
        /// does pgtk-sql: the six variants differ only in which operator family
        /// their suffix holds, which is an AST commitment, not a precedence
        /// one.
        ///
        /// PostgreSQL does not admit the quantified right-hand side as a
        /// standalone expression. Keeping the operator and quantifier in one
        /// suffix also makes `f(ALL(x))` unambiguously the function
        /// application's ALL-qualified argument production.
        #[parse(prec = Op)]
        QuantifiedComparisonCmp(boxed!(Self), QuantifiedComparisonCmpSuffix),
        /// `subquery_Op`'s `LIKE` family.
        #[parse(prec = Op)]
        QuantifiedComparisonLike(boxed!(Self), QuantifiedComparisonLikeSuffix),
        /// `subquery_Op`'s generic operator spellings.
        #[parse(prec = Op)]
        QuantifiedComparisonOp(boxed!(Self), boxed!(QuantifiedComparisonOpSuffix)),
        /// `subquery_Op`'s `+` and `-` and the operator spellings beside them.
        #[parse(prec = Op)]
        QuantifiedComparisonAdd(boxed!(Self), QuantifiedComparisonAddSuffix),
        /// `subquery_Op`'s `*`, `/` and `%`.
        #[parse(prec = Op)]
        QuantifiedComparisonMul(boxed!(Self), QuantifiedComparisonMulSuffix),
        /// `subquery_Op`'s `^`.
        #[parse(prec = Op)]
        QuantifiedComparisonPow(boxed!(Self), QuantifiedComparisonPowSuffix),
        // The `IS` family sits one level below the comparison operators,
        // gram.y:835 `%nonassoc IS ISNULL NOTNULL` (`a = b IS NULL` is
        // `(a = b) IS NULL`). Every `IS` form whose rule ends in `IS` takes
        // that level from the token; the two `DISTINCT FROM` forms end in
        // `FROM` and carry `%prec IS` as gram.y does.
        /// `expr IS NOT DISTINCT FROM expr`. Declared before `IsDistinctFrom` so
        /// the longer `NOT` prefix wins disambiguation.
        /// gram.y:15072 `a_expr IS NOT DISTINCT FROM a_expr %prec IS`: the rule
        /// ends in `FROM`, which has no level of its own.
        #[parse(prec = IS)]
        IsNotDistinctFrom(
            boxed!(Self),
            #[prefix(IS NOT DISTINCT FROM)] boxed!(Self),
        ),
        /// `expr IS DISTINCT FROM expr`.
        /// gram.y:15068 `a_expr IS DISTINCT FROM a_expr %prec IS`.
        #[parse(prec = IS)]
        IsDistinctFrom(boxed!(Self), #[prefix(IS DISTINCT FROM)] boxed!(Self)),
        /// `expr IS [NOT] JSON [{VALUE|SCALAR|ARRAY|OBJECT}] [{WITH|WITHOUT}
        /// UNIQUE [KEYS]]` — the SQL/JSON type predicate. Declared before
        /// `BoolTest` (both lead with `IS`); `BoolTest` rejects `JSON` as a
        /// `BoolTestKind`, so order is not load-bearing, only tidy.
        // Added in 16: research, PostgreSQL 16, "Queries and expressions"
        // (REL_16_15 gram.y `a_expr IS json_predicate_type_constraint`).
        #[config(since = pg16)]
        IsJson(boxed!(Self), #[prefix(IS)] IsJsonTail),
        /// `expr IS [NOT] [NFC|NFD|NFKC|NFKD] NORMALIZED` — the Unicode
        /// normalisation predicate (gram.y rules 15198/15205/15212/15220).
        /// Declared before `BoolTest` (both lead with `IS`); `BoolTest` rejects
        /// `NORMALIZED`/`NFx` as a `BoolTestKind`, so order is not load-bearing.
        IsNormalized(boxed!(Self), #[prefix(IS)] IsNormalizedTail),
        /// `expr IS [NOT] DOCUMENT` — the XML document predicate.
        IsDocument(boxed!(Self), #[prefix(IS)] IsDocumentTail),
        /// Boolean test: `expr IS [NOT] TRUE/FALSE/UNKNOWN/NULL`
        BoolTest(boxed!(Self), #[prefix(IS)] BoolTestKind),
        /// Postgres `expr NOTNULL` postfix null test (synonym for `IS NOT NULL`).
        Notnull(#[suffix(NOTNULL)] boxed!(Self)),
        /// Postgres `expr ISNULL` postfix null test (synonym for `IS NULL`).
        Isnull(#[suffix(ISNULL)] boxed!(Self)),
        /// `expr AT LOCAL` — convert to session timezone. Listed before
        /// `AtTimeZone` so `AT LOCAL` wins (distinct second token `LOCAL` vs `TIME`).
        /// gram.y:14799 `a_expr AT LOCAL %prec AT`.
        #[parse(prec = AT)]
        // Added in 17: research, PostgreSQL 17, "Queries and expressions"
        // (REL_17_11 gram.y 14798).
        #[config(since = pg17)]
        AtLocal(#[suffix(AT LOCAL)] boxed!(Self)),
        /// `expr AT TIME ZONE zone_expr` — convert to specified timezone.
        /// gram.y:14792 `a_expr AT TIME ZONE a_expr %prec AT`.
        #[parse(prec = AT)]
        AtTimeZone(boxed!(Self), #[prefix(AT TIME ZONE)] boxed!(Self)),
        /// NOT IN list: `expr NOT IN (val, ...)`
        /// gram.y:15129 `a_expr NOT_LA IN_P in_expr %prec NOT_LA`: the suffix is
        /// its own Node, so the rule has no terminal to take a level from.
        #[parse(prec = NOT_LA)]
        NotInExpr(boxed!(Self), NotInSuffix),
        // The LIKE family shares one level with `BETWEEN` and `IN`, gram.y:837
        // `%nonassoc BETWEEN IN_P LIKE ILIKE SIMILAR NOT_LA`, one step above
        // the comparison operators: `a = b LIKE c` is `a = (b LIKE c)`. The
        // level is non-associative, so a LIKE never nests in a LIKE's pattern
        // and an `ESCAPE` belongs to the LIKE it follows.
        //
        // gram.y writes each `ESCAPE` form as its own production,
        // `a_expr LIKE a_expr ESCAPE a_expr %prec LIKE` (gram.y:14863), and so
        // does pgtk-sql. `%nonassoc ESCAPE` one level above `LIKE` (gram.y:838)
        // makes the parser shift the clause rather than end the expression. The
        // override then puts the whole rule at `LIKE`'s level, so the escape
        // operand takes every operator above `ESCAPE` (`'$'::bytea`,
        // `'$' || 'x'`), and a `LIKE`, `IN` or `BETWEEN` after it is an error.
        // An optional clause in one variant can't do that: Recursa gives it a
        // rule of its own, at the level of `ESCAPE` (issue #259).
        /// `expr NOT ILIKE pattern`. Declared before `NotLike` so the longer
        /// `NOT ILIKE` is tried first (matters only if any rule shares a prefix;
        /// here `NOT ILIKE` vs `NOT LIKE` differ on the second token).
        /// gram.y:14900 `a_expr NOT_LA ILIKE a_expr %prec NOT_LA` and gram.y:14905
        /// with `ESCAPE`.
        #[parse(prec = NOT_LA)]
        NotIlike(boxed!(Self), #[prefix(NOT ILIKE)] boxed!(Self)),
        /// `expr NOT ILIKE pattern ESCAPE char`.
        #[parse(prec = NOT_LA)]
        NotIlikeEscape(
            boxed!(Self),
            #[prefix(NOT ILIKE)] boxed!(Self),
            #[prefix(ESCAPE)] boxed!(Self),
        ),
        /// `expr NOT SIMILAR TO pattern`. Declared before `NotLike` so the longer
        /// `NOT SIMILAR TO` form wins longest-match-wins disambiguation.
        /// gram.y:14933 `a_expr NOT_LA SIMILAR TO a_expr %prec NOT_LA` and
        /// gram.y:14942 with `ESCAPE`: the rule ends in `TO`, which has no level.
        #[parse(prec = NOT_LA)]
        NotSimilarTo(boxed!(Self), #[prefix(NOT SIMILAR TO)] boxed!(Self)),
        /// `expr NOT SIMILAR TO pattern ESCAPE char`.
        #[parse(prec = NOT_LA)]
        NotSimilarToEscape(
            boxed!(Self),
            #[prefix(NOT SIMILAR TO)] boxed!(Self),
            #[prefix(ESCAPE)] boxed!(Self),
        ),
        /// `expr NOT LIKE pattern`. Must come before the `Not` prefix atom so
        /// longest-match-wins prefers the postfix form.
        /// gram.y:14872 `a_expr NOT_LA LIKE a_expr %prec NOT_LA` and gram.y:14877
        /// with `ESCAPE`.
        #[parse(prec = NOT_LA)]
        NotLike(boxed!(Self), #[prefix(NOT LIKE)] boxed!(Self)),
        /// `expr NOT LIKE pattern ESCAPE char`.
        #[parse(prec = NOT_LA)]
        NotLikeEscape(
            boxed!(Self),
            #[prefix(NOT LIKE)] boxed!(Self),
            #[prefix(ESCAPE)] boxed!(Self),
        ),
        /// `expr SIMILAR TO pattern` — SQL standard similar-to pattern match.
        /// gram.y:14915 `a_expr SIMILAR TO a_expr %prec SIMILAR` and gram.y:14924
        /// with `ESCAPE`: the rule ends in `TO`, which has no level.
        #[parse(prec = SIMILAR)]
        SimilarTo(boxed!(Self), #[prefix(SIMILAR TO)] boxed!(Self)),
        /// `expr SIMILAR TO pattern ESCAPE char`.
        #[parse(prec = SIMILAR)]
        SimilarToEscape(
            boxed!(Self),
            #[prefix(SIMILAR TO)] boxed!(Self),
            #[prefix(ESCAPE)] boxed!(Self),
        ),
        /// `expr ILIKE pattern`
        /// gram.y:14891 `a_expr ILIKE a_expr ESCAPE a_expr %prec ILIKE`.
        #[parse(prec = ILIKE)]
        Ilike(boxed!(Self), #[prefix(ILIKE)] boxed!(Self)),
        /// `expr ILIKE pattern ESCAPE char`.
        #[parse(prec = ILIKE)]
        IlikeEscape(
            boxed!(Self),
            #[prefix(ILIKE)] boxed!(Self),
            #[prefix(ESCAPE)] boxed!(Self),
        ),
        /// `expr LIKE pattern`
        /// gram.y:14863 `a_expr LIKE a_expr ESCAPE a_expr %prec LIKE`.
        #[parse(prec = LIKE)]
        Like(boxed!(Self), #[prefix(LIKE)] boxed!(Self)),
        /// `expr LIKE pattern ESCAPE char`.
        #[parse(prec = LIKE)]
        LikeEscape(
            boxed!(Self),
            #[prefix(LIKE)] boxed!(Self),
            #[prefix(ESCAPE)] boxed!(Self),
        ),
        // --- Locale-aware text comparison operators (4-char before 3-char) ---
        /// `expr ~<=~ expr` — locale-aware less-or-equal.
        TildeLeqTilde(boxed!(Self), #[prefix(TILDELEQTILDE)] boxed!(Self)),
        /// `expr ~>=~ expr` — locale-aware greater-or-equal.
        TildeGeqTilde(boxed!(Self), #[prefix(TILDEGEQTILDE)] boxed!(Self)),
        /// `expr ~<~ expr` — locale-aware less-than.
        TildeLtTilde(boxed!(Self), #[prefix(TILDELTTILDE)] boxed!(Self)),
        /// `expr ~>~ expr` — locale-aware greater-than.
        TildeGtTilde(boxed!(Self), #[prefix(TILDEGTTILDE)] boxed!(Self)),
        /// `expr !~* pattern` — POSIX case-insensitive negated regex match.
        RegexNotIMatch(boxed!(Self), #[prefix(BANGTILDESTAR)] boxed!(Self)),
        /// `expr ~* pattern` — POSIX case-insensitive regex match.
        RegexIMatch(boxed!(Self), #[prefix(TILDESTAR)] boxed!(Self)),
        /// `expr !~ pattern` — POSIX negated regex match.
        RegexNotMatch(boxed!(Self), #[prefix(BANGTILDE)] boxed!(Self)),
        /// `expr ~= expr` — geometric "same as" operator. Declared before `RegexMatch`
        /// so the longer `~=` wins longest-match.
        GeomSame(boxed!(Self), #[prefix(TILDEEQ)] boxed!(Self)),
        /// `expr ~ pattern` — POSIX regex match.
        RegexMatch(boxed!(Self), #[prefix(TILDE)] boxed!(Self)),
        /// `expr !~~* pattern` — operator-form `NOT ILIKE` (gram.y 14897).
        /// Declared before `LikeOpINeg` (`!~~`) so the longer `!~~*` wins.
        LikeOpINeg(boxed!(Self), #[prefix(BANGTILDETILDESTAR)] boxed!(Self)),
        /// `expr ~~* pattern` — operator-form `ILIKE` (gram.y 14888).
        /// Declared before `LikeOpI` would be (no `~~*` longer prefix).
        LikeOpI(boxed!(Self), #[prefix(TILDETILDESTAR)] boxed!(Self)),
        /// `expr !~~ pattern` — operator-form `NOT LIKE` (gram.y 14874).
        LikeOpNeg(boxed!(Self), #[prefix(BANGTILDETILDE)] boxed!(Self)),
        /// `expr ~~ pattern` — operator-form `LIKE` (gram.y 14860).
        LikeOp(boxed!(Self), #[prefix(TILDETILDE)] boxed!(Self)),
        /// `(start, end) OVERLAPS (start, end)` — SQL time-period overlap test.
        /// gram.y `a_expr: row OVERLAPS row` (REL_17_11 gram.y 14997): each
        /// operand is a [`RowPair`], not an expression.
        Overlaps(boxed!(RowPair), #[prefix(OVERLAPS)] boxed!(RowPair)),
        /// Record comparison operators: `expr *= expr`, `*<>`, `*<`, `*<=`,
        /// `*>`, `*>=` — compare ROW/composite values field by field.
        RecordLte(boxed!(Self), #[prefix(STARLTE)] boxed!(Self)),
        RecordGte(boxed!(Self), #[prefix(STARGTE)] boxed!(Self)),
        RecordNeq(boxed!(Self), #[prefix(STARNEQ)] boxed!(Self)),
        RecordLt(boxed!(Self), #[prefix(STARLT)] boxed!(Self)),
        RecordGt(boxed!(Self), #[prefix(STARGT)] boxed!(Self)),
        RecordEq(boxed!(Self), #[prefix(STAREQ)] boxed!(Self)),
        /// IN list: `expr IN (val, ...)`
        InExpr(boxed!(Self), #[prefix(IN)] InList),
        /// `expr NOT BETWEEN [SYMMETRIC | ASYMMETRIC] low AND high`. The low
        /// operand is the restricted expression `BExpr`, which is how gram.y
        /// stops it before the `AND` that closes the clause; [`BetweenLow`]
        /// holds it with the modifier, so the variant stays three words wide.
        ///
        /// gram.y:15084 `a_expr NOT_LA BETWEEN opt_asymmetric b_expr AND a_expr
        /// %prec NOT_LA`: the rule ends in `AND`, whose own level would make the
        /// whole form bind looser than a boolean operand.
        #[parse(prec = NOT_LA)]
        NotBetweenExpr(
            boxed!(Self),
            #[prefix(NOT BETWEEN)] BetweenLow,
            #[prefix(AND)] boxed!(Self),
        ),
        /// `expr BETWEEN [SYMMETRIC | ASYMMETRIC] low AND high`. The low
        /// operand is the restricted expression `BExpr`, as in `NotBetweenExpr`.
        ///
        /// gram.y:15076 `a_expr BETWEEN opt_asymmetric b_expr AND a_expr
        /// %prec BETWEEN`: the rule ends in `AND`, as above.
        #[parse(prec = BETWEEN)]
        BetweenExpr(
            boxed!(Self),
            #[prefix(BETWEEN)] BetweenLow,
            #[prefix(AND)] boxed!(Self),
        ),

        // --- Infix ---
        // Multi-char operators before single-char to avoid partial matching.
        //
        // JSON / JSONB operators are listed FIRST among infix so that their
        // longer tokens are peeked before conflicting shorter ones
        // (e.g. `<@` before `<`, `->` before `-`). Every one of them is a
        // spelling PostgreSQL's scanner returns as `Op`, so they all sit at
        // gram.y's single `Op` level (gram.y:889).
        /// JSON path as text: `expr #>> path`
        JsonPathText(boxed!(Self), #[prefix(HASHARROWARROW)] boxed!(Self)),
        /// JSON path: `expr #> path`
        JsonPath(boxed!(Self), #[prefix(HASHARROW)] boxed!(Self)),
        /// JSON field as text: `expr ->> field`
        JsonFieldText(boxed!(Self), #[prefix(ARROWARROW)] boxed!(Self)),
        /// JSON field: `expr -> field`
        JsonField(boxed!(Self), #[prefix(ARROW)] boxed!(Self)),
        /// Geometric parallel: `a ?|| b`. Must precede `JsonAnyKey` (`?|`)
        /// so the 3-char token wins over the 2-char token.
        Parallel(boxed!(Self), #[prefix(QUESTIONPIPEPIPE)] boxed!(Self)),
        /// JSON any-key-exists: `expr ?| keys`
        JsonAnyKey(boxed!(Self), #[prefix(QUESTIONPIPE)] boxed!(Self)),
        /// JSON all-keys-exist: `expr ?& keys`
        JsonAllKeys(boxed!(Self), #[prefix(QUESTIONAMP)] boxed!(Self)),
        /// Geometric intersect: `a ?# b`. Must precede `JsonKey` (`?`).
        Intersect(boxed!(Self), #[prefix(QUESTIONHASH)] boxed!(Self)),
        /// Geometric perpendicular: `a ?-| b`. Must precede `Horizontal` (`?-`)
        /// so the 3-char token wins over the 2-char token.
        Perpendicular(boxed!(Self), #[prefix(QUESTIONDASHPIPE)] boxed!(Self)),
        /// Geometric horizontal: `a ?- b`. Must precede `JsonKey` (`?`).
        Horizontal(boxed!(Self), #[prefix(QUESTIONDASH)] boxed!(Self)),
        /// Geometric "is horizontal" prefix: `?- s` — tests whether the
        /// LSEG/LINE `s` is horizontal. PG's geometry.sql uses this in WHERE.
        #[parse(prec = Op)]
        IsHorizontal(#[prefix(QUESTIONDASH)] boxed!(Self)),
        /// Geometric "is vertical" prefix: `?| s`.
        #[parse(prec = Op)]
        IsVertical(#[prefix(QUESTIONPIPE)] boxed!(Self)),
        /// Geometric "below": `a <^ b`.
        Below(boxed!(Self), #[prefix(LTCARET)] boxed!(Self)),
        /// Geometric "above": `a >^ b`.
        Above(boxed!(Self), #[prefix(GTCARET)] boxed!(Self)),
        /// JSON key-exists: `expr ? key`
        JsonKey(boxed!(Self), #[prefix(QUESTION)] boxed!(Self)),
        /// JSONB contains: `expr @> expr`
        JsonContains(boxed!(Self), #[prefix(ATGT)] boxed!(Self)),
        /// JSONB contained-by: `expr <@ expr`
        JsonContainedBy(boxed!(Self), #[prefix(LTAT)] boxed!(Self)),

        // --- Postgres text-search / jsonpath / range / geometric 3-char operators ---
        //
        // These must come BEFORE any variant whose infix token is a 2-char prefix
        // (e.g. `<<|` before `<<`, `&<|` before `&<`, `?#` before JsonKey `?`).
        // The scanner is longest-match at the token level and assigns each of
        // these spellings its own token kind. Keeping the longer spellings first
        // mirrors the lexical declaration and makes the precedence table easier
        // to compare with it.
        /// Text-search / jsonb path match: `expr @@@ expr`.
        TsMatch3(boxed!(Self), #[prefix(ATATAT)] boxed!(Self)),
        /// User-defined triple-less-than: `a <<< b`. Before `StrictlyLeft` (`<<`).
        TripleLt(boxed!(Self), #[prefix(LTLTLT)] boxed!(Self)),
        /// Geometric strictly-below: `a <<| b`. Before `StrictlyLeft` (`<<`).
        StrictlyBelow(boxed!(Self), #[prefix(LTLTPIPE)] boxed!(Self)),
        /// Inet is-subset-or-equal: `a <<= b`. Before `StrictlyLeft` (`<<`).
        SubsetEq(boxed!(Self), #[prefix(LTLTEQ)] boxed!(Self)),
        /// Distance: `a <-> b`. Before any `<` variant.
        Distance(boxed!(Self), #[prefix(LTMINUSGT)] boxed!(Self)),
        /// User-defined triple-greater-than: `a >>> b`. Before `StrictlyRight` (`>>`).
        TripleGt(boxed!(Self), #[prefix(GTGTGT)] boxed!(Self)),
        /// Inet is-superset-or-equal: `a >>= b`. Before `StrictlyRight` (`>>`).
        SupersetEq(boxed!(Self), #[prefix(GTGTEQ)] boxed!(Self)),
        /// Range adjacent: `a -|- b`. Before `Sub` (`-`).
        Adjacent(boxed!(Self), #[prefix(MINUSPIPEMINUS)] boxed!(Self)),
        /// Geometric strictly-above: `a |>> b`. Before `Concat` (`||`).
        StrictlyAbove(boxed!(Self), #[prefix(PIPEGTGT)] boxed!(Self)),
        /// Geometric no-extend-below: `a |&> b`. Before `Concat` (`||`).
        NoExtendBelow(boxed!(Self), #[prefix(PIPEAMPGT)] boxed!(Self)),
        /// Geometric no-extend-above: `a &<| b`. Before `NoExtendRight` (`&<`).
        NoExtendAbove(boxed!(Self), #[prefix(AMPLTPIPE)] boxed!(Self)),

        // --- 2-char operators ---
        /// Text-search / jsonb path match: `expr @@ expr`.
        TsMatch(boxed!(Self), #[prefix(ATAT)] boxed!(Self)),
        /// Jsonpath exists: `expr @? path`.
        JsonPathExists(boxed!(Self), #[prefix(ATQUESTION)] boxed!(Self)),
        /// Range / array overlap: `a && b`.
        Overlap(boxed!(Self), #[prefix(AMPAMP)] boxed!(Self)),
        /// Range does-not-extend-right: `a &< b`.
        NoExtendRight(boxed!(Self), #[prefix(AMPLT)] boxed!(Self)),
        /// Range does-not-extend-left: `a &> b`.
        NoExtendLeft(boxed!(Self), #[prefix(AMPGT)] boxed!(Self)),
        /// Range strictly-left-of: `a << b`.
        StrictlyLeft(boxed!(Self), #[prefix(LTLT)] boxed!(Self)),
        /// Range strictly-right-of: `a >> b`.
        StrictlyRight(boxed!(Self), #[prefix(GTGT)] boxed!(Self)),

        // --- User-defined / custom infix operators ---
        /// `expr === expr` — user-defined triple-equal. Must come before `Eq` (`=`).
        TripleEq(boxed!(Self), #[prefix(TRIPLEEQ)] boxed!(Self)),
        /// `expr !== expr` — user-defined not-equal. Must come before `BangEq` (`!=`).
        BangEqEq(boxed!(Self), #[prefix(BANGEQEQ)] boxed!(Self)),
        /// `expr ## expr` — geometric closest-point / path intersection.
        /// Must come before `BitXor` (`#`).
        GeomClosest(boxed!(Self), #[prefix(HASHHASH)] boxed!(Self)),

        Or(
            boxed!(Self),
            #[prefix(OR)]
            #[pretty(indent, break_before = soft)]
            boxed!(Self),
        ),
        And(
            boxed!(Self),
            #[prefix(AND)]
            #[pretty(indent, break_before = soft)]
            boxed!(Self),
        ),
        BangEq(boxed!(Self), #[prefix(BANGEQ)] boxed!(Self)),
        Neq(boxed!(Self), #[prefix(NEQ)] boxed!(Self)),
        Lte(boxed!(Self), #[prefix(LTE)] boxed!(Self)),
        Gte(boxed!(Self), #[prefix(GTE)] boxed!(Self)),
        Eq(boxed!(Self), #[prefix(EQ)] boxed!(Self)),

        /// Text starts-with: `expr ^@ expr` (PostgreSQL `starts_with` operator).
        /// `^@` is a single token (see `punct::CaretAt`); declared before
        /// `CustomInfix` so it wins the declaration-order tiebreak. bp=8 matches
        /// Postgres's generic `Op` precedence.
        StartsWith(boxed!(Self), #[prefix(CARETAT)] boxed!(Self)),
        /// JSONB delete-path: `expr #- path` (PostgreSQL jsonb delete-at-path
        /// operator). `#-` is a single token (see `punct::HashMinus`); declared
        /// before `CustomInfix` so it wins the declaration-order tiebreak. bp=10
        /// matches the neighbouring `#>`/`#>>` JSON path operators.
        JsonDeletePath(boxed!(Self), #[prefix(HASHMINUS)] boxed!(Self)),

        /// Catch-all infix: any user-defined operator not matched by a specific
        /// token above. Declared BEFORE single-char operators so 2+ char custom
        /// operators like `<%` or `~>` aren't consumed as the single-char prefix
        /// (`<`, `~`) plus garbage. Since `CustomOp` requires 2+ characters, bare
        /// single-char operators still fall through to the variants below.
        /// bp=8 matches Postgres's generic `Op` precedence (between comparison
        /// bp=5 and additive bp=10).
        #[parse(prec = Op)]
        CustomInfix(
            boxed!(Self),
            #[pretty(break_before = soft, break_after = soft)] literal::CustomOp,
            boxed!(Self),
        ),
        /// Any other operator as an infix: gram.y:14844 `a_expr qual_Op a_expr
        /// %prec Op`.
        #[parse(prec = Op)]
        OperatorInfix(
            boxed!(Self),
            #[pretty(break_before = soft, break_after = soft)] InfixOperator,
            boxed!(Self),
        ),
        /// `expr OPERATOR(schema.op) expr`: gram.y:14844 `a_expr qual_Op a_expr
        /// %prec Op` with `qual_Op`'s second alternative.
        ///
        /// The level is `Op` whatever operator the parentheses name, and it is
        /// left-associative (gram.y:889 `%left Op OPERATOR`). So `1
        /// OPERATOR(pg_catalog.=) 2 = 3` is `(1 OPERATOR(pg_catalog.=) 2) = 3`,
        /// and `a OPERATOR(pg_catalog.+) b * c` is `a OPERATOR(pg_catalog.+)
        /// (b * c)`. The rule ends in `)`, which has no level, so the override
        /// is what carries `Op`.
        #[parse(prec = Op)]
        DecoratedInfix(
            boxed!(Self),
            #[pretty(break_before = soft, break_after = soft)] boxed!(DecoratedOperator),
            boxed!(Self),
        ),

        Lt(boxed!(Self), #[prefix(LT)] boxed!(Self)),
        Gt(boxed!(Self), #[prefix(GT)] boxed!(Self)),
        /// String concatenation: `expr || expr`. PostgreSQL scans `||` as a
        /// generic `Op`, below additive operators in the precedence hierarchy.
        Concat(boxed!(Self), #[prefix(CONCAT)] boxed!(Self)),
        /// Bitwise OR: `expr | expr`. Must come after `Concat` (`||`) so the
        /// longer token matches first at the punctuation level.
        BitOr(boxed!(Self), #[prefix(PIPE)] boxed!(Self)),
        /// Bitwise AND: `expr & expr`.
        BitAnd(boxed!(Self), #[prefix(AMP)] boxed!(Self)),
        /// Bitwise XOR: `expr # expr` (Postgres bit-string / integer operator).
        BitXor(boxed!(Self), #[prefix(POUND)] boxed!(Self)),
        Add(boxed!(Self), #[prefix(PLUS)] boxed!(Self)),
        Sub(boxed!(Self), #[prefix(MINUS)] boxed!(Self)),
        /// Multiplication: `expr * expr`
        Mul(boxed!(Self), #[prefix(STAR)] boxed!(Self)),
        /// Division: `expr / expr`
        Div(boxed!(Self), #[prefix(SLASH)] boxed!(Self)),
        /// Modulo: `expr % expr`
        Mod(boxed!(Self), #[prefix(PERCENT)] boxed!(Self)),
        /// Exponentiation: `expr ^ expr` (Postgres numeric power operator).
        Pow(boxed!(Self), #[prefix(CARET)] boxed!(Self)),

        // --- Atoms ---
        /// EXISTS subquery: `EXISTS (SELECT ...)`
        Exists(ExistsExpr),
        /// ARRAY constructor: `ARRAY[...]` or `ARRAY(...)`
        Array(ArrayExpr),
        /// ROW constructor: `ROW(...)`
        RowExpr(RowExpr),
        /// gram.y `c_expr: implicit_row`: `(a, b)`.
        ImplicitRow(ImplicitRow),
        /// `GROUPING(...)` grouping-set membership function. Declared before
        /// `ColumnRef`, which would otherwise claim the bare `GROUPING` keyword
        /// and leave the argument list unparsed.
        Grouping(GroupingCall),
        /// `COALESCE(expr, ...)`. `COALESCE`, `GREATEST`, `LEAST` and `NULLIF`
        /// are `COL_NAME` keywords, so `Func` never sees them as a name; they
        /// stand before `ColumnRef` for the reason `Grouping` does.
        Coalesce(CoalesceExpr),
        /// `GREATEST(expr, ...)`.
        Greatest(GreatestExpr),
        /// `LEAST(expr, ...)`.
        Least(LeastExpr),
        /// `NULLIF(left, right)`.
        NullIf(NullIfExpr),
        /// `XMLCONCAT(expr, ...)`.
        XmlConcat(XmlConcatExpr),
        /// `NORMALIZE(expr [, NFC | NFD | NFKC | NFKD])`.
        Normalize(NormalizeExpr),
        /// CASE expression: `CASE [expr] WHEN ... THEN ... [ELSE ...] END`
        Case(boxed!(CaseExpr)),
        /// Unicode string literal: `U&'...'` with optional `UESCAPE 'c'`. Must
        /// come before `CastFunc` and `StringLit` for the same reason as
        /// `EscapeStringLit`.
        UnicodeStringLit(boxed!(UnicodeStringLitWithEscape)),
        /// Escape string literal: `E'foo\n'`. Must come before `CastFunc` and
        /// `StringLit` — `CastFunc` is a type name and a `StringLit` and would match `e`
        /// as a type name followed by the string literal.
        /// scan.l refuses an incorrect Unicode escape (issue #95).
        #[validate(crate::ast::validation::escape_expr)]
        EscapeStringLit(literal::EscapeStringLit),
        /// `TIMESTAMP [WITH|WITHOUT TIME ZONE] 'string'`.
        TimestampLit(boxed!(TimestampLit)),
        /// `TIME [WITH|WITHOUT TIME ZONE] 'string'`.
        TimeLit(boxed!(TimeLit)),
        /// `INTERVAL 'string' [qualifier]`. Must come before `CastFunc` since
        /// `interval` would otherwise parse as an ident-based type name.
        IntervalLit(boxed!(IntervalLit)),
        /// Function-style type cast: `bool 't'` -- must come before ColumnRef
        /// since type keywords like `bool` overlap with identifiers
        CastFunc(boxed!(TypeCastFunc)),
        /// `xmlelement(NAME ident [, xmlattributes(...)] [, content])`. Must come
        /// before `Func` so `xmlelement(` is matched as the special form.
        XmlElement(boxed!(XmlElement)),
        /// `xmlforest(expr [AS alias], ...)`. Before `Func` for the same reason.
        XmlForest(XmlForest),
        /// `xmlpi(NAME ident [, content])`. Before `Func`.
        XmlPi(boxed!(XmlPi)),
        /// `XMLSERIALIZE({DOCUMENT|CONTENT} expr AS type [[NO] INDENT])`. Before `Func`.
        XmlSerialize(boxed!(XmlSerialize)),
        /// `XMLPARSE({DOCUMENT|CONTENT} expr)`. Before `Func`.
        XmlParse(boxed!(XmlParse)),
        /// `XMLROOT(xml, VERSION ... [, STANDALONE ...])`. Before `Func`.
        XmlRoot(boxed!(XmlRoot)),
        /// `XMLEXISTS(xpath PASSING ... doc ...)`. Before `Func`.
        XmlExists(boxed!(XmlExists)),
        /// `TRIM([LEADING|TRAILING|BOTH] [chars] FROM source)`. Before `Func`
        /// since `trim` is also a valid function-call identifier.
        Trim(boxed!(TrimCall)),
        /// `CAST(expr AS type)`. Before `Func`.
        CastCall(boxed!(CastCall)),
        /// `TREAT(expr AS type)`. `TREAT` is a `COL_NAME` keyword, so `Func`
        /// never takes it as a name.
        Treat(boxed!(TreatCall)),
        /// `COLLATION FOR (expr)`. Before `Func`.
        CollationFor(CollationForCall),
        /// `SUBSTRING(source FROM ... | SIMILAR ...)`. Before `Func`.
        Substring(boxed!(SubstringCall)),
        /// `POSITION(needle IN haystack)`. Before `Func`.
        Position(PositionCall),
        /// `OVERLAY(source PLACING new FROM start [FOR len])`. Before `Func`.
        Overlay(OverlayCall),
        /// `EXTRACT(field FROM source)`. Before `Func`.
        Extract(boxed!(ExtractCall)),
        /// `JSON(...)` SQL/JSON value constructor. Before `Func`.
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonCtor(boxed!(JsonConstructor)),
        /// `JSON_SCALAR(...)`. Before `Func`.
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonScalar(boxed!(JsonScalar)),
        /// `JSON_SERIALIZE(...)`. Before `Func`.
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonSerialize(boxed!(JsonSerialize)),
        /// `MERGE_ACTION()`, which takes no arguments. Before `Func`.
        // Added in 17: research, PostgreSQL 17, "Queries and expressions"
        // (`merge_action()`; REL_17_11 gram.y 16042 `func_expr_common_subexpr:
        // MERGE_ACTION '(' ')'`). `merge_action` is a COL_NAME keyword from 17,
        // so `merge_action(1)` is no ordinary function call either.
        #[config(since = pg17)]
        MergeAction(MergeActionCall),
        /// `JSON_OBJECT(...)` SQL/JSON object constructor. Before `Func`.
        // From 16: see its node. Before it, the legacy form is an ordinary
        // function call, so the variants of the node carry the version.
        #[cfg(feature = "since-pg16")]
        JsonObject(boxed!(JsonObject)),
        /// `JSON_ARRAY(...)` SQL/JSON array constructor. Before `Func`.
        // Added in 16: see its node.
        #[config(since = pg16)]
        JsonArray(boxed!(JsonArray)),
        /// `JSON_EXISTS(...)` SQL/JSON path predicate. Before `Func`.
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonExists(boxed!(JsonExists)),
        /// `JSON_VALUE(...)` SQL/JSON scalar extraction. Before `Func`.
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonValue(boxed!(JsonValue)),
        /// `JSON_QUERY(...)` SQL/JSON value extraction. Before `Func`.
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonQuery(boxed!(JsonQuery)),
        /// `JSON_OBJECTAGG(...)` SQL/JSON object aggregate. Before `Func`.
        // Added in 16: see its node.
        #[config(since = pg16)]
        JsonObjectAgg(boxed!(JsonObjectAgg)),
        /// `JSON_ARRAYAGG(...)` SQL/JSON array aggregate. Before `Func`.
        // Added in 16: see its node.
        #[config(since = pg16)]
        JsonArrayAgg(boxed!(JsonArrayAgg)),
        /// Function call: `func(args)` -- must come before ColumnRef
        Func(boxed!(FuncCall)),
        #[token(USER)]
        /// `USER` — the reserved-keyword spelling of `CURRENT_USER` as a
        /// zero-arg function reference. PG's gram.y `func_expr_common_subexpr`
        /// includes `USER { … }` as a synonym for `CURRENT_USER`. pgtk-sql keeps
        /// `USER` reserved at the token level (for the `CREATE USER ...`
        /// statement disambiguation), so it cannot lex as an `UnquotedIdent`
        /// the way `current_date`/`session_user` do — model it as its own
        /// atom. Declared before `ColumnRef` for clarity (ColumnRef cannot
        /// match a reserved keyword anyway).
        User,
        /// The rest of gram.y's `SQLValueFunction` family: `CURRENT_DATE`,
        /// `CURRENT_USER` and the others. Each leads with its own keyword,
        /// which no other atom admits, except that `CURRENT_SCHEMA` is also a
        /// function name before `(` and a type name before a string.
        SqlValue(SqlValueFunction),
        /// Qualified reference: `table.column`, `schema.table.column`, or
        /// `schema.table.*` -- must come before ColumnRef.
        QualRef(QualifiedRef),
        /// gram.y:15391 `select_with_parens %prec UMINUS`: the factoring that
        /// absorbs every extra paren into the sub-select.
        ///
        /// Before `FORMAT JSON` in `JSON_ARRAY((SELECT 1) FORMAT JSON, 2)`,
        /// the sub-select is an element. gram.y's `select_no_parens` is never
        /// one `select_with_parens` alone, so the query form does not compete.
        /// [`SelectClause::Parens`] has the cells where the query wins.
        ///
        /// [`SelectClause::Parens`]: crate::ast::dml::values::SelectClause::Parens
        // The cell exists from 16, where the SQL/JSON constructors arrive.
        #[config_attr(since = pg16, parse(lr_conflict(
            action = reduce,
            against = ast::dml::values::SelectClause,
            lookahead = { FORMAT_LA },
            expect = 1
        )))]
        SubSelect(crate::ast::dml::values::SelectWithParens),
        /// gram.y:15403 `select_with_parens indirection`, the production
        /// gram.y calls "redundant-looking": `select_with_parens` eats every
        /// level of parens, so `'(' a_expr ')' opt_indirection` can never
        /// match a decorated sub-select, and `(SELECT f()).x` needs an arm of
        /// its own. The chain is required, which is what parts this arm from
        /// [`Expr::SubSelect`]; gram.y writes `indirection`, not
        /// `opt_indirection`, for the same reason.
        #[parse(prec = UMINUS)]
        SubSelectIndirection(boxed!(SubSelectIndirectionExpr)),
        /// Parenthesized scalar, row, or subquery, with optional field
        /// indirection. Its singleton expression route supplies Pretty's authored
        /// precedence grouping syntax.
        Parenthesized(ParenthesizedExpr),
        /// Numeric literal: `77.7` -- must come before IntegerLit for longest match
        NumericLit(literal::NumericLit),
        /// Integer literal: `42`
        IntegerLit(literal::IntegerLit),
        /// Dollar-quoted string literal: `$$...$$` or `$tag$...$tag$`.
        /// Listed before `StringLit` since it has a distinct prefix (`$`).
        DollarStringLit(literal::DollarStringLit),
        /// Bit-string literal: `B'10'`. Must come before `StringLit` (and before
        /// any plain `Ident` / `ColumnRef`) for the same reason as
        /// `EscapeStringLit`: the lexer's longest-match-wins picks
        /// `BitStringLit` over `Ident`+`StringLit` only when the prefixed token
        /// is also declared first at the atom level. Without this ordering, the
        /// formatter would round-trip `B'10'` as `B '10'` (inserted space).
        BitStringLit(literal::BitStringLit),
        /// Hex-string literal: `X'1FF'`. Same ordering rationale as
        /// `BitStringLit` — must precede `StringLit` and any plain `Ident`.
        HexStringLit(literal::HexStringLit),
        /// String literal sequence: `'hello'` or `'first' 'second' ...` —
        /// Postgres concatenates adjacent string literals into one.
        StringLit(StringLitSeq0),
        #[token(TRUE)]
        /// Boolean true
        BoolTrue,
        #[token(FALSE)]
        /// Boolean false
        BoolFalse,
        #[token(NULL)]
        /// NULL
        Null,
        #[token(DEFAULT)]
        /// `DEFAULT` — placeholder usable in INSERT/UPDATE value positions.
        Default,
        /// Positional parameter reference: `$1`, `$2`, etc. Used in function bodies
        /// and prepared statements.
        PositionalParam(boxed!(PositionalParam)),
        /// Unqualified column reference: `f1` or `"Foo"`, with its subscripts
        ColumnRef(ColumnRef),
    }
}

recursa::ast_node! {
    /// gram.y `b_expr` (gram.y:15290-15345): `a_expr` without the
    /// boolean-keyword productions.
    ///
    /// gram.y:15285-15288 states why it exists: "AND, NOT, IS, and IN are the
    /// a_expr keywords that would cause trouble in the places where b_expr is
    /// used. For simplicity, we just eliminate all the boolean-keyword-operator
    /// productions from b_expr." Declared precedence cannot express that, and
    /// gram.y does not try; the restriction is written by hand here, variant by
    /// variant, against gram.y's own production list.
    ///
    /// A restricted expression is not an AST type: every rule it lowers builds
    /// an [`Expr`], so a field typed `BExpr` holds an `Expr`. Its rules are the
    /// admitted [`Expr`] variants with one substitution -- a recursive operand
    /// that is the first or the last symbol of the rule becomes a `BExpr`,
    /// every other operand stays an `Expr`. That is gram.y's own shape:
    /// `b_expr '+' b_expr`, but `'(' a_expr ')'` through the parenthesized
    /// atom (gram.y:14768-14769).
    ///
    /// The admitted list below is gram.y's `b_expr` production list:
    ///
    /// - `c_expr` (gram.y:15290, 15355+): every atom of [`Expr`] except
    ///   `Default`, which gram.y reaches only through `a_expr: DEFAULT`
    ///   (gram.y:15264).
    /// - `b_expr TYPECAST Typename` (gram.y:15292): `Cast`.
    /// - `'+' b_expr` and `'-' b_expr` (gram.y:15294-15296): `Pos`, `Neg`.
    /// - `b_expr '+' '-' '*' '/' '%' '^' b_expr` (gram.y:15298-15308).
    /// - `b_expr '<' '>' '=' LESS_EQUALS GREATER_EQUALS NOT_EQUALS b_expr`
    ///   (gram.y:15310-15320).
    /// - `b_expr qual_Op b_expr` and `qual_Op b_expr` (gram.y:15322-15324):
    ///   every operator spelling PostgreSQL's scanner returns as `Op`, which
    ///   pgtk-sql names one token at a time, in both its infix and its prefix
    ///   form, and `qual_Op`'s `OPERATOR(...)` spelling: `DecoratedInfix` and
    ///   `DecoratedPrefix`.
    /// - `b_expr IS [NOT] DISTINCT FROM b_expr` (gram.y:15326-15330).
    /// - `b_expr IS [NOT] DOCUMENT_P` (gram.y:15334-15339): `IsDocument`.
    ///
    /// Everything else `a_expr` has is absent: `AND`, `OR`, `NOT`, the `LIKE`
    /// family, `BETWEEN`, `IN`, the rest of the `IS` family, `ISNULL`,
    /// `NOTNULL`, `OVERLAPS`, `AT TIME ZONE`, `AT LOCAL`, `COLLATE`, the
    /// quantified comparisons and `DEFAULT`.
    #[restricts(Expr)]
    pub enum BExpr {
        Neg,
        Pos,
        GeomCenter,
        BitNot,
        PathLength,
        AtHashAtPrefix,
        PointCount,
        Abs,
        BangEqMinusPrefix,
        Sqrt,
        Cbrt,
        CustomPrefix,
        OperatorPrefix,
        DecoratedPrefix,
        Cast,
        IsNotDistinctFrom,
        IsDistinctFrom,
        IsDocument,
        TildeLeqTilde,
        TildeGeqTilde,
        TildeLtTilde,
        TildeGtTilde,
        RegexNotIMatch,
        RegexIMatch,
        RegexNotMatch,
        GeomSame,
        RegexMatch,
        LikeOpINeg,
        LikeOpI,
        LikeOpNeg,
        LikeOp,
        RecordLte,
        RecordGte,
        RecordNeq,
        RecordLt,
        RecordGt,
        RecordEq,
        JsonPathText,
        JsonPath,
        JsonFieldText,
        JsonField,
        Parallel,
        JsonAnyKey,
        JsonAllKeys,
        Intersect,
        Perpendicular,
        Horizontal,
        IsHorizontal,
        IsVertical,
        Below,
        Above,
        JsonKey,
        JsonContains,
        JsonContainedBy,
        TsMatch3,
        TripleLt,
        StrictlyBelow,
        SubsetEq,
        Distance,
        TripleGt,
        SupersetEq,
        Adjacent,
        StrictlyAbove,
        NoExtendBelow,
        NoExtendAbove,
        TsMatch,
        JsonPathExists,
        Overlap,
        NoExtendRight,
        NoExtendLeft,
        StrictlyLeft,
        StrictlyRight,
        TripleEq,
        BangEqEq,
        GeomClosest,
        BangEq,
        Neq,
        Lte,
        Gte,
        Eq,
        StartsWith,
        JsonDeletePath,
        CustomInfix,
        OperatorInfix,
        DecoratedInfix,
        Lt,
        Gt,
        Concat,
        BitOr,
        BitAnd,
        BitXor,
        Add,
        Sub,
        Mul,
        Div,
        Mod,
        Pow,
        Exists,
        Array,
        RowExpr,
        ImplicitRow,
        Grouping,
        Coalesce,
        Greatest,
        Least,
        NullIf,
        XmlConcat,
        Normalize,
        Case,
        UnicodeStringLit,
        EscapeStringLit,
        TimestampLit,
        TimeLit,
        IntervalLit,
        CastFunc,
        XmlElement,
        XmlForest,
        XmlPi,
        XmlSerialize,
        XmlParse,
        XmlRoot,
        XmlExists,
        Trim,
        CastCall,
        Treat,
        CollationFor,
        Substring,
        Position,
        Overlay,
        Extract,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonCtor,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonScalar,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonSerialize,
        // Added in 17: see `Expr::MergeAction`.
        #[config(since = pg17)]
        MergeAction,
        // From 16: see `Expr::JsonObject`.
        #[cfg(feature = "since-pg16")]
        JsonObject,
        // Added in 16: see its node.
        #[config(since = pg16)]
        JsonArray,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonExists,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonValue,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonQuery,
        // Added in 16: see its node.
        #[config(since = pg16)]
        JsonObjectAgg,
        // Added in 16: see its node.
        #[config(since = pg16)]
        JsonArrayAgg,
        Func,
        User,
        SqlValue,
        QualRef,
        SubSelect,
        SubSelectIndirection,
        Parenthesized,
        NumericLit,
        IntegerLit,
        DollarStringLit,
        BitStringLit,
        HexStringLit,
        StringLit,
        BoolTrue,
        BoolFalse,
        Null,
        PositionalParam,
        ColumnRef,
    }
}

recursa::ast_node! {
    /// PostgreSQL's `c_expr` (gram.y:15355+) as a restricted expression: the
    /// atoms of [`Expr`], with no operator. Like [`BExpr`], it is not an AST
    /// type: a field typed `CExpr` holds an [`Expr`].
    ///
    /// The admitted list is the atom part of [`BExpr`]'s list: every atom of
    /// [`Expr`] except `Default`, which gram.y reaches only through
    /// `a_expr: DEFAULT`. Keep the two lists the same.
    #[restricts(Expr)]
    pub enum CExpr {
        Exists,
        Array,
        RowExpr,
        ImplicitRow,
        Grouping,
        Coalesce,
        Greatest,
        Least,
        NullIf,
        XmlConcat,
        Normalize,
        Case,
        UnicodeStringLit,
        EscapeStringLit,
        TimestampLit,
        TimeLit,
        IntervalLit,
        CastFunc,
        XmlElement,
        XmlForest,
        XmlPi,
        XmlSerialize,
        XmlParse,
        XmlRoot,
        XmlExists,
        Trim,
        CastCall,
        Treat,
        CollationFor,
        Substring,
        Position,
        Overlay,
        Extract,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonCtor,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonScalar,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonSerialize,
        // Added in 17: see `Expr::MergeAction`.
        #[config(since = pg17)]
        MergeAction,
        // From 16: see `Expr::JsonObject`.
        #[cfg(feature = "since-pg16")]
        JsonObject,
        // Added in 16: see its node.
        #[config(since = pg16)]
        JsonArray,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonExists,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonValue,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonQuery,
        // Added in 16: see its node.
        #[config(since = pg16)]
        JsonObjectAgg,
        // Added in 16: see its node.
        #[config(since = pg16)]
        JsonArrayAgg,
        Func,
        User,
        SqlValue,
        QualRef,
        SubSelect,
        SubSelectIndirection,
        Parenthesized,
        NumericLit,
        IntegerLit,
        DollarStringLit,
        BitStringLit,
        HexStringLit,
        StringLit,
        BoolTrue,
        BoolFalse,
        Null,
        PositionalParam,
        ColumnRef,
    }
}

recursa::ast_node! {
    /// gram.y `AexprConst` (REL_17_11 gram.y 17198-17290) as a restricted
    /// expression: a constant, a typed literal or `TRUE`, `FALSE` or `NULL`,
    /// with no sign, operator or parentheses. Like [`CExpr`], it is not an
    /// AST type: a field typed `AexprConst` holds an [`Expr`]. The values of
    /// a `CYCLE ... SET col TO value DEFAULT value` clause take it (issue
    /// #87).
    ///
    /// Two forms of `AexprConst` are not here, because the variant of
    /// [`Expr`] that holds each one holds other expressions too: `func_name
    /// Sconst` with a dotted name (`pg_catalog.int4 '1'`, in `QualRef`) and
    /// `func_name '(' func_arg_list ')' Sconst` (`t(3) 'x'`, in `Func`).
    /// [`CycleMarkValue`](crate::ast::shared::with_clause::CycleMarkValue)
    /// has its own nodes for them.
    #[restricts(Expr)]
    pub enum AexprConst {
        UnicodeStringLit,
        EscapeStringLit,
        TimestampLit,
        TimeLit,
        IntervalLit,
        CastFunc,
        NumericLit,
        IntegerLit,
        DollarStringLit,
        BitStringLit,
        HexStringLit,
        StringLit,
        BoolTrue,
        BoolFalse,
        Null,
    }
}

recursa::ast_node! {
    /// `( ‹precision› )` — the `'(' Iconst ')'` argument of the four
    /// `SQLValueFunction` keywords that take one (REL_17_11 gram.y 15662,
    /// 15670, 15678, 15686).
    #[derive(Debug)]
    pub struct SqlValueFuncPrecision {
        #[prefix(LPAREN)]
        #[suffix(RPAREN)]
        pub value: literal::IntegerLit,
    }
}

recursa::ast_node! {
    /// The four `SQLValueFunction` keywords that gram.y writes twice, once
    /// bare and once with `'(' Iconst ')'`.
    #[derive(Debug)]
    pub enum PrecisionSqlValueFuncName {
        #[token(CURRENT_TIME)]
        CurrentTime,
        #[token(CURRENT_TIMESTAMP)]
        CurrentTimestamp,
        #[token(LOCALTIME)]
        LocalTime,
        #[token(LOCALTIMESTAMP)]
        LocalTimestamp,
    }
}

recursa::ast_node! {
    /// One of the four time-valued `SQLValueFunction` keywords with its
    /// optional precision.
    #[derive(Debug)]
    #[meta(docs = "functions-datetime-current")]
    pub struct PrecisionSqlValueFunc {
        pub name: PrecisionSqlValueFuncName,
        pub precision: Option<SqlValueFuncPrecision>,
    }
}

recursa::ast_node! {
    /// gram.y `func_expr_common_subexpr`'s `SQLValueFunction` arms
    /// (REL_17_11 15654-15720), less the `USER` synonym, which keeps its own
    /// [`Expr::User`] atom.
    ///
    /// Every spelling but `CURRENT_SCHEMA` is a reserved keyword in every
    /// target version, so none of them is an identifier: `CREATE TABLE
    /// current_user` is a syntax error, as PostgreSQL reports.
    /// `CURRENT_SCHEMA` is a type-function-name keyword: no `ColId` either,
    /// but a function name before `(` (`current_schema()`).
    ///
    /// Variant ordering: each variant leads with its own keyword.
    #[derive(Debug)]
    #[meta(docs = "functions-info-session")]
    pub enum SqlValueFunction {
        #[token(CURRENT_CATALOG)]
        CurrentCatalog,
        #[token(CURRENT_DATE)]
        CurrentDate,
        #[token(CURRENT_ROLE)]
        CurrentRole,
        #[token(CURRENT_SCHEMA)]
        CurrentSchema,
        #[token(CURRENT_USER)]
        CurrentUser,
        #[token(SESSION_USER)]
        SessionUser,
        // Added in 16: see the `SYSTEM_USER` keyword entry.
        #[config(since = pg16)]
        #[token(SYSTEM_USER)]
        SystemUser,
        Precision(PrecisionSqlValueFunc),
    }
}

recursa::ast_node! {
    /// gram.y:15646 `func_expr_common_subexpr`: "special expressions that are
    /// considered to be functions". With `func_application` and
    /// `json_aggregate_func` they make up gram.y:15637 `func_expr_windowless`,
    /// which is what a `func_table`, a `rowsfrom_item`, an `index_elem` and a
    /// `part_elem` take where an expression would need parentheses.
    ///
    /// It is a restricted [`Expr`] and not a type of its own: each rule builds
    /// the `Expr` variant the expression grammar builds for the same text, so
    /// `FROM coalesce(a, b)` and `SELECT coalesce(a, b)` hold one node and a
    /// consumer needs one expression walker. Every admitted variant is an atom
    /// that leads with its keyword, so no operand is retyped.
    ///
    /// Not admitted: `Func`, because `func_application` has its own node with
    /// no `OVER`, `FILTER` or `WITHIN GROUP` ([`FunctionApplicationExpr`]);
    /// `JsonObjectAgg` and `JsonArrayAgg`, whose `Expr` nodes carry an optional
    /// `FILTER` and `OVER` that a windowless position does not have
    /// ([`JsonAggregateFunc`] has neither);
    /// `Grouping`, which gram.y has in `c_expr`, not here.
    #[restricts(Expr)]
    pub enum FuncExprCommonSubexpr {
        XmlElement,
        XmlForest,
        XmlPi,
        XmlSerialize,
        XmlParse,
        XmlRoot,
        XmlExists,
        Trim,
        CastCall,
        Treat,
        CollationFor,
        Substring,
        Position,
        Overlay,
        Extract,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonCtor,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonScalar,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonSerialize,
        // Added in 17: see `Expr::MergeAction`.
        #[config(since = pg17)]
        MergeAction,
        // From 16: see `Expr::JsonObject`.
        #[cfg(feature = "since-pg16")]
        JsonObject,
        // Added in 16: see its node.
        #[config(since = pg16)]
        JsonArray,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonExists,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonValue,
        // Added in 17: see its node.
        #[config(since = pg17)]
        JsonQuery,
        Coalesce,
        Greatest,
        Least,
        NullIf,
        XmlConcat,
        Normalize,
        User,
        SqlValue,
    }
}
