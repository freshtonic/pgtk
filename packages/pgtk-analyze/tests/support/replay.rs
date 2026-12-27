//! Running and comparing corpus files.
//!
//! [`execute_file`] runs a file to move a database's state forward, the way
//! pg_regress runs it, in a fresh session. [`replay_file`] does the same in a
//! fresh session but also asks the Oracle and the Subject about every
//! statement first and compares their answers:
//!
//! 1. Skip it when it is not server SQL.
//! 2. If the Subject wants it, reload the Catalog if a statement since the
//!    last load may have changed it, and read the search path. In a failed
//!    transaction the server answers no query, and no answer depends on the
//!    Catalog, so the harness reads neither.
//! 3. Ask the Oracle (Parse and Describe) and the Subject the same question.
//! 4. Compare, then run the statement.
//! 5. Fold the Session Effect of a statement the server accepted into the
//!    Session the next statement is analysed against.

use std::fmt::Write as _;

use pgtk_analyze::{Cursor, PreparedStatement, ResultDescriptor, SessionEffect, TypeRef};
use pgtk_catalog::Catalog;
use pgtk_sql::ast::Statement;

use super::corpus::ItemKind;
use super::known::KnownDivergence;
use super::literals::OracleLiterals;
use super::oracle::{Executed, Oracle, OracleOutcome, Server, SessionSettings};
use super::plan::PlannedFile;
use super::subject::{Subject, SubjectOutcome};

/// The Session the harness keeps for the file it replays, so that EXECUTE,
/// FETCH and SHOW of a placeholder can be compared.
type AnalysisSession = pgtk_analyze::Session;

/// The cause of a known divergence that a check of the literals removes.
const LITERAL_TEXT: &str = "literal-text";

/// Why a statement was not compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// A psql submission that is not server SQL: a variable that is not set,
    /// or an unknown meta-command.
    NotAStatement,
    /// The Oracle gave no answer, because its session ended.
    NoAnswer,
    /// The Catalog could not be loaded from the Oracle's session.
    CatalogUnavailable,
}

/// The result of comparing one statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Skipped(SkipReason),
    Unsupported,
    Agree,
    /// The answers differ as a pin of the known divergences records.
    KnownDivergence,
    Disagree,
}

/// The counts for one file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub items: usize,
    pub skipped: usize,
    pub skipped_not_a_statement: usize,
    pub skipped_no_answer: usize,
    pub skipped_catalog_unavailable: usize,
    pub unsupported: usize,
    pub agree: usize,
    pub known_divergence: usize,
    pub disagree: usize,
}

impl Counts {
    fn record(&mut self, verdict: &Verdict) {
        self.items += 1;
        match verdict {
            Verdict::Skipped(reason) => {
                self.skipped += 1;
                match reason {
                    SkipReason::NotAStatement => self.skipped_not_a_statement += 1,
                    SkipReason::NoAnswer => self.skipped_no_answer += 1,
                    SkipReason::CatalogUnavailable => self.skipped_catalog_unavailable += 1,
                }
            }
            Verdict::Unsupported => self.unsupported += 1,
            Verdict::Agree => self.agree += 1,
            Verdict::KnownDivergence => self.known_divergence += 1,
            Verdict::Disagree => self.disagree += 1,
        }
    }
}

/// The counts for one file plus a human-readable report of every
/// disagreement.
#[derive(Debug)]
pub struct FileResult {
    pub counts: Counts,
    pub report: String,
    pub catalog_loads: usize,
    /// The pinned divergences of the file that did not occur.
    pub stale: Vec<KnownDivergence>,
}

/// What the replay needs to know about a statement's syntax.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    /// Running it leaves the catalog as it was.
    pub keeps_catalog: bool,
    /// The harness may run it.
    pub runnable: bool,
    /// It is, or embeds, a query that Analysis would resolve.
    pub has_query: bool,
    /// It opens a transaction block.
    pub begins_transaction: bool,
    /// It ends a transaction by rolling it back.
    pub rolls_back: bool,
    /// It loads a shared library, which deletes the placeholders in the
    /// extension's namespace.
    pub loads_library: bool,
    /// It reads a cursor by name.
    pub reads_cursor: bool,
}

