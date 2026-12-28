//! The Oracle: a live PostgreSQL server asked, through the extended protocol,
//! what it makes of one statement. A Parse plus Describe is the closest thing
//! to `parse_analyze` a stock server exposes: it reports acceptance with the
//! parameter and result column types, or the Diagnostic analysis raised.
//!
//! [`Server`] is one server the harness started. [`Oracle`] is one session
//! in its `regression` database.

use pgtk_analyze::DateOrder;
use pgtk_analyze::LiteralError;
use pgtk_catalog::Loaded;
use postgres::error::{ErrorPosition, SqlState};
use postgres::{Client, NoTls, SimpleQueryMessage};

/// One result column as Describe reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OracleColumn {
    pub name: String,
    pub type_oid: u32,
    pub typmod: i32,
    pub table_oid: Option<u32>,
    pub column_id: Option<i16>,
}

/// The Diagnostic the server raised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OracleError {
    pub sqlstate: String,
    pub message: String,
    pub position: Option<u32>,
    pub detail: Option<String>,
    pub hint: Option<String>,
}

/// What the server said about one statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OracleOutcome {
    Accepted {
        params: Vec<u32>,
        columns: Vec<OracleColumn>,
    },
    Rejected(OracleError),
}

/// What the server did with a statement that the harness ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Executed {
    /// It ran. The first rows of the result, at most two: the name and the
    /// text of each column.
    Accepted(Vec<Vec<(String, Option<String>)>>),
    /// It failed with this message.
    Rejected(String),
}

/// The settings of a session that Analysis reads.
#[derive(Clone, Debug)]
pub struct SessionSettings {
    pub search_path: Vec<String>,
    pub standard_conforming_strings: bool,
    pub restrict_nonsystem_views: bool,
    /// `current_user`, which `SET ROLE` changes.
    pub role: String,
    pub row_security: bool,
    pub date_order: Option<DateOrder>,
}

impl Default for SessionSettings {
    fn default() -> Self {
        Self {
            search_path: Vec::new(),
            standard_conforming_strings: true,
            restrict_nonsystem_views: false,
            role: USER.to_owned(),
            row_security: true,
            date_order: None,
        }
    }
}

/// One open cursor of the server's session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenCursor {
    pub name: String,
    /// The text of the DECLARE, or of the query that a function opened.
    pub statement: String,
    pub scroll: bool,
    pub hold: bool,
}

/// The session settings pg_regress applies, so message text, date literals
/// and the like match the expected output files.
const SESSION_SETUP: &str = "
    SET lc_messages TO 'C';
    SET lc_monetary TO 'C';
    SET lc_numeric TO 'C';
    SET lc_time TO 'C';
    SET bytea_output TO 'hex';
    SET timezone_abbreviations TO 'Default';
    SET timezone TO 'America/Los_Angeles';
    SET datestyle TO 'Postgres, MDY';
    SET intervalstyle TO 'postgres_verbose';
    SET statement_timeout TO '60s';
";

/// The superuser every cluster the harness makes has.
pub const USER: &str = "oracle";

/// The database the corpus runs in, as pg_regress names it.
pub const DATABASE: &str = "regression";

/// One server the harness started, reached at its socket on this host.
pub struct Server {
    config: postgres::Config,
}

impl Server {
    pub fn at_port(host: &super::cluster::Host, port: u16) -> Self {
        let mut config = postgres::Config::new();
        config
            .host_path(host.socket_dir())
            .port(port)
            .user(USER)
            .dbname(DATABASE);
        Self { config }
    }

    /// Open a session in the `regression` database with the pg_regress
    /// settings applied.
    pub fn session(&self) -> Result<Oracle, postgres::Error> {
        let client = Oracle::open(&self.config)?;
        Ok(Oracle {
            config: self.config.clone(),
            client,
        })
    }
}

/// One session in one database.
pub struct Oracle {
    config: postgres::Config,
    client: Client,
}

impl Oracle {
    fn open(config: &postgres::Config) -> Result<Client, postgres::Error> {
        let mut client = config.connect(NoTls)?;
        client.batch_execute(SESSION_SETUP)?;
        Ok(client)
    }

    /// Whether the server has ended the session.
    pub fn is_closed(&self) -> bool {
        self.client.is_closed()
    }

