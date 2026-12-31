//! Query fingerprinting: one short identity for all the statements that differ only in their
//! constants and their spelling.
//!
//! An application sends the same query many times with different values. A fingerprint puts those
//! statements in one group, for example for a query log, a cache or a rate limit:
//!
//! ```
//! use pgtk_sql::fingerprint::fingerprint;
//!
//! let first = fingerprint("SELECT * FROM users WHERE id = 1")?;
//! let second = fingerprint("select * from Users where id = $1 -- by id")?;
//! assert_eq!(first, second);
//!
//! let other = fingerprint("SELECT * FROM users WHERE email = 'a@example.com'")?;
//! assert_ne!(first, other);
//! # Ok::<(), pgtk_sql::Rejection>(())
//! ```
//!
//! This module needs the `spans` feature.
//!
//! # What a fingerprint ignores
//!
//! Two statements have the same fingerprint when PostgreSQL's raw parser makes the same tree of
//! them, apart from:
//!
//! - **Constants and parameters.** `1`, `-1`, `'a'`, `TRUE`, `NULL` and `$1` are all one
//!   constant. So are the values of `SET`.
//! - **The length of a list of constants.** In `IN (...)`, `ARRAY[...]` and `VALUES`, an item
//!   that holds a constant and is the same as the item before it does not count. `IN (1, 2, 3)`
//!   is `IN (1)`, and an `INSERT` of 100 rows is an `INSERT` of one.
//! - **The names of session objects:** savepoints, cursors, prepared statements and prepared
//!   transactions. Drivers generate these names.
//!
//! White space, comments, the case of keywords, the quotes of an identifier, redundant
//! parentheses and most optional words (`AS`, `INNER`, `OUTER`) are not in PostgreSQL's tree, so
//! they are not in the fingerprint. Neither is the difference between `CAST(x AS t)` and
//! `x::t`, or between `!=` and `<>`.
//!
//! One difference is in PostgreSQL's tree and not in the fingerprint: the quotes around a number
//! in an option, as in `(header 2)` and `(header '2')`.
//!
//! `tests/fingerprint_oracle.rs` compares the groups with PostgreSQL's trees on the regression
//! suite of each version, for PostgreSQL 16 to 19. But for those quotes, no two statements with
//! different trees share a fingerprint there. A few rare spellings of one tree, such as `TABLE t` for `SELECT * FROM t`, have
//! different fingerprints.
//!
//! # What a fingerprint keeps
//!
//! Everything else: the names of tables, columns and aliases, the schema that qualifies a name,
//! the order of the select list, the field of `EXTRACT`, and the modifiers of a type
//! (`varchar(10)`). The literals of a definition or of an option, such as the body of a
//! function, the text of a `COMMENT` or a `fillfactor`, are not constants. A fingerprint reads
//! no catalog, so `t` and `public.t` differ.
//!
//! The values are not those of `pg_stat_statements` or of `pg_query`, which hash other trees.
//!
//! The hash has 64 bits and its key is public, so a person can search for two statements with one
//! fingerprint. Do not decide what a user is permitted to run by the fingerprint alone.
//!
//! # Stability
//!
//! A fingerprint is the same on every platform and in every process, so a program can store it.
//! A release that changes the fingerprint of a statement increases [`FINGERPRINT_VERSION`].

use std::borrow::Cow;
use std::convert::Infallible;
use std::fmt;
use std::hash::Hasher;
use std::ops::{ControlFlow, Range};

use recursa::explorer::{ExplorerNode, NodeIndex};
use recursa::{ArenaAstFamily, ArenaParsed, TotalVisitor, Visit, VisitBreak, Visitor};
use siphasher::sip::SipHasher13;

use crate::ast::Statement;
use crate::ast::cursor::declare::DeclareStmt;
use crate::ast::cursor::fetch::{CloseTarget, FetchSource, FetchStmt, MoveStmt};
use crate::ast::ddl::function::{FunctionIdentifierTypeRest, FunctionType, TableColumn};
use crate::ast::ddl::role::{DropGroupStmt, DropUserStmt, TempModifier};
use crate::ast::ddl::rule::{RuleActionStmt, RuleWithBody};
use crate::ast::ddl::sequence::CreatePersistence;
use crate::ast::ddl::trigger::FunctionOrProcedure;
use crate::ast::dml::delete::DeleteAsAlias;
use crate::ast::dml::select::{
    AsAlias, ColNameTableName, FetchFirstBody, FetchFirstClause, FetchMode, FuncTableAliasAfterAs,
    FuncTableAliasWithAs, JoinType, KeywordFuncName, LimitLockingClause, LimitOffsetClause,
    OffsetRows, PlainTableAliasWithAs, SelectAllTargets, SignedFetchConst, TableAliasWithAs,
    ValuesBody, WhereCurrentOf,
};
use crate::ast::dml::update::UpdateTableAliasWithAs;
use crate::ast::dml::values::{QueryBody, SelectClause, SelectWithParens, SetQuantifier, Subquery};
use crate::ast::file::SqlDocumentItem;
use crate::ast::session::set_reset::{
    GenericSetRest, GenericSetValue, SetNamesEncoding, SetRoleTarget, SetSchemaStmt, SetSep,
    SetSessionAuthTarget, SetTimeZoneTarget,
};
use crate::ast::shared::expr::{
    ArrayElements, CharacterTypeName, DecimalTypeName, Expr, FunctionCallTail,
    FunctionTypedLiteralTail, InContent, IntervalLitForm, NumericType, PositionalParam,
    QualifiedPath, QualifiedTail, Sconst, TypeCastFunc, TypePrecision,
};
use crate::ast::shared::names::InheritedRelation;
use crate::ast::tcl::prepared::{
    DeallocateStmt, DeallocateTarget, ExecuteStmt, PrepareStandardBody, PrepareTransactionBody,
};
use crate::ast::tcl::savepoint::{ReleaseStmt, SavepointStmt};
use crate::ast::tcl::transaction::{
    AbortStmt, EndStmt, PreparedGid, RollbackToClause, TransactionChain, WorkOrTransaction,
};
use crate::ast::utility::analyze::{AnalyzeKeyword, AnalyzeOption, AnalyzeOptionValue};
use crate::ast::utility::truncate::TruncateStmt;
use crate::ast::utility::vacuum::VacuumOption;
use crate::explanation::{Explanation, Label};
use crate::ident;
use crate::rejection::{PostgresError, Rejection};
use crate::tokens::literal::{
    AliasName, CreateDbOptWord, ExtractFieldWord, Ident, IdentOnly, RelationAliasName,
    SelectBareAliasName, WindowRefNameIdent,
};
use crate::tokens::{
    BareColLabel, ColId, ColLabel, NonReservedWord, RoleSpecWord, UnicodeIdent,
    table_function_name, type_function_name, type_name_ident,
};