impl Shape {
    /// A text that `pgtk-sql` rejects. The server is expected to reject it
    /// too, so running it changes nothing but the state of the transaction.
    pub const UNPARSED: Self = Self {
        keeps_catalog: true,
        runnable: true,
        has_query: false,
        begins_transaction: false,
        rolls_back: false,
        loads_library: false,
        reads_cursor: false,
    };
}

/// Parse one statement with `pgtk-sql`, dropping its terminator, the way
/// `pgtk-sql`'s own harness does. `None` when `pgtk-sql` rejects it.
pub fn parse(sql: &str) -> Option<Shape> {
    let lexed = pgtk_sql::lex(sql);
    if lexed.errors().next().is_some() {
        return None;
    }
    let terminator = lexed
        .tokens()
        .last()
        .filter(|token| token.kind() == pgtk_sql::TokenKind::SEMI)
        .map(|token| token.span());
    let lexed = match terminator {
        None => lexed,
        Some(terminator) => {
            let mut builder = pgtk_sql::LexBuilder::new(sql);
            for token in lexed.tokens() {
                if token.span() != terminator {
                    builder.append(token.kind(), token.span()).ok()?;
                }
            }
            builder.finish()
        }
    };
    let mut input = lexed.input();
    let parsed = Statement::parse_without_spans(&mut input).ok()?;
    if !input.is_eof() {
        return None;
    }
    let statement = parsed.ast();
    Some(Shape {
        keeps_catalog: keeps_catalog(statement),
        runnable: runnable(statement),
        has_query: has_query(statement),
        begins_transaction: matches!(
            statement,
            Statement::Begin(_) | Statement::StartTransaction(_)
        ),
        rolls_back: matches!(statement, Statement::Rollback(_) | Statement::Abort(_)),
        loads_library: matches!(statement, Statement::Load(_)),
        reads_cursor: matches!(statement, Statement::Fetch(_) | Statement::Move(_)),
    })
}

/// The statements of one psql submission, in order.
///
/// psql sends a query buffer as one query string, and the string can hold
/// more than one statement (`\;`, or a variable whose value holds a `;`).
/// The Oracle is asked about one statement at a time (a Parse and a
/// Describe take one), so the harness splits the string. A `;` inside a
/// statement, as in a `BEGIN ATOMIC` body, is no split: each statement is the
/// shortest run of tokens up to a `;` that `pgtk-sql` parses as one
/// `Statement`. The rest of a string that does not parse is one item.
pub fn statements(sql: &str) -> Vec<String> {
    let lexed = pgtk_sql::lex(sql);
    if lexed.errors().next().is_some() {
        return vec![sql.to_owned()];
    }
    let tokens = lexed
        .tokens()
        .map(|token| (token.kind(), token.span().range()))
        .collect::<Vec<_>>();
    let mut statements = Vec::new();
    let mut from = 0;
    while from < tokens.len() {
        let start = tokens[from].1.start;
        let ends = (from..tokens.len())
            .filter(|&end| tokens[end].0 == pgtk_sql::TokenKind::SEMI)
            .collect::<Vec<_>>();
        let split = ends
            .iter()
            .copied()
            .find(|&end| parse(&sql[start..tokens[end].1.end]).is_some());
        match split {
            Some(end) => {
                statements.push(sql[start..tokens[end].1.end].to_owned());
                from = end + 1;
            }
            None => {
                statements.push(sql[start..].to_owned());
                break;
            }
        }
    }
    statements
}