    /// Drop the connection and make a new one to the same database. Used
    /// after the server ends the session, which some corpus statements do on
    /// purpose.
    pub fn reconnect(&mut self) -> Result<(), postgres::Error> {
        self.client = Self::open(&self.config)?;
        Ok(())
    }

    /// Is the session inside a failed transaction? PostgreSQL then rejects
    /// every statement until the transaction is rolled back.
    pub fn in_failed_transaction(&mut self) -> Result<bool, postgres::Error> {
        match self.client.simple_query("SELECT 1") {
            Ok(_) => Ok(false),
            Err(error) => match error.as_db_error() {
                Some(db) if db.code().code() == "25P02" => Ok(true),
                _ => Err(error),
            },
        }
    }

    /// Parse and Describe one statement without running it.
    pub fn describe(&mut self, sql: &str) -> Result<OracleOutcome, postgres::Error> {
        match self.client.prepare(sql) {
            Ok(statement) => Ok(OracleOutcome::Accepted {
                params: statement.params().iter().map(|ty| ty.oid()).collect(),
                columns: statement
                    .columns()
                    .iter()
                    .map(|column| OracleColumn {
                        name: column.name().to_owned(),
                        type_oid: column.type_().oid(),
                        typmod: column.type_modifier(),
                        table_oid: column.table_oid(),
                        column_id: column.column_id(),
                    })
                    .collect(),
            }),
            Err(error) => match error.as_db_error() {
                Some(db) => Ok(OracleOutcome::Rejected(OracleError {
                    sqlstate: db.code().code().to_owned(),
                    message: db.message().to_owned(),
                    position: db.position().and_then(|position| match position {
                        ErrorPosition::Original(offset) => Some(*offset),
                        ErrorPosition::Internal { .. } => None,
                    }),
                    detail: db.detail().map(str::to_owned),
                    hint: db.hint().map(str::to_owned),
                })),
                None => Err(error),
            },
        }
    }

    /// Run one statement through the simple protocol, as psql would, to move
    /// the server's state forward. `false` says the server rejected it,
    /// which is not a harness failure; only a broken connection is. The
    /// harness reads the answer to know whether the statement changed the
    /// session, since a statement that fails changes nothing, and to set the
    /// variables that psql takes from it.
    pub fn execute(&mut self, sql: &str) -> Result<Executed, postgres::Error> {
        match self.client.simple_query(sql) {
            Ok(messages) => Ok(Executed::Accepted(
                messages
                    .iter()
                    .filter_map(|message| match message {
                        SimpleQueryMessage::Row(row) => Some(
                            row.columns()
                                .iter()
                                .enumerate()
                                .map(|(index, column)| {
                                    // A script for another encoding can
                                    // return bytes that are not UTF-8.
                                    let value = row.try_get(index).ok().flatten();
                                    (column.name().to_owned(), value.map(str::to_owned))
                                })
                                .collect(),
                        ),
                        _ => None,
                    })
                    // Two rows are as good as any number for `\gset`, which
                    // takes exactly one.
                    .take(2)
                    .collect(),
            )),
            Err(error) => match error.as_db_error() {
                Some(db) => Ok(Executed::Rejected(db.message().to_owned())),
                None => Err(error),
            },
        }
    }

    /// The settings of the session that Analysis reads.
    ///
    /// The search path has `$user` resolved, missing schemas dropped, and the
    /// session's temporary schema and `pg_catalog` in the places PostgreSQL
    /// puts them, as `current_schemas(true)` reports it.
    pub fn settings(&mut self) -> Result<SessionSettings, postgres::Error> {
        let row = self.client.query_one(
            "SELECT current_schemas(true),
                    current_setting('standard_conforming_strings')::bool,
                    coalesce(current_setting('restrict_nonsystem_relation_kind', true), '')
                        LIKE '%view%',
                    current_user::text,
                    current_setting('row_security')::bool,
                    current_setting('DateStyle')",
            &[],
        )?;
        Ok(SessionSettings {
            search_path: row.get(0),
            standard_conforming_strings: row.get(1),
            restrict_nonsystem_views: row.get(2),
            role: row.get(3),
            row_security: row.get(4),
            // `Postgres, MDY`.
            date_order: match row.get::<_, &str>(5).rsplit(' ').next() {
                Some("MDY") => Some(DateOrder::Mdy),
                Some("DMY") => Some(DateOrder::Dmy),
                Some("YMD") => Some(DateOrder::Ymd),
                _ => None,
            },
        })
    }