/// The version of the fingerprints of this release. Fingerprints of different versions are not
/// comparable, so store the version with them.
pub const FINGERPRINT_VERSION: u32 = 1;

/// The identity of a statement without its constants. See the [module documentation](self).
///
/// `Display` writes 16 hexadecimal digits.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fingerprint(u64);

impl Fingerprint {
    /// The fingerprint as a number, for example for a `bigint` column.
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    /// The fingerprint that [`as_u64`](Self::as_u64) gave.
    pub const fn from_u64(value: u64) -> Self {
        Self(value)
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:016x}", self.0)
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Fingerprint({self})")
    }
}

/// Parses one statement and returns its fingerprint. A final `;` is permitted.
///
/// For a text of more than one statement, use `pgtk_sql::document::parse_sql` and give each item
/// to [`fingerprint_parsed`]. Here, a second statement is a syntax error.
///
/// # Errors
///
/// Returns the [`Rejection`] when PostgreSQL does not accept the text as one statement.
#[allow(
    clippy::result_large_err,
    reason = "a Rejection is returned by value here as it is elsewhere in the crate"
)]
pub fn fingerprint(sql: &str) -> Result<Fingerprint, Rejection> {
    let lexed = crate::lex(sql);
    let end = lexed
        .tokens()
        .collect::<Vec<_>>()
        .iter()
        .rev()
        .find(|token| token.kind() != crate::TokenKind::SEMI)
        .map_or(0, |token| token.span().range().end);
    // A lexical error after the last token must stay in the text.
    let statement = match lexed.errors().next() {
        None => &sql[..end],
        Some(_) => sql,
    };
    let lexed = crate::lex(statement);
    let mut input = lexed.input();
    let parsed =
        Statement::parse_spanned(&mut input).map_err(|error| Rejection::of(statement, &error))?;
    // The parse of a statement can stop before a token that cannot follow the statement.
    if let Some(token) = lexed.tokens().nth(input.cursor()) {
        let span = token.span().range();
        return Err(Rejection::new(
            PostgresError::syntax(statement, span.start, Some(&statement[span.clone()])),
            Explanation::default().with_label(Label::primary(
                span,
                "the statement is complete before this",
            )),
        ));
    }
    Ok(fingerprint_parsed(&parsed).expect("a spanned parse of a statement has a source"))
}

/// Returns the fingerprint of a statement that is already parsed: the result of
/// `Statement::parse`, or an item of a `SqlDocument`.
///
/// `None` when the parse kept no spans (`parse_without_spans`), or when it holds no statement.
///
/// ```
/// use pgtk_sql::fingerprint::fingerprint_parsed;
///
/// let document = pgtk_sql::document::parse_sql("SELECT 1; SELECT 2; SELECT now()").unwrap();
/// let fingerprints = document.items().filter_map(fingerprint_parsed).collect::<Vec<_>>();
/// assert_eq!(fingerprints[0], fingerprints[1]);
/// assert_ne!(fingerprints[0], fingerprints[2]);
/// ```
pub fn fingerprint_parsed<'input, F>(parsed: &ArenaParsed<'input, F>) -> Option<Fingerprint>
where
    F: ArenaAstFamily,
    for<'arena> F::Ast<'arena>: FingerprintRoot,
{
    let source = parsed.source()?;
    let index = parsed.node_index();
    // `parse_without_spans` keeps the source, but no span of a node.
    index.span(parsed.ast())?;
    let offset = parsed.source_bounds()?.range().start;
    let lexed = crate::lex(source);
    let mut tokens = lexed
        .tokens()
        .map(|token| {
            let span = token.span().range();
            Token {
                kind: token.kind(),
                text: token.text(),
                start: offset + span.start,
                edit: Edit::Keep,
            }
        })
        .collect::<Vec<_>>();
    while tokens
        .last()
        .is_some_and(|token| token.kind == crate::TokenKind::SEMI)
    {
        tokens.pop();
    }
    if tokens.is_empty() {
        return None;
    }
    let mut walk = Walk {
        index,
        tokens,
        next: 0,
        frames: vec![Frame::new()],
        type_modifiers: 0,
    };
    use root::Walked as _;
    let flow = parsed.ast().walk(&mut walk);
    debug_assert!(
        matches!(flow, ControlFlow::Continue(())),
        "no hook stops the walk"
    );
    walk.write_to(walk.tokens.len());
    let root = walk.frames.pop().expect("the root frame");
    Some(Fingerprint(root.hasher.finish()))
}

/// What [`fingerprint_parsed`] reads: a [`Statement`] or an item of a document.
///
/// It has no methods, and no other type can have it.
pub trait FingerprintRoot: root::Walked {}

impl FingerprintRoot for Statement<'_> {}
impl FingerprintRoot for SqlDocumentItem<'_> {}

/// The walk of each root. The module is private, so no other crate can add a root.
mod root {
    use super::{ExplorerNode, Flow, SqlDocumentItem, Statement, Visit, Walk};

    pub trait Walked: ExplorerNode {
        #[allow(private_interfaces)]
        fn walk(&self, walk: &mut Walk<'_>) -> Flow;
    }

    impl Walked for Statement<'_> {
        #[allow(private_interfaces)]
        fn walk(&self, walk: &mut Walk<'_>) -> Flow {
            self.visit(walk)
        }
    }

    impl Walked for SqlDocumentItem<'_> {
        #[allow(private_interfaces)]
        fn walk(&self, walk: &mut Walk<'_>) -> Flow {
            self.visit(walk)
        }
    }
}