/// Does running this statement leave the catalog as it was? Everything not
/// listed is treated as DDL, which is the safe direction.
fn keeps_catalog(statement: &Statement<'_>) -> bool {
    is_merge(statement)
        || matches!(
            statement,
            Statement::Query(_)
                | Statement::With(_)
                | Statement::Insert(_)
                | Statement::Update(_)
                | Statement::Delete(_)
                | Statement::Explain(_)
                | Statement::Copy(_)
                | Statement::Truncate(_)
                | Statement::Vacuum(_)
                | Statement::Analyze(_)
                | Statement::Checkpoint(_)
                | Statement::Cluster(_)
                | Statement::Reindex(_)
                | Statement::Refresh(_)
                | Statement::Comment(_)
                | Statement::SecurityLabel(_)
                | Statement::Grant(_)
                | Statement::Revoke(_)
                | Statement::Lock(_)
                | Statement::Notify(_)
                | Statement::Listen(_)
                | Statement::Unlisten(_)
                | Statement::Show(_)
                | Statement::Fetch(_)
                | Statement::Move(_)
                | Statement::Close(_)
                | Statement::Declare(_)
                | Statement::Savepoint(_)
                | Statement::Release(_)
                | Statement::Set(_)
                | Statement::Reset(_)
                | Statement::SetConstraints(_)
                | Statement::Discard(_)
                | Statement::Load(_)
                | Statement::Prepare(_)
                | Statement::Deallocate(_)
                | Statement::Execute(_)
                | Statement::Begin(_)
                | Statement::StartTransaction(_)
        )
}

/// `COPY ... FROM STDIN` would put the connection into copy mode, and every
/// other `COPY` names a file the server cannot reach. None is run.
fn runnable(statement: &Statement<'_>) -> bool {
    !matches!(statement, Statement::Copy(_))
}

/// MERGE, which the grammar has from 15.
fn is_merge(statement: &Statement<'_>) -> bool {
    #[cfg(feature = "since-pg15")]
    return matches!(statement, Statement::Merge(_));
    #[cfg(not(feature = "since-pg15"))]
    {
        let _ = statement;
        false
    }
}

/// Statements Analysis resolves: DML, and Utility Statements with a query
/// inside them.
fn has_query(statement: &Statement<'_>) -> bool {
    is_merge(statement)
        || matches!(
            statement,
            Statement::Query(_)
            | Statement::With(_)
            | Statement::Insert(_)
            | Statement::Update(_)
            | Statement::Delete(_)
            | Statement::Explain(_)
            | Statement::Declare(_)
            | Statement::Prepare(_)
            | Statement::Copy(_)
            | Statement::CreateView(_)
            | Statement::CreateMaterializedView(_)
            | Statement::CreateTable(_)
            | Statement::CreateRule(_)
            | Statement::Call(_)
            // These read the Session, and the Session holds Catalog handles,
            // so they need the same Catalog the Session was built against.
            | Statement::Execute(_)
            | Statement::Fetch(_)
            | Statement::Move(_)
        )
}

/// Compare the two answers, without the known divergences.
fn compare(oracle: &OracleOutcome, subject: &SubjectOutcome) -> Verdict {
    match (oracle, subject) {
        (_, SubjectOutcome::Unsupported(_)) => Verdict::Unsupported,
        (
            OracleOutcome::Accepted { params, columns },
            SubjectOutcome::Analysed {
                params: subject_params,
                columns: subject_columns,
            },
        ) => {
            let same_columns = columns.len() == subject_columns.len()
                && columns.iter().zip(subject_columns).all(|(a, b)| {
                    a.name == b.name
                        && a.type_oid == b.type_oid
                        && a.typmod == b.typmod
                        && a.table_oid == b.table_oid
                        && a.column_id == b.column_id
                });
            if params == subject_params && same_columns {
                Verdict::Agree
            } else {
                Verdict::Disagree
            }
        }
        (
            OracleOutcome::Rejected(error),
            SubjectOutcome::Diagnostic {
                sqlstate,
                message,
                position,
            },
        ) => {
            if &error.sqlstate == sqlstate
                && &error.message == message
                && &error.position == position
            {
                Verdict::Agree
            } else {
                Verdict::Disagree
            }
        }
        _ => Verdict::Disagree,
    }
}

