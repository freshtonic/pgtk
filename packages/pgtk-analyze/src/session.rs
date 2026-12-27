//! The Session: what a PostgreSQL session holds that a Parse or a Describe
//! reads, and what a Statement would add to it or remove from it.

use crate::analysis::ResultDescriptor;
use crate::types::TypeRef;

/// One prepared statement of a Session, as PREPARE made it.
#[derive(Clone, Debug)]
pub struct PreparedStatement {
    /// The name, folded as the parser folds an identifier.
    pub name: String,
    /// The type of every parameter in `$n` order: the declared types
    /// first, then the inferred ones.
    pub param_types: Vec<TypeRef>,
    /// What a Describe of an EXECUTE of this statement answered when the
    /// PREPARE made it.
    pub result: ResultDescriptor,
    /// The text of the PREPARE statement that made it.
    ///
    /// PostgreSQL's plan cache keeps the query's raw parse tree and
    /// analyses it again whenever it revalidates, which a Describe of an
    /// EXECUTE does. Analysis therefore answers an EXECUTE from this text
    /// and the Catalog as it is now, and reports `0A000` when the result
    /// columns are no longer the ones in `result`. A prepared statement
    /// the caller built with an empty text answers from `result`.
    pub source: String,
}

/// One open cursor of a Session, as DECLARE made it.
#[derive(Clone, Debug)]
pub struct Cursor {
    /// The name, folded as the parser folds an identifier.
    pub name: String,
    /// What a Describe of a FETCH from this cursor answers.
    pub result: ResultDescriptor,
    /// The cursor was declared SCROLL.
    pub scroll: bool,
    /// The cursor was declared WITH HOLD, so the end of a transaction
    /// does not close it.
    pub hold: bool,
}

/// One custom configuration placeholder of a Session, such as
/// `custom.my_guc`, as SET made it. A placeholder is a parameter whose
/// name has a dot and which no extension defined.
#[derive(Clone, Debug)]
pub struct Placeholder {
    /// The name, folded as the parser folds it, dot included.
    pub name: String,
    /// The value, as the SET statement wrote it.
    pub value: String,
}

/// One savepoint of the transaction block that is open.
#[derive(Clone, Debug)]
struct Savepoint {
    name: String,
    /// The names of the cursors that were open when SAVEPOINT made it and
    /// that are still the same cursors.
    cursors: Vec<String>,
}

/// What a PostgreSQL session holds that a Parse or a Describe reads: its
/// objects, and whether its transaction has failed.
///
/// A Session is a snapshot the caller supplies next to the [`Settings`], and
/// an empty Session is the default. Analysis reads it and never changes it.
/// A caller that replays statements in order folds each
/// [`SessionEffect`](SessionEffect) into its own Session with
/// [`Session::apply`].
///
/// [`Settings`]: crate::Settings
#[derive(Clone, Debug, Default)]
pub struct Session {
    prepared: Vec<PreparedStatement>,
    cursors: Vec<Cursor>,
    placeholders: Vec<Placeholder>,
    /// The savepoints of the open transaction block, oldest first.
    savepoints: Vec<Savepoint>,
    failed_transaction: bool,
}

impl Session {
    /// An empty Session: no prepared statement, no cursor, no placeholder
    /// and no failed transaction.
    pub fn new() -> Self {
        Self::default()
    }

    /// The prepared statement of that name. The name must be folded, as
    /// the name in a Statement is.
    pub fn prepared(&self, name: &str) -> Option<&PreparedStatement> {
        self.prepared.iter().find(|p| p.name == name)
    }

    /// The cursor of that name. The name must be folded, as the name in a
    /// Statement is.
    pub fn cursor(&self, name: &str) -> Option<&Cursor> {
        self.cursors.iter().find(|c| c.name == name)
    }

    /// The placeholder of that name. A parameter name is matched without
    /// case, as PostgreSQL matches one.
    pub fn placeholder(&self, name: &str) -> Option<&Placeholder> {
        self.placeholders
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Every prepared statement, in the order they were added.
    pub fn prepared_statements(&self) -> impl ExactSizeIterator<Item = &PreparedStatement> {
        self.prepared.iter()
    }

    /// Every open cursor, in the order they were added.
    pub fn cursors(&self) -> impl ExactSizeIterator<Item = &Cursor> {
        self.cursors.iter()
    }

    /// Every placeholder, in the order they were added.
    pub fn placeholders(&self) -> impl ExactSizeIterator<Item = &Placeholder> {
        self.placeholders.iter()
    }

    /// Add a prepared statement. An entry of the same name is replaced.
    pub fn add_prepared(&mut self, prepared: PreparedStatement) {
        match self.prepared.iter_mut().find(|p| p.name == prepared.name) {
            Some(slot) => *slot = prepared,
            None => self.prepared.push(prepared),
        }
    }

    /// Whether the session is in a transaction block that failed.
    pub fn in_failed_transaction(&self) -> bool {
        self.failed_transaction
    }

    /// Record that a Statement failed inside a transaction block.
    ///
    /// PostgreSQL then refuses each Statement with `25P02`, until one ends
    /// the transaction or rolls back to a savepoint. Analysis cannot know
    /// that a Statement fails when it runs, so the caller calls this.
    /// [`Session::apply`] of the Session Effect of such a Statement clears
    /// the state.
    pub fn fail_transaction(&mut self) {
        self.failed_transaction = true;
    }

    /// Add a cursor. An entry of the same name is replaced, and the new
    /// entry is as old as the one it replaces, for a rollback to a savepoint.
    pub fn add_cursor(&mut self, cursor: Cursor) {
        match self.cursors.iter_mut().find(|c| c.name == cursor.name) {
            Some(slot) => *slot = cursor,
            None => self.cursors.push(cursor),
        }
    }

    /// Add a placeholder. An entry of the same name is replaced.
    pub fn add_placeholder(&mut self, placeholder: Placeholder) {
        match self
            .placeholders
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(&placeholder.name))
        {
            Some(slot) => *slot = placeholder,
            None => self.placeholders.push(placeholder),
        }
    }