/// One source token, and what the fingerprint reads in its place.
struct Token<'a> {
    kind: crate::TokenKind,
    text: &'a str,
    start: usize,
    edit: Edit,
}

/// What the hash reads for a token. A hook of the walk sets it when it enters the node, before
/// the walk writes the token.
#[derive(Clone, PartialEq)]
enum Edit {
    /// The token itself: see [`Frame::token`].
    Keep,
    /// Nothing.
    Drop,
    /// A constant.
    Constant,
    /// The name of a session object.
    SessionName,
    /// An identifier, folded as PostgreSQL's scanner folds it.
    Name(String),
    /// The words of another spelling, with a space between them.
    Words(&'static str),
}

/// The kinds of element in the hash. The numbers are part of [`FINGERPRINT_VERSION`].
#[derive(Clone, Copy)]
#[repr(u8)]
enum Tag {
    /// A keyword, an operator or punctuation.
    Word = 1,
    Name = 2,
    Constant = 3,
    SessionName = 4,
    /// The start of an expression or a query. With `Close` it gives the structure that the
    /// source gives with parentheses and precedence.
    Open = 5,
    Close = 6,
    /// A literal that is not a constant, such as the body of a function.
    Literal = 7,
    /// An item of a list whose repeats do not count.
    Item = 8,
}

/// The hash of the statement, or of one item of a list.
struct Frame {
    hasher: SipHasher13,
    holds_constant: bool,
}

impl Frame {
    fn new() -> Self {
        Self {
            hasher: SipHasher13::new_with_keys(u64::from(FINGERPRINT_VERSION), 0),
            holds_constant: false,
        }
    }

    /// Writes one element. No UTF-8 text holds the byte 0xFF, so elements cannot run together.
    fn element(&mut self, tag: Tag, text: &[u8]) {
        self.hasher.write(&[tag as u8]);
        self.hasher.write(text);
        self.hasher.write(&[0xFF]);
    }

    fn constant(&mut self) {
        self.holds_constant = true;
        self.element(Tag::Constant, b"");
    }

    /// Writes a token that no hook changed.
    fn token(&mut self, kind: crate::TokenKind, text: &str) {
        match kind.static_text() {
            // scan.l gives one token for both spellings of each pair.
            Some("!=") => self.element(Tag::Word, b"<>"),
            Some(":=") => self.element(Tag::Word, b"=>"),
            Some(_) => self.element(Tag::Word, text.to_ascii_uppercase().as_bytes()),
            None if text.starts_with(|c: char| c == '"' || c == '_' || c.is_alphabetic())
                && !text.ends_with('\'') =>
            {
                self.element(Tag::Name, folded(text).as_bytes());
            }
            None => match ident::sconst_bytes(text) {
                // The value of an `E'...'` or `$$...$$` string is the value of its plain form.
                Some(value) => self.element(Tag::Literal, &value),
                None => self.element(Tag::Literal, text.as_bytes()),
            },
        }
    }
}

/// The name of an identifier token. The parser refuses each text that does not fold.
fn folded(text: &str) -> Cow<'_, str> {
    ident::fold_name(text).unwrap_or(Cow::Borrowed(text))
}

/// The walk over the AST. It writes the tokens to the hash in source order. A hook looks at the
/// typed node, and marks the tokens that the hash must read differently.
#[derive(TotalVisitor)]
#[total_visitor(
    dispatch = [
        crate::ast::shared::expr::Expr<'a>,
        crate::ast::shared::expr::PositionalParam<'a>,
        crate::ast::shared::expr::InContent<'a>,
        crate::ast::shared::expr::ArrayElements<'a>,
        crate::ast::shared::expr::FunctionTypedLiteralTail<'a>,
        crate::ast::shared::expr::NumericType<'a>,
        crate::ast::shared::expr::DecimalTypeName,
        crate::ast::shared::expr::CharacterTypeName,
        crate::ast::dml::select::ValuesBody<'a>,
        crate::ast::dml::select::AsAlias<'a>,
        crate::ast::dml::select::TableAliasWithAs<'a>,
        crate::ast::dml::select::PlainTableAliasWithAs<'a>,
        crate::ast::dml::select::FuncTableAliasWithAs<'a>,
        crate::ast::dml::update::UpdateTableAliasWithAs<'a>,
        crate::ast::dml::delete::DeleteAsAlias<'a>,
        crate::ast::dml::select::JoinType,
        crate::ast::dml::select::SelectAllTargets<'a>,
        crate::ast::dml::select::ColNameTableName,
        crate::ast::dml::select::KeywordFuncName,
        crate::ast::utility::analyze::AnalyzeOption<'a>,
        crate::ast::utility::analyze::AnalyzeOptionValue<'a>,
        crate::ast::utility::vacuum::VacuumOption<'a>,
        crate::ast::dml::select::FetchFirstClause<'a>,
        crate::ast::dml::select::SignedFetchConst<'a>,
        crate::ast::dml::select::OffsetRows<'a>,
        crate::ast::dml::select::WhereCurrentOf<'a>,
        crate::ast::dml::values::SetQuantifier,
        crate::ast::dml::values::Subquery<'a>,
        crate::ast::dml::values::QueryBody<'a>,
        crate::ast::dml::values::SelectClause<'a>,
        crate::ast::dml::values::SelectWithParens<'a>,
        crate::ast::session::set_reset::GenericSetRest<'a>,
        crate::ast::session::set_reset::SetSep,
        crate::ast::session::set_reset::SetRoleTarget<'a>,
        crate::ast::session::set_reset::SetSessionAuthTarget<'a>,
        crate::ast::session::set_reset::SetTimeZoneTarget<'a>,
        crate::ast::session::set_reset::SetSchemaStmt<'a>,
        crate::ast::session::set_reset::SetNamesEncoding<'a>,
        crate::ast::cursor::declare::DeclareStmt<'a>,
        crate::ast::cursor::fetch::FetchSource,
        crate::ast::cursor::fetch::FetchStmt<'a>,
        crate::ast::cursor::fetch::MoveStmt<'a>,
        crate::ast::cursor::fetch::CloseTarget<'a>,
        crate::ast::tcl::prepared::PrepareStandardBody<'a>,
        crate::ast::tcl::prepared::PrepareTransactionBody<'a>,
        crate::ast::tcl::prepared::ExecuteStmt<'a>,
        crate::ast::tcl::prepared::DeallocateTarget<'a>,
        crate::ast::tcl::savepoint::SavepointStmt<'a>,
        crate::ast::tcl::savepoint::ReleaseStmt<'a>,
        crate::ast::tcl::transaction::RollbackToClause<'a>,
        crate::ast::tcl::transaction::PreparedGid<'a>,
        crate::ast::tcl::transaction::AbortStmt,
        crate::ast::tcl::transaction::EndStmt,
        crate::ast::tcl::transaction::TransactionChain,
        crate::ast::tcl::transaction::WorkOrTransaction,
        crate::ast::tcl::prepared::DeallocateStmt<'a>,
        crate::ast::dml::select::LimitOffsetClause<'a>,
        crate::ast::dml::select::LimitLockingClause<'a>,
        crate::ast::ddl::role::DropGroupStmt<'a>,
        crate::ast::ddl::role::DropUserStmt<'a>,
        crate::ast::ddl::role::TempModifier,
        crate::ast::ddl::sequence::CreatePersistence,
        crate::ast::utility::analyze::AnalyzeKeyword,
        crate::ast::ddl::function::TableColumn<'a>,
        crate::ast::ddl::rule::RuleActionStmt<'a>,
        crate::ast::ddl::rule::RuleWithBody<'a>,
        crate::ast::ddl::trigger::FunctionOrProcedure,
        crate::ast::shared::expr::TypePrecision<'a>,
        crate::ast::shared::names::InheritedRelation<'a>,
        crate::ast::utility::truncate::TruncateStmt<'a>,
        crate::tokens::ColId<'a>,
        crate::tokens::ColLabel<'a>,
        crate::tokens::BareColLabel<'a>,
        crate::tokens::NonReservedWord<'a>,
        crate::tokens::RoleSpecWord<'a>,
        crate::tokens::type_function_name<'a>,
        crate::tokens::table_function_name<'a>,
        crate::tokens::type_name_ident<'a>,
        crate::tokens::literal::Ident<'a>,
        crate::tokens::literal::IdentOnly<'a>,
        crate::tokens::literal::AliasName<'a>,
        crate::tokens::literal::RelationAliasName<'a>,
        crate::tokens::literal::SelectBareAliasName<'a>,
        crate::tokens::literal::WindowRefNameIdent<'a>,
        crate::tokens::literal::CreateDbOptWord<'a>,
        crate::tokens::literal::ExtractFieldWord<'a>,
        crate::tokens::UnicodeIdent<'a>,
    ],
    error = Infallible,
    event = crate::__RecursaVisitEvent,
)]
struct Walk<'w> {
    index: NodeIndex<'w>,
    tokens: Vec<Token<'w>>,
    /// The first token that is not yet written.
    next: usize,
    /// The root, and one frame for each list item around the current node.
    frames: Vec<Frame>,
    /// The number of type modifier lists around the current node. Their values are part of the
    /// type, not constants.
    type_modifiers: usize,
}