/// One session's replay state.
struct Session {
    oracle: Oracle,
    catalog: Option<Catalog>,
    catalog_dirty: bool,
    catalog_loads: usize,
    /// The catalog fingerprint at the last load.
    fingerprint: Option<String>,
    /// What the server's session holds: its prepared statements, its open
    /// cursors and its placeholders. The harness keeps it by folding in the
    /// Session Effect of every statement that ran.
    session: AnalysisSession,
    /// A transaction block is open.
    in_transaction: bool,
    /// The held cursors a DECLARE opened inside the transaction block that
    /// is open now. A ROLLBACK closes them as well as the cursors that are
    /// not held, since it rolls back the transaction that made them.
    held_here: Vec<String>,
}

impl Session {
    fn open(server: &Server) -> Self {
        let oracle = server
            .session()
            .unwrap_or_else(|error| panic!("cannot open a session: {error}"));
        Self {
            oracle,
            catalog: None,
            catalog_dirty: true,
            catalog_loads: 0,
            fingerprint: None,
            session: AnalysisSession::new(),
            in_transaction: false,
            held_here: Vec::new(),
        }
    }

    /// Reload the Catalog if a statement since the last load may have
    /// changed it. Done before the Oracle is asked anything, because a Parse
    /// failure inside an open transaction aborts that transaction, and the
    /// loader's queries would fail after it.
    fn ensure_catalog(&mut self) -> Result<(), pgtk_catalog::LoadError> {
        if self.catalog_dirty || self.catalog.is_none() {
            let loaded = self.oracle.catalog()?;
            if let Some(old) = &self.catalog {
                self.session = remap_session(&self.session, old, &loaded.catalog);
            }
            self.catalog = Some(loaded.catalog);
            self.catalog_dirty = false;
            self.catalog_loads += 1;
            self.fingerprint = self.oracle.catalog_fingerprint().ok();
        }
        Ok(())
    }

    /// Run the statement, and return the server's answer. There is none for a
    /// statement that the harness does not run, or when the session ended. Such
    /// a statement, and one the server rejected, changes nothing in the
    /// session.
    fn run(&mut self, shape: Shape, sql: &str) -> Option<Executed> {
        let mut answer = None;
        if shape.runnable {
            match self.oracle.execute(sql) {
                Ok(executed) => answer = Some(executed),
                Err(error) => self.recover(&error),
            }
        }
        if !shape.keeps_catalog {
            self.catalog_dirty = true;
        } else if !self.catalog_dirty {
            // A statement that keeps the catalog by its kind may still
            // change it: SELECT INTO, or a function that runs DDL.
            match self.oracle.catalog_fingerprint() {
                Ok(fingerprint) => {
                    if self.fingerprint.as_ref() != Some(&fingerprint) {
                        self.catalog_dirty = true;
                    }
                }
                Err(error) => self.recover(&error),
            }
        }
        answer
    }

    /// Fold in what the statement did to the session, once it has run.
    /// `rolled_back` says the statement ended the transaction by rolling it
    /// back, which the Session Effect itself does not distinguish.
    fn apply(&mut self, effect: &SessionEffect, rolled_back: bool) {
        match effect {
            SessionEffect::Declare(cursor) => {
                if self.in_transaction && cursor.hold {
                    self.held_here.push(cursor.name.clone());
                }
                self.session.apply(effect);
            }
            SessionEffect::Close(name) => {
                self.held_here.retain(|held| held != name);
                self.session.apply(effect);
            }
            SessionEffect::CloseAll => {
                self.held_here.clear();
                self.session.apply(effect);
            }
            SessionEffect::TransactionEnd => self.end_transaction(rolled_back),
            _ => self.session.apply(effect),
        }
    }

    /// Add the cursors that the server holds and the Session does not: a
    /// function or a plpgsql body opened them, so no statement of the file
    /// reported them. The Subject analyses the text that `pg_cursors` gives
    /// for each one. A cursor whose text no longer analyses, because its table
    /// was dropped, stays unknown.
    fn find_cursors(
        &mut self,
        subject: &mut dyn Subject,
        settings: &SessionSettings,
    ) -> Result<(), postgres::Error> {
        let catalog = self.catalog.as_ref().expect("the Catalog is loaded");
        for open in self.oracle.cursors()? {
            if self.session.cursor(&open.name).is_some() {
                continue;
            }
            if let Some(result) = subject.cursor_result(catalog, settings, &open.statement) {
                self.session.add_cursor(Cursor {
                    name: open.name,
                    result,
                    scroll: open.scroll,
                    hold: open.hold,
                });
            }
        }
        Ok(())
    }