    /// Remove every placeholder.
    pub fn clear_placeholders(&mut self) {
        self.placeholders.clear();
    }

    /// Fold one Session Effect in, as running the Statement would.
    pub fn apply(&mut self, effect: &SessionEffect) {
        match effect {
            SessionEffect::Prepare(prepared) => self.add_prepared(prepared.clone()),
            SessionEffect::Deallocate(name) => self.prepared.retain(|p| &p.name != name),
            SessionEffect::DeallocateAll => self.prepared.clear(),
            SessionEffect::Declare(cursor) => {
                self.forget_in_savepoints(&cursor.name);
                self.add_cursor(cursor.clone());
            }
            SessionEffect::Close(name) => {
                self.cursors.retain(|c| &c.name != name);
                self.forget_in_savepoints(name);
            }
            SessionEffect::CloseAll => {
                self.cursors.clear();
                for savepoint in &mut self.savepoints {
                    savepoint.cursors.clear();
                }
            }
            SessionEffect::Set(placeholder) => self.add_placeholder(placeholder.clone()),
            SessionEffect::TransactionEnd => self.end_transaction(),
            SessionEffect::Savepoint(name) => self.savepoints.push(Savepoint {
                name: name.clone(),
                cursors: self.cursors.iter().map(|c| c.name.clone()).collect(),
            }),
            SessionEffect::ReleaseSavepoint(name) => {
                if let Some(at) = self.savepoint(name) {
                    self.savepoints.truncate(at);
                }
            }
            SessionEffect::RollbackToSavepoint(name) => self.rollback_to_savepoint(name),
        }
    }

    /// End the transaction: every cursor that is not held closes, as
    /// PostgreSQL closes it at COMMIT or ROLLBACK, and the transaction is no
    /// longer failed.
    pub fn end_transaction(&mut self) {
        self.cursors.retain(|c| c.hold);
        self.savepoints.clear();
        self.failed_transaction = false;
    }

    /// Roll back to a savepoint: every cursor opened after it closes, also a
    /// held one, and the transaction is no longer failed. A savepoint that
    /// the Session does not hold closes no cursor.
    fn rollback_to_savepoint(&mut self, name: &str) {
        if let Some(at) = self.savepoint(name) {
            // The savepoint itself stays, and the later ones go.
            self.savepoints.truncate(at + 1);
            let open = &self.savepoints[at].cursors;
            self.cursors.retain(|c| open.contains(&c.name));
        }
        self.failed_transaction = false;
    }

    /// The place of the newest savepoint of that name.
    fn savepoint(&self, name: &str) -> Option<usize> {
        self.savepoints.iter().rposition(|s| s.name == name)
    }

    /// A cursor of that name closed, or a new one took the name: it is no
    /// longer the cursor that was open at an earlier savepoint.
    fn forget_in_savepoints(&mut self, cursor: &str) {
        for savepoint in &mut self.savepoints {
            savepoint.cursors.retain(|name| name != cursor);
        }
    }
}

/// What a Statement would add to the Session or remove from it when it
/// runs.
///
/// Analysis reports the Effect in
/// [`Analysis::session_effect`](crate::Analysis::session_effect) and never
/// applies it. A caller that replays statements in order applies it with
/// [`Session::apply`].
#[derive(Clone, Debug)]
pub enum SessionEffect {
    /// PREPARE adds a prepared statement.
    Prepare(PreparedStatement),
    /// DEALLOCATE removes one prepared statement.
    Deallocate(String),
    /// DEALLOCATE ALL removes every prepared statement.
    DeallocateAll,
    /// DECLARE opens a cursor.
    Declare(Cursor),
    /// CLOSE closes one cursor.
    Close(String),
    /// CLOSE ALL closes every cursor.
    CloseAll,
    /// SET of a custom configuration parameter adds a placeholder.
    Set(Placeholder),
    /// The end of a transaction closes every cursor that is not held.
    /// COMMIT, ROLLBACK, END, ABORT and PREPARE TRANSACTION end one, and so
    /// do COMMIT PREPARED and ROLLBACK PREPARED.
    TransactionEnd,
    /// SAVEPOINT makes a savepoint in the open transaction block.
    Savepoint(String),
    /// RELEASE removes a savepoint and the later ones.
    ReleaseSavepoint(String),
    /// ROLLBACK TO closes every cursor opened after the savepoint, and ends
    /// the failed state of the transaction.
    RollbackToSavepoint(String),
}

/// The empty Session, for an Analysis that has none of its own: the query
/// of a view definition, for example.
pub(crate) static EMPTY_SESSION: Session = Session {
    prepared: Vec::new(),
    cursors: Vec::new(),
    placeholders: Vec::new(),
    savepoints: Vec::new(),
    failed_transaction: false,
};