type Flow = ControlFlow<VisitBreak<Infallible>>;

const CONTINUE: Flow = ControlFlow::Continue(());
const SKIP_CHILDREN: Flow = ControlFlow::Break(VisitBreak::SkipChildren);

impl Walk<'_> {
    /// The tokens of a node. A spanned parse has a span for every node that holds a token.
    fn tokens_of<T: ExplorerNode + ?Sized>(&self, node: &T) -> Range<usize> {
        let Some(span) = self.index.span(node) else {
            debug_assert!(false, "a node with no span");
            return self.next..self.next;
        };
        let span = span.range();
        let at = |offset| self.tokens.partition_point(|token| token.start < offset);
        at(span.start)..at(span.end)
    }

    fn frame(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("the root frame")
    }

    /// Writes the tokens before `end` that are not yet written.
    fn write_to(&mut self, end: usize) {
        let frame = self.frames.last_mut().expect("the root frame");
        while self.next < end {
            let token = &self.tokens[self.next];
            match &token.edit {
                Edit::Keep => frame.token(token.kind, token.text),
                Edit::Drop => {}
                Edit::Constant => frame.constant(),
                Edit::SessionName => frame.element(Tag::SessionName, b""),
                Edit::Name(name) => frame.element(Tag::Name, name.as_bytes()),
                Edit::Words(words) => {
                    for word in words.split(' ') {
                        frame.element(Tag::Word, word.as_bytes());
                    }
                }
            }
            self.next += 1;
        }
    }

    /// Puts one edit in the place of a range of tokens.
    fn replace(&mut self, tokens: Range<usize>, edit: Edit) {
        let first = tokens.start;
        for token in &mut self.tokens[tokens] {
            token.edit = Edit::Drop;
        }
        if let Some(token) = self.tokens.get_mut(first) {
            token.edit = edit;
        }
    }

    fn drop_token(&mut self, token: usize) {
        self.replace(token..token + 1, Edit::Drop);
    }

    fn drop_first_token<T: ExplorerNode + ?Sized>(&mut self, node: &T) {
        let first = self.tokens_of(node).start;
        self.drop_token(first);
    }

    fn drop_second_token<T: ExplorerNode + ?Sized>(&mut self, node: &T) {
        let first = self.tokens_of(node).start;
        self.drop_token(first + 1);
    }

    fn replace_first_token<T: ExplorerNode + ?Sized>(&mut self, node: &T, word: &'static str) {
        let first = self.tokens_of(node).start;
        self.replace(first..first + 1, Edit::Words(word));
    }

    fn replace_second_token<T: ExplorerNode + ?Sized>(&mut self, node: &T, word: &'static str) {
        let first = self.tokens_of(node).start;
        self.replace(first + 1..first + 2, Edit::Words(word));
    }

    /// Drops the first and the last token of a node: its parentheses.
    fn drop_delimiters<T: ExplorerNode + ?Sized>(&mut self, node: &T) {
        let tokens = self.tokens_of(node);
        self.drop_token(tokens.start);
        self.drop_token(tokens.end - 1);
    }

    fn constant<T: ExplorerNode + ?Sized>(&mut self, node: &T) {
        let tokens = self.tokens_of(node);
        self.replace(tokens, Edit::Constant);
    }

    /// Replaces the name of a session object. [`Self::name`] keeps this edit when the walk comes
    /// to the name node.
    fn session_name<T: ExplorerNode + ?Sized>(&mut self, name: &T) {
        let tokens = self.tokens_of(name);
        self.replace(tokens, Edit::SessionName);
    }

    /// An identifier node: `text` is a name also when it is spelled as a keyword.
    fn name<T: ExplorerNode + ?Sized>(&mut self, node: &T, name: String) {
        let tokens = self.tokens_of(node);
        if self.tokens[tokens.start].edit == Edit::Keep {
            self.replace(tokens, Edit::Name(name));
        }
    }

    fn open<T: ExplorerNode + ?Sized>(&mut self, node: &T) {
        let start = self.tokens_of(node).start;
        self.write_to(start);
        self.frame().element(Tag::Open, b"");
    }

    fn close<T: ExplorerNode + ?Sized>(&mut self, node: &T) {
        let end = self.tokens_of(node).end;
        self.write_to(end);
        self.frame().element(Tag::Close, b"");
    }

    /// Writes two adjacent nodes, the second one first.
    fn swapped<'a, A, B>(&mut self, first: &A, second: &B) -> Flow
    where
        A: ExplorerNode + Visit<Events = crate::__RecursaVisitEvents<'a>>,
        B: ExplorerNode + Visit<Events = crate::__RecursaVisitEvents<'a>>,
    {
        let first_tokens = self.tokens_of(first);
        let second_tokens = self.tokens_of(second);
        self.write_to(first_tokens.start);
        self.next = second_tokens.start;
        second.visit(self)?;
        self.write_to(second_tokens.end);
        self.next = first_tokens.start;
        first.visit(self)?;
        self.write_to(first_tokens.end);
        self.next = second_tokens.end;
        SKIP_CHILDREN
    }

    /// Writes the items of a list, without the repeats of an item that holds a constant.
    fn items<'n, 'a: 'n, T>(&mut self, items: impl IntoIterator<Item = &'n T>) -> Flow
    where
        T: ExplorerNode + Visit<Events = crate::__RecursaVisitEvents<'a>> + 'n,
    {
        let mut previous = None;
        for item in items {
            let tokens = self.tokens_of(item);
            // The first item has the head of the list before it, and each other item a comma.
            if previous.is_none() {
                self.write_to(tokens.start);
            } else {
                self.next = tokens.start;
            }
            self.frames.push(Frame::new());
            item.visit(self)?;
            self.write_to(tokens.end);
            let frame = self.frames.pop().expect("the frame of the item");
            let hash = frame.hasher.finish();
            if frame.holds_constant {
                self.frame().holds_constant = true;
            }
            if !(frame.holds_constant && previous == Some(hash)) {
                self.frame()
                    .element(Tag::Item, format!("{hash:016x}").as_bytes());
            }
            previous = Some(hash);
        }
        SKIP_CHILDREN
    }
}