    /// End the transaction the way the server ended it.
    fn end_transaction(&mut self, rolled_back: bool) {
        for name in std::mem::take(&mut self.held_here) {
            if rolled_back {
                self.session.apply(&SessionEffect::Close(name));
            }
        }
        self.session.end_transaction();
        self.in_transaction = false;
    }

    /// Something went wrong talking to the Oracle. When the connection is
    /// gone, which some corpus statements cause on purpose, reconnect; the
    /// session state is lost either way, so the catalog must be reloaded.
    fn recover(&mut self, error: &postgres::Error) {
        if self.oracle.is_closed() {
            eprintln!("oracle connection lost ({error}); reconnecting");
            self.oracle
                .reconnect()
                .unwrap_or_else(|error| panic!("cannot reconnect to the oracle: {error}"));
            // A new session holds no prepared statement and no cursor.
            self.session = AnalysisSession::new();
            self.in_transaction = false;
            self.held_here.clear();
        }
        self.catalog_dirty = true;
    }
}

/// Run every runnable statement of `file` on `server`, in a fresh session,
/// without comparing anything.
pub fn execute_file(server: &Server, file: &PlannedFile) {
    let mut session = Session::open(server);
    let mut run = file.run();
    while let Some(item) = run.item() {
        if let Some(sql) = &item.sql
            && let Some(answer) = session.run(item.shape, sql)
        {
            run.executed(&answer);
        }
    }
}

/// Replay `file` on `server`, in a fresh session, comparing the Oracle and
/// the Subject on every statement. `known` holds the pinned divergences of
/// the file.
pub fn replay_file(
    server: &Server,
    file: &PlannedFile,
    known: &[KnownDivergence],
    subject: &mut dyn Subject,
) -> FileResult {
    let mut session = Session::open(server);
    let mut counts = Counts::default();
    let mut report = String::new();
    let mut stale = known.to_vec();
    let mut unsupported: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();

    let mut run = file.run();
    let mut items = 0..;
    while let Some(item) = run.item() {
        let index = items.next().expect("the range has no end");
        if item.kind == ItemKind::Empty {
            continue;
        }
        let mut answer = None;
        let verdict = match &item.sql {
            Some(sql) => replay_one(
                &mut session,
                subject,
                sql,
                item.shape,
                &mut stale,
                &mut report,
                &mut unsupported,
                &file.name,
                index,
                &mut answer,
            ),
            None => {
                if let Some(text) = &item.other {
                    let _ = writeln!(
                        report,
                        "--- {} item {index}: not a statement\n{text}\n",
                        file.name
                    );
                }
                Verdict::Skipped(SkipReason::NotAStatement)
            }
        };
        counts.record(&verdict);
        if let Some(answer) = &answer {
            run.executed(answer);
        }
    }
    if !unsupported.is_empty() {
        let _ = writeln!(report, "--- unsupported in {}", file.name);
        for (reason, n) in &unsupported {
            let _ = writeln!(report, "  {n:5}  {reason}");
        }
    }

    FileResult {
        counts,
        report,
        catalog_loads: session.catalog_loads,
        stale,
    }
}