    /// The name of a type with a typmod.
    pub fn format_type(&mut self, oid: u32, typmod: i32) -> Result<String, postgres::Error> {
        let row = self
            .client
            .query_one("SELECT pg_catalog.format_type($1, $2)", &[&oid, &typmod])?;
        Ok(row.get(0))
    }

    /// The error of the input function of a type for `text`, from 16.
    pub fn input_error(
        &mut self,
        text: &str,
        oid: u32,
        typmod: i32,
    ) -> Result<Option<LiteralError>, postgres::Error> {
        let name = self.format_type(oid, typmod)?;
        let row = self.client.query_one(
            "SELECT sql_error_code, message, detail, hint
             FROM pg_catalog.pg_input_error_info($1, $2)",
            &[&text, &name],
        )?;
        let sqlstate: Option<String> = row.get(0);
        Ok(sqlstate.map(|sqlstate| LiteralError {
            sqlstate: sqlstate.into(),
            message: row.get(1),
            detail: row.get(2),
            hint: row.get(3),
        }))
    }

    /// Call `ask`, and undo what a failed query of it did to the session. An
    /// error makes an open transaction fail, so a savepoint is around the
    /// call. Outside a transaction block the server refuses the savepoint,
    /// and there is nothing to undo.
    pub fn undo<T>(&mut self, ask: impl FnOnce(&mut Self) -> T) -> Result<T, postgres::Error> {
        let savepoint = match self.client.batch_execute("SAVEPOINT pgtk_undo") {
            Ok(()) => true,
            Err(error) if error.code() == Some(&SqlState::NO_ACTIVE_SQL_TRANSACTION) => false,
            Err(error) => return Err(error),
        };
        let answer = ask(self);
        if savepoint {
            self.client
                .batch_execute("ROLLBACK TO SAVEPOINT pgtk_undo; RELEASE SAVEPOINT pgtk_undo")?;
        }
        Ok(answer)
    }

    /// Every open cursor of the session, as `pg_cursors` shows it.
    pub fn cursors(&mut self) -> Result<Vec<OpenCursor>, postgres::Error> {
        let rows = self.client.query(
            "SELECT name, statement, is_scrollable, is_holdable FROM pg_catalog.pg_cursors
             WHERE name <> ''",
            &[],
        )?;
        Ok(rows
            .iter()
            .map(|row| OpenCursor {
                name: row.get(0),
                statement: row.get(1),
                scroll: row.get(2),
                hold: row.get(3),
            })
            .collect())
    }

    /// A cheap summary of the catalogs the loader reads, to notice a
    /// change made by a statement whose kind does not announce DDL.
    pub fn catalog_fingerprint(&mut self) -> Result<String, postgres::Error> {
        let row = self.client.query_one(
            "SELECT (SELECT count(*) || ':' || coalesce(max(oid), 0) FROM pg_catalog.pg_class)
                 || '/' || (SELECT count(*) || ':' || coalesce(max(oid), 0) FROM pg_catalog.pg_type)
                 || '/' || (SELECT count(*) || ':' || coalesce(max(oid), 0) FROM pg_catalog.pg_proc)
                 || '/' || (SELECT count(*) || ':' || coalesce(max(oid), 0) FROM pg_catalog.pg_operator)
                 || '/' || (SELECT count(*) || ':' || coalesce(sum(atttypid::bigint), 0) FROM pg_catalog.pg_attribute)
                 || '/' || (SELECT count(*) || ':' || coalesce(max(oid), 0) FROM pg_catalog.pg_namespace)
                 || '/' || (SELECT count(*) || ':' || coalesce(sum(roleid::bigint * member::bigint), 0) FROM pg_catalog.pg_auth_members)",
            &[],
        )?;
        Ok(row.get::<_, String>(0))
    }

    /// Load a Catalog from the session, seeing whatever the session sees,
    /// uncommitted DDL included.
    pub fn catalog(&mut self) -> Result<Loaded, pgtk_catalog::LoadError> {
        pgtk_catalog::load(&mut self.client)
    }
}