/// Whether PostgreSQL makes a number constant of the expression. `doNegate` (gram.y) folds a
/// minus sign into the constant after it.
fn is_number(expr: &Expr<'_>) -> bool {
    match expr {
        Expr::IntegerLit(_) | Expr::NumericLit(_) => true,
        Expr::Neg(operand) => is_number(operand),
        Expr::Parenthesized(inner) => inner.indirection.is_none() && is_number(&inner.expr),
        _ => false,
    }
}

/// Whether the expression is a constant or a parameter, with no parentheses around it.
fn is_constant(expr: &Expr<'_>) -> bool {
    match expr {
        Expr::StringLit(_)
        | Expr::EscapeStringLit(_)
        | Expr::UnicodeStringLit(_)
        | Expr::DollarStringLit(_)
        | Expr::BitStringLit(_)
        | Expr::HexStringLit(_)
        | Expr::BoolTrue
        | Expr::BoolFalse
        | Expr::Null => true,
        Expr::PositionalParam(param) => param.indirection.is_none(),
        Expr::Parenthesized(_) => false,
        _ => is_number(expr),
    }
}

/// The string of a typed literal, such as `date '2026-01-01'`. PostgreSQL makes the same tree of
/// it as of `'2026-01-01'::date`.
fn typed_literal<'e, 'a>(expr: &'e Expr<'a>) -> Option<&'e Sconst<'a>> {
    let call = |tail: &'e FunctionCallTail<'a>| match tail {
        FunctionCallTail::TypedLiteral(literal) => Some(&literal.value),
        FunctionCallTail::Call(_) => None,
    };
    match expr {
        Expr::TimestampLit(literal) => Some(&literal.value),
        Expr::TimeLit(literal) => Some(&literal.value),
        Expr::IntervalLit(literal) => Some(match &literal.form {
            IntervalLitForm::Qualified(form) => &form.value,
            IntervalLitForm::Precision(form) => &form.value,
        }),
        Expr::CastFunc(literal) => Some(match &**literal {
            TypeCastFunc::Fixed(literal) => &literal.value,
            #[cfg(feature = "since-pg17")]
            TypeCastFunc::Json(literal) => &literal.value,
            TypeCastFunc::Named(literal) => &literal.value,
        }),
        Expr::Func(function) => call(&function.tail),
        Expr::QualRef(reference) => match &reference.path {
            QualifiedPath::Attrs(attrs) => match attrs.tail.as_ref()? {
                QualifiedTail::TypedLiteral(value) => Some(value),
                QualifiedTail::Call(tail) => call(tail),
                QualifiedTail::Star(_) | QualifiedTail::Subscripted(_) => None,
            },
            QualifiedPath::Star(_) => None,
        },
        _ => None,
    }
}

/// Whether the expression is only parentheses around another one.
fn is_redundant(expr: &Expr<'_>) -> bool {
    matches!(expr, Expr::Parenthesized(inner) if inner.indirection.is_none())
}