#[allow(clippy::too_many_arguments)]
fn replay_one(
    session: &mut Session,
    subject: &mut dyn Subject,
    sql: &str,
    shape: Shape,
    pins: &mut Vec<KnownDivergence>,
    report: &mut String,
    unsupported: &mut std::collections::BTreeMap<String, usize>,
    file: &str,
    index: usize,
    executed: &mut Option<Executed>,
) -> Verdict {
    let aborted = match session.oracle.in_failed_transaction() {
        Ok(aborted) => aborted,
        Err(error) => {
            session.recover(&error);
            false
        }
    };
    if aborted {
        session.session.fail_transaction();
    }

    // A statement the Subject reads the Catalog for gets a fresh one and
    // the current search path; any other is analysed against whatever
    // Catalog the session has, loading one only when it has none yet.
    // In a failed transaction the server refuses the queries of the loader.
    let wants = !aborted && subject.wants(shape);
    let load = if wants || session.catalog.is_none() {
        session.ensure_catalog()
    } else {
        Ok(())
    };
    if let Err(error) = load {
        eprintln!("{file} item {index}: cannot load the catalog: {error}");
        *executed = session.run(shape, sql);
        return Verdict::Skipped(SkipReason::CatalogUnavailable);
    }
    // The settings also decide how a text that does not parse is read.
    let settings = if !aborted {
        let settings = session.oracle.settings().and_then(|settings| {
            if wants && shape.reads_cursor {
                session.find_cursors(subject, &settings)?;
            }
            Ok(settings)
        });
        match settings {
            Ok(settings) => settings,
            Err(error) => {
                session.recover(&error);
                *executed = session.run(shape, sql);
                return Verdict::Skipped(SkipReason::NoAnswer);
            }
        }
    } else {
        SessionSettings::default()
    };
    let catalog = session.catalog.as_ref().expect("catalog loaded above");
    // The Subject's answer when the server checks its literals. The server
    // gets these questions first, because an error in the statement itself
    // makes an open transaction fail.
    let checked = if wants {
        let analysis_session = &session.session;
        let answer = session.oracle.undo(|oracle| {
            subject
                .analyze(
                    catalog,
                    &settings,
                    sql,
                    analysis_session,
                    Some(&OracleLiterals::new(oracle)),
                )
                .outcome
        });
        match answer {
            Ok(outcome) => Some(outcome),
            Err(error) => {
                session.recover(&error);
                *executed = session.run(shape, sql);
                return Verdict::Skipped(SkipReason::NoAnswer);
            }
        }
    } else {
        None
    };
    let oracle_outcome = match session.oracle.describe(sql) {
        Ok(outcome) => outcome,
        Err(error) => {
            session.recover(&error);
            if !wants {
                *executed = session.run(shape, sql);
            }
            return Verdict::Skipped(SkipReason::NoAnswer);
        }
    };
    let catalog = session.catalog.as_ref().expect("catalog loaded above");
    let answer = subject.analyze(catalog, &settings, sql, &session.session, None);
    let subject_outcome = answer.outcome;
    let mut verdict = compare(&oracle_outcome, &subject_outcome);
    if let SubjectOutcome::Unsupported(reason) = &subject_outcome {
        *unsupported.entry(reason.clone()).or_default() += 1;
    }

    if verdict == Verdict::Disagree {
        let difference = KnownDivergence::of(index, sql, &oracle_outcome, &subject_outcome);
        // A pin that matches is used up, so the pins that are left are stale.
        if let Some(pin) = pins.iter().position(|pin| pin.matches(&difference)) {
            let pin = pins.remove(pin);
            verdict = Verdict::KnownDivergence;
            // Such a difference is about the text of a literal and nothing
            // else, so the answers are the same once the server checks it.
            let same = checked
                .as_ref()
                .is_some_and(|checked| compare(&oracle_outcome, checked) == Verdict::Agree);
            if pin.cause == LITERAL_TEXT && !same {
                verdict = Verdict::Disagree;
                let _ = writeln!(
                    report,
                    "--- {file} item {index}: not only the text of a literal\n{sql}\n  oracle:  {oracle_outcome:?}\n  subject, with the literals checked: {checked:?}\n"
                );
            }
        } else {
            let pin = serde_json::to_string(&difference).expect("serialise a divergence");
            let _ = writeln!(
                report,
                "--- {file} item {index}\n{sql}\n  oracle:  {oracle_outcome:?}\n  subject: {subject_outcome:?}\n  pin:     {pin}\n"
            );
        }
    }

    if verdict == Verdict::Agree
        && let Some(checked) = &checked
        && compare(&oracle_outcome, checked) != Verdict::Agree
    {
        verdict = Verdict::Disagree;
        let _ = writeln!(
            report,
            "--- {file} item {index}: differs once the literals are checked\n{sql}\n  oracle:  {oracle_outcome:?}\n  subject, with the literals checked: {checked:?}\n"
        );
    }

    // The statement changes the session only when the server accepted it.
    *executed = session.run(shape, sql);
    if let Some(Executed::Accepted(_)) = executed {
        if shape.begins_transaction {
            session.in_transaction = true;
        }
        if shape.loads_library {
            // LOAD of an extension deletes every placeholder in the
            // extension's namespace.
            session.session.clear_placeholders();
        }
        if let Some(effect) = &answer.effect {
            // A transaction that ends while it is failed rolls everything
            // back, also at a COMMIT.
            session.apply(effect, shape.rolls_back || aborted);
        }
    }
    verdict
}