impl Visitor<Expr<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, expr: &Expr<'_>) -> Flow {
        if is_redundant(expr) {
            self.drop_delimiters(expr);
            return CONTINUE;
        }
        if self.type_modifiers == 0 && is_constant(expr) {
            self.constant(expr);
            return SKIP_CHILDREN;
        }
        self.open(expr);
        let tokens = self.tokens_of(expr);
        if let Some(value) = typed_literal(expr) {
            let value = self.tokens_of(value);
            self.replace(value, Edit::Drop);
            self.frame().constant();
            self.frame().element(Tag::Word, b"::");
        }
        match expr {
            Expr::CastCall(cast) => {
                // `CAST ( value AS type )` is `value :: type`.
                let value = self.tokens_of(&*cast.inner.value);
                self.replace(tokens.start..value.start, Edit::Drop);
                self.replace(value.end..value.end + 1, Edit::Words("::"));
                self.drop_token(tokens.end - 1);
            }
            Expr::Notnull(_) => {
                self.replace(tokens.end - 1..tokens.end, Edit::Words("IS NOT NULL"));
            }
            Expr::Isnull(_) => {
                self.replace(tokens.end - 1..tokens.end, Edit::Words("IS NULL"));
            }
            _ => {}
        }
        CONTINUE
    }

    fn exit(&mut self, expr: &Expr<'_>) -> Flow {
        if !is_redundant(expr) && !(self.type_modifiers == 0 && is_constant(expr)) {
            self.close(expr);
        }
        CONTINUE
    }
}

impl Visitor<FunctionTypedLiteralTail<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, _: &FunctionTypedLiteralTail<'_>) -> Flow {
        self.type_modifiers += 1;
        CONTINUE
    }

    fn exit(&mut self, _: &FunctionTypedLiteralTail<'_>) -> Flow {
        self.type_modifiers -= 1;
        CONTINUE
    }
}

impl Visitor<TypePrecision<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, modifiers: &TypePrecision<'_>) -> Flow {
        // A number is only its tokens, with its sign.
        let is_number = |modifier: &&Expr<'_>| match modifier {
            Expr::Pos(operand) => is_number(operand),
            _ => is_number(modifier),
        };
        for modifier in modifiers
            .args
            .iter()
            .filter(|modifier| !is_number(modifier))
        {
            self.type_modifiers += 1;
            modifier.visit(self)?;
            self.type_modifiers -= 1;
        }
        SKIP_CHILDREN
    }
}

impl Visitor<InContent<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, content: &InContent<'_>) -> Flow {
        match content {
            InContent::Exprs(items) => self.items(items.iter()),
            InContent::Subquery(_) => CONTINUE,
        }
    }
}

impl Visitor<ArrayElements<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, elements: &ArrayElements<'_>) -> Flow {
        match elements {
            ArrayElements::Nested(items) => self.items(items.iter()),
            ArrayElements::Exprs(items) => self.items(items.iter()),
        }
    }
}

impl Visitor<ValuesBody<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, values: &ValuesBody<'_>) -> Flow {
        self.items(values.rows.iter())
    }
}

/// A query has the marks of its parts, so its parentheses add nothing. `Subquery` has them for
/// its `WITH`, `QueryBody` for its `ORDER BY` and its other tails, and `SelectClause` for a
/// `SELECT` or a set operation.
impl Visitor<Subquery<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, query: &Subquery<'_>) -> Flow {
        if query.with.is_some() {
            self.open(query);
        }
        CONTINUE
    }

    fn exit(&mut self, query: &Subquery<'_>) -> Flow {
        if query.with.is_some() {
            self.close(query);
        }
        CONTINUE
    }
}

fn has_tail(query: &QueryBody<'_>) -> bool {
    query.order_by.is_some() || query.limit_locking.is_some()
}

impl Visitor<QueryBody<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, query: &QueryBody<'_>) -> Flow {
        if has_tail(query) {
            self.open(query);
        }
        CONTINUE
    }

    fn exit(&mut self, query: &QueryBody<'_>) -> Flow {
        if has_tail(query) {
            self.close(query);
        }
        CONTINUE
    }
}

impl Walk<'_> {
    /// Visits the query of a rule action. It has no marks of its own, because the action ends it.
    fn rule_query(&mut self, query: &QueryBody<'_>) -> Flow {
        query.clause.visit(self)?;
        if let Some(order_by) = &query.order_by {
            order_by.visit(self)?;
        }
        if let Some(tail) = &query.limit_locking {
            tail.visit(self)?;
        }
        SKIP_CHILDREN
    }
}

/// `DO (SELECT 1)` keeps its parentheses, as the list of actions `DO (SELECT 1;)` does.
impl Visitor<RuleActionStmt<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, action: &RuleActionStmt<'_>) -> Flow {
        let RuleActionStmt::Query(query) = action else {
            return CONTINUE;
        };
        match &query.clause {
            SelectClause::Parens(inner) if !has_tail(query) => {
                if let Some(with) = &inner.inner.with {
                    with.visit(self)?;
                }
                self.rule_query(&inner.inner.body)
            }
            _ => self.rule_query(query),
        }
    }
}

impl Visitor<RuleWithBody<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, body: &RuleWithBody<'_>) -> Flow {
        match body {
            RuleWithBody::Query(query) => self.rule_query(query),
            _ => CONTINUE,
        }
    }
}

impl Visitor<SelectClause<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, clause: &SelectClause<'_>) -> Flow {
        if !matches!(clause, SelectClause::Parens(_)) {
            self.open(clause);
        }
        CONTINUE
    }

    fn exit(&mut self, clause: &SelectClause<'_>) -> Flow {
        if !matches!(clause, SelectClause::Parens(_)) {
            self.close(clause);
        }
        CONTINUE
    }
}

/// PostgreSQL keeps no order between `LIMIT` and `OFFSET`, so the hash reads `LIMIT` first.
impl Visitor<LimitOffsetClause<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, clause: &LimitOffsetClause<'_>) -> Flow {
        match clause {
            LimitOffsetClause::OffsetLimit(clause) => match &clause.limit {
                Some(limit) => self.swapped(&clause.offset, &**limit),
                None => CONTINUE,
            },
            LimitOffsetClause::LimitOffset(_) => CONTINUE,
        }
    }
}

/// As for `LIMIT` and `OFFSET`: the hash reads `FOR UPDATE` last.
impl Visitor<LimitLockingClause<'_>> for Walk<'_> {
    type Error = Infallible;