/// Move a Session from one Catalog to another.
///
/// A Catalog handle is an index into the Catalog that issued it, so the
/// Session the harness keeps must be rewritten whenever it reloads the
/// Catalog. An entry that names a type or a relation the new Catalog does
/// not have is dropped: whatever dropped that entity made the prepared
/// statement or the cursor useless anyway.
fn remap_session(session: &AnalysisSession, old: &Catalog, new: &Catalog) -> AnalysisSession {
    // The rest of the Session, such as its savepoints, holds no handle.
    let mut out = session.clone();
    for prepared in session.prepared_statements() {
        let types = prepared
            .param_types
            .iter()
            .map(|&ty| remap_type(ty, old, new))
            .collect::<Option<Vec<_>>>();
        match (types, remap_descriptor(&prepared.result, old, new, true)) {
            (Some(param_types), Some(result)) => out.add_prepared(PreparedStatement {
                param_types,
                result,
                ..prepared.clone()
            }),
            _ => out.apply(&SessionEffect::Deallocate(prepared.name.clone())),
        }
    }
    for cursor in session.cursors() {
        match remap_descriptor(&cursor.result, old, new, false) {
            Some(result) => out.add_cursor(Cursor {
                result,
                ..cursor.clone()
            }),
            None => out.apply(&SessionEffect::Close(cursor.name.clone())),
        }
    }
    out
}

/// One Result Descriptor in the terms of another Catalog, or nothing when
/// that Catalog is missing one of the entities it names.
///
/// `forget_dropped_origin` keeps a column whose source table was dropped,
/// without the source. A prepared statement is kept that way, because a
/// Describe of an EXECUTE analyses its query again and the descriptor the
/// PREPARE computed is only compared, column name and type, with the new
/// one. A cursor is dropped instead: its descriptor is the answer, and a
/// Catalog Handle cannot name a table that is gone.
fn remap_descriptor(
    descriptor: &ResultDescriptor,
    old: &Catalog,
    new: &Catalog,
    forget_dropped_origin: bool,
) -> Option<ResultDescriptor> {
    let mut columns = Vec::with_capacity(descriptor.columns.len());
    for column in &descriptor.columns {
        let origin = match column.origin {
            None => None,
            Some((relation, attnum)) => match new.relation_by_oid(old[relation].oid) {
                Some(relation) => Some((relation, attnum)),
                None if forget_dropped_origin => None,
                None => return None,
            },
        };
        columns.push(pgtk_analyze::ResultColumn {
            name: column.name.clone(),
            ty: remap_type(column.ty, old, new)?,
            typmod: column.typmod,
            origin,
        });
    }
    let params = descriptor
        .params
        .iter()
        .map(|&ty| remap_type(ty, old, new))
        .collect::<Option<Vec<_>>>()?;
    Some(ResultDescriptor { columns, params })
}

/// One type handle in the terms of another Catalog.
fn remap_type(ty: TypeRef, old: &Catalog, new: &Catalog) -> Option<TypeRef> {
    new.type_by_oid(old[ty].oid)
}