    fn enter(&mut self, clause: &LimitLockingClause<'_>) -> Flow {
        match clause {
            LimitLockingClause::LockingFirst(clause) => match &clause.limit_offset {
                Some(limit) => self.swapped(&clause.locking, &**limit),
                None => CONTINUE,
            },
            LimitLockingClause::LimitFirst(_) => CONTINUE,
        }
    }
}

/// Implements [`Visitor`] for a node whose hook only marks tokens.
macro_rules! mark {
    ($($node:ty => |$walk:ident, $value:ident| $mark:expr;)+) => {$(
        impl Visitor<$node> for Walk<'_> {
            type Error = Infallible;

            fn enter(&mut self, $value: &$node) -> Flow {
                let $walk = self;
                $mark;
                CONTINUE
            }
        }
    )+};
}

mark! {
    SelectWithParens<'_> => |walk, query| walk.drop_delimiters(query);
    PositionalParam<'_> => |walk, param| {
        let first = walk.tokens_of(param).start;
        walk.replace(first..first + 1, Edit::Constant);
    };

    // Optional words.
    AsAlias<'_> => |walk, alias| walk.drop_first_token(alias);
    TableAliasWithAs<'_> => |walk, alias| walk.drop_first_token(alias);
    PlainTableAliasWithAs<'_> => |walk, alias| walk.drop_first_token(alias);
    UpdateTableAliasWithAs<'_> => |walk, alias| walk.drop_first_token(alias);
    DeleteAsAlias<'_> => |walk, alias| walk.drop_first_token(alias);
    FuncTableAliasWithAs<'_> => |walk, alias| {
        if matches!(alias.body, FuncTableAliasAfterAs::Named(_)) {
            walk.drop_first_token(alias);
        }
    };
    SelectAllTargets<'_> => |walk, targets| walk.drop_first_token(targets);
    SetQuantifier => |walk, quantifier| {
        if matches!(quantifier, SetQuantifier::Distinct) {
            walk.drop_first_token(quantifier);
        }
    };
    InheritedRelation<'_> => |walk, relation| {
        if relation.star {
            let last = walk.tokens_of(relation).end - 1;
            walk.drop_token(last);
        }
    };
    FetchSource => |walk, source| walk.drop_first_token(source);
    WorkOrTransaction => |walk, work| walk.drop_first_token(work);
    TransactionChain => |walk, chain| {
        if matches!(chain, TransactionChain::NoChain) {
            let tokens = walk.tokens_of(chain);
            walk.replace(tokens, Edit::Drop);
        }
    };
    DeallocateStmt<'_> => |walk, deallocate| {
        if deallocate.prepare {
            walk.drop_second_token(deallocate);
        }
    };
    TruncateStmt<'_> => |walk, truncate| {
        let second = walk.tokens_of(truncate).start + 1;
        if walk.tokens[second].kind == crate::TokenKind::TABLE {
            walk.drop_token(second);
        }
    };

    // Words that are the same in PostgreSQL's grammar.
    SetSep => |walk, separator| walk.replace_first_token(separator, "TO");
    EndStmt => |walk, end| walk.replace_first_token(end, "COMMIT");
    AbortStmt => |walk, abort| walk.replace_first_token(abort, "ROLLBACK");
    DropGroupStmt<'_> => |walk, drop| walk.replace_second_token(drop, "ROLE");
    DropUserStmt<'_> => |walk, drop| walk.replace_second_token(drop, "ROLE");
    FunctionOrProcedure => |walk, word| walk.replace_first_token(word, "FUNCTION");
    TempModifier => |walk, word| walk.replace_first_token(word, "TEMP");
    CreatePersistence => |walk, word| {
        if !matches!(word, CreatePersistence::Temp | CreatePersistence::Unlogged) {
            let tokens = walk.tokens_of(word);
            walk.replace(tokens, Edit::Words("TEMP"));
        }
    };
    // These types are keywords in a column, and names in a parameter.
    TableColumn<'_> => |walk, column| {
        if let FunctionType::Identifier(name) = &column.type_name.value
            && matches!(name.rest, FunctionIdentifierTypeRest::Plain(_))
            && let type_function_name::Text(_) = &name.first
        {
            let word = ["BOOL", "SERIAL", "TEXT", "UNKNOWN"]
                .into_iter()
                .find(|word| name.first.text().eq_ignore_ascii_case(word));
            if let Some(word) = word {
                walk.replace_first_token(&name.first, word);
            }
        }
    };
    AnalyzeKeyword => |walk, word| walk.replace_first_token(word, "ANALYZE");
    JoinType => |walk, join| {
        let words = match join {
            JoinType::LeftOuter | JoinType::Left => "LEFT JOIN",
            JoinType::RightOuter | JoinType::Right => "RIGHT JOIN",
            JoinType::FullOuter | JoinType::Full => "FULL JOIN",
            JoinType::Inner | JoinType::Plain => "JOIN",
        };
        let tokens = walk.tokens_of(join);
        walk.replace(tokens, Edit::Words(words));
    };

    // `FETCH FIRST n ROWS ONLY` is `LIMIT n`, and with no `n` it is `LIMIT 1`.
    FetchFirstClause<'_> => |walk, fetch| {
        let tokens = walk.tokens_of(fetch);
        walk.replace(tokens.start..tokens.start + 2, Edit::Words("LIMIT"));
        let (rows, mode) = match &fetch.body {
            FetchFirstBody::NoCount(body) => {
                let rows = walk.tokens_of(&body.row_or_rows);
                walk.replace(rows, Edit::Constant);
                (None, &body.mode)
            }
            FetchFirstBody::WithCount(body) => (Some(&body.row_or_rows), &body.mode),
        };
        if let Some(rows) = rows {
            walk.drop_first_token(rows);
        }
        if matches!(mode, FetchMode::Only) {
            walk.drop_first_token(mode);
        }
    };
    SignedFetchConst<'_> => |walk, count| {
        let tokens = walk.tokens_of(count);
        match count {
            SignedFetchConst::Neg(_) => walk.replace(tokens, Edit::Constant),
            SignedFetchConst::Pos(_) => walk.replace(tokens.start + 1..tokens.end, Edit::Constant),
        }
    };
    OffsetRows<'_> => |walk, offset| walk.drop_first_token(&offset.row_or_rows);

    // The spellings of one built-in type.
    NumericType<'_> => |walk, name| {
        let words = match name {
            NumericType::Integer => "INT",
            NumericType::DoublePrecision => "FLOAT",
            _ => return CONTINUE,
        };
        let tokens = walk.tokens_of(name);
        walk.replace(tokens, Edit::Words(words));
    };
    DecimalTypeName => |walk, name| {
        let tokens = walk.tokens_of(name);
        walk.replace(tokens, Edit::Words("NUMERIC"));
    };
    CharacterTypeName => |walk, name| {
        let words = match name {
            CharacterTypeName::NationalCharacterVarying
            | CharacterTypeName::NationalCharVarying
            | CharacterTypeName::CharacterVarying
            | CharacterTypeName::CharVarying
            | CharacterTypeName::NcharVarying
            | CharacterTypeName::Varchar => "VARCHAR",
            CharacterTypeName::NationalCharacter
            | CharacterTypeName::NationalChar
            | CharacterTypeName::Character
            | CharacterTypeName::Char
            | CharacterTypeName::Nchar => "CHAR",
        };
        let tokens = walk.tokens_of(name);
        walk.replace(tokens, Edit::Words(words));
    };

    // The values of SET.
    GenericSetRest<'_> => |walk, rest| {
        if let GenericSetValue::List(values) = &rest.value {
            for value in values.iter() {
                walk.constant(value);
            }
        }
    };
    SetRoleTarget<'_> => |walk, target| walk.constant(target);
    SetSchemaStmt<'_> => |walk, schema| walk.constant(&schema.name);
    SetSessionAuthTarget<'_> => |walk, target| {
        if !matches!(target, SetSessionAuthTarget::Default) {
            walk.constant(target);
        }
    };
    SetNamesEncoding<'_> => |walk, encoding| {
        if matches!(encoding, SetNamesEncoding::Name(_)) {
            walk.constant(encoding);
        }
    };
    SetTimeZoneTarget<'_> => |walk, zone| match zone {
        SetTimeZoneTarget::Local | SetTimeZoneTarget::Default => {}
        SetTimeZoneTarget::IntervalPrecision(interval) => walk.constant(&interval.value),
        SetTimeZoneTarget::Interval(interval) => walk.constant(&interval.value),
        SetTimeZoneTarget::Number(_)
        | SetTimeZoneTarget::String(_)
        | SetTimeZoneTarget::Ident(_) => walk.constant(zone),
    };

    // The names of session objects.
    DeclareStmt<'_> => |walk, declare| walk.session_name(&declare.name);
    FetchStmt<'_> => |walk, fetch| walk.session_name(&fetch.cursor);
    MoveStmt<'_> => |walk, fetch| walk.session_name(&fetch.cursor);
    WhereCurrentOf<'_> => |walk, current| walk.session_name(&current.cursor);
    CloseTarget<'_> => |walk, target| {
        if let CloseTarget::Cursor(name) = target {
            walk.session_name(name);
        }
    };
    PrepareStandardBody<'_> => |walk, prepare| walk.session_name(&prepare.name);
    PrepareTransactionBody<'_> => |walk, prepare| walk.session_name(&prepare.gid);
    PreparedGid<'_> => |walk, prepared| walk.session_name(&prepared.gid);
    ExecuteStmt<'_> => |walk, execute| walk.session_name(&execute.name);
    DeallocateTarget<'_> => |walk, target| {
        if let DeallocateTarget::Name(name) = target {
            walk.session_name(name);
        }
    };
    SavepointStmt<'_> => |walk, savepoint| walk.session_name(&savepoint.name);
    ReleaseStmt<'_> => |walk, release| {
        walk.session_name(&release.name);
        if release.savepoint {
            walk.drop_second_token(release);
        }
    };
    RollbackToClause<'_> => |walk, rollback| {
        walk.session_name(&rollback.name);
        if rollback.savepoint {
            walk.drop_second_token(rollback);
        }
    };

    // The words of a parenthesised option list are names, `ANALYZE` and `TRUE`
    // among them.
    VacuumOption<'_> => |walk, option| {
        walk.name(&option.name, folded(option.name.text()).into_owned());
    };
    AnalyzeOption<'_> => |walk, option| {
        walk.name(&option.name, folded(option.name.text()).into_owned());
    };
    AnalyzeOptionValue<'_> => |walk, value| match value {
        AnalyzeOptionValue::True => walk.name(value, "true".to_owned()),
        AnalyzeOptionValue::False => walk.name(value, "false".to_owned()),
        AnalyzeOptionValue::On => walk.name(value, "on".to_owned()),
        AnalyzeOptionValue::String(_)
        | AnalyzeOptionValue::Number(_)
        | AnalyzeOptionValue::Name(_) => {}
    };

    // A table whose name is a keyword.
    ColNameTableName => |walk, table| {
        let first = walk.tokens_of(table).start;
        let name = folded(walk.tokens[first].text).into_owned();
        walk.name(table, name);
    };
    // A function in FROM whose name is a keyword. `current_schema` and
    // `collation` stay keywords here, so that their fingerprints don't change.
    KeywordFuncName => |walk, function| {
        if !matches!(
            function,
            KeywordFuncName::CurrentSchema | KeywordFuncName::Collation
        ) {
            walk.name(function, function.as_str().to_owned());
        }
    };
    UnicodeIdent<'_> => |walk, name| {
        if let Ok(folded) = name.folded() {
            walk.name(name, folded.name.into_owned());
        }
    };
}

/// The identifier nodes. `U&"..."` has its own node, which holds the escape character.
macro_rules! names {
    ($($node:ident)+) => {
        mark! {$(
            $node<'_> => |walk, name| {
                if !matches!(name, $node::Unicode(_)) {
                    walk.name(name, folded(name.text()).into_owned());
                }
            };
        )+}
    };
}

names! {
    ColId ColLabel BareColLabel NonReservedWord RoleSpecWord
    type_function_name table_function_name type_name_ident
    Ident IdentOnly AliasName RelationAliasName SelectBareAliasName WindowRefNameIdent
    CreateDbOptWord ExtractFieldWord
}
