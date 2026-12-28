//! The Subject: the thing under test, asked the same question as the Oracle.

use pgtk_analyze::{
    Analyzer, LiteralValidator, ResultDescriptor, Session, SessionEffect, Settings, TargetVersion,
};
use pgtk_catalog::Catalog;

use super::oracle::SessionSettings;
use super::replay::Shape;

/// One result column as the Subject reports it, in the Oracle's terms so the
/// two can be compared directly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubjectColumn {
    pub name: String,
    pub type_oid: u32,
    pub typmod: i32,
    pub table_oid: Option<u32>,
    pub column_id: Option<i16>,
}

/// What the Subject said about one statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubjectOutcome {
    /// Analysis succeeded; this is its Result Descriptor, in the terms a
    /// Describe message uses: a domain is reported as its base type.
    Analysed {
        params: Vec<u32>,
        columns: Vec<SubjectColumn>,
    },
    /// Analysis raised the Diagnostic PostgreSQL would raise.
    Diagnostic {
        sqlstate: String,
        message: String,
        position: Option<u32>,
    },
    /// The crate cannot analyse this statement yet. The reason is free text
    /// for the report; it is never compared.
    Unsupported(String),
}

/// What the Subject said about one statement, with what the statement
/// would add to the Session or remove from it.
#[derive(Clone, Debug)]
pub struct SubjectAnswer {
    pub outcome: SubjectOutcome,
    pub effect: Option<SessionEffect>,
}

/// A thing that analyses one statement against one Catalog.
///
/// It must be `Send` because each worker thread drives its own copy.
pub trait Subject: Send {
    /// Does `analyze` read the Catalog for a statement of this shape? The
    /// harness reloads the Catalog only before statements the Subject
    /// wants, since a reload costs about a hundred milliseconds; the others
    /// are analysed against whatever Catalog it has.
    fn wants(&self, shape: Shape) -> bool;

    /// Analyse `sql`, one statement without its terminator, as PostgreSQL
    /// would with `settings` in effect and `session` open. `literals` checks
    /// the text of the literals.
    fn analyze(
        &mut self,
        catalog: &Catalog,
        settings: &SessionSettings,
        sql: &str,
        session: &Session,
        literals: Option<&dyn LiteralValidator>,
    ) -> SubjectAnswer;

    /// The Result Descriptor of the cursor that `sql` opens: a DECLARE, or a
    /// query that a function opened a cursor for. Nothing when the Subject
    /// cannot analyse it.
    fn cursor_result(
        &mut self,
        catalog: &Catalog,
        settings: &SessionSettings,
        sql: &str,
    ) -> Option<ResultDescriptor>;
}

/// The real Analyzer as a Subject.
#[derive(Clone, Copy)]
pub struct AnalyzerSubject {
    /// The version of the Oracle.
    pub target: TargetVersion,
}

impl AnalyzerSubject {
    fn analyzer<'c>(&self, catalog: &'c Catalog, session: &SessionSettings) -> Analyzer<'c> {
        let mut settings = Settings::new(
            catalog,
            self.target,
            session.search_path.iter().map(String::as_str),
        )
        .expect("the server is not newer than the Grammar Version");
        settings.standard_conforming_strings = session.standard_conforming_strings;
        settings.restrict_nonsystem_views = session.restrict_nonsystem_views;
        settings.role = catalog.role_named(&session.role);
        settings.row_security = session.row_security;
        settings.date_order = session.date_order;
        Analyzer::new(catalog, settings)
    }
}

impl Subject for AnalyzerSubject {
    fn wants(&self, shape: Shape) -> bool {
        shape.has_query
    }

    fn analyze(
        &mut self,
        catalog: &Catalog,
        settings: &SessionSettings,
        sql: &str,
        session: &Session,
        literals: Option<&dyn LiteralValidator>,
    ) -> SubjectAnswer {
        use pgtk_analyze::AnalyzeError;
        let mut analyzer = self.analyzer(catalog, settings);
        if let Some(literals) = literals {
            analyzer = analyzer.with_literal_validator(literals);
        }
        // getBaseTypeAndTypmod, as SendRowDescriptionMessage applies it.
        let base = |mut ty: pgtk_catalog::Handle<pgtk_catalog::Type>, mut typmod: i32| {
            while let pgtk_catalog::TypeKind::Domain(d) = &catalog[ty].kind {
                if typmod == -1 {
                    typmod = d.typmod.0;
                }
                ty = d.base;
            }
            (catalog[ty].oid.0, typmod)
        };
        let mut effect = None;
        let outcome = match analyzer.analyze_sql(sql, &[], session) {
            Ok(analysis) => {
                effect = analysis.session_effect.clone();
                SubjectOutcome::Analysed {
                    params: analysis
                        .result
                        .params
                        .iter()
                        .map(|&t| catalog[t].oid.0)
                        .collect(),
                    columns: analysis
                        .result
                        .columns
                        .iter()
                        .map(|c| {
                            let (type_oid, typmod) = base(c.ty, c.typmod);
                            SubjectColumn {
                                name: c.name.clone(),
                                type_oid,
                                typmod,
                                table_oid: c.origin.map(|(r, _)| catalog[r].oid.0),
                                // A whole-row origin is sent as column 0,
                                // which the wire protocol reads as none.
                                column_id: c
                                    .origin
                                    .and_then(|(_, attnum)| (attnum != 0).then_some(attnum)),
                            }
                        })
                        .collect(),
                }
            }
            Err(AnalyzeError::Diagnostic(d)) => SubjectOutcome::Diagnostic {
                sqlstate: d.sqlstate.into_owned(),
                message: d.message,
                position: d.position,
            },
            Err(AnalyzeError::Rejected(r)) => SubjectOutcome::Diagnostic {
                sqlstate: r.sqlstate().to_owned(),
                message: r.message().to_owned(),
                position: r.position(),
            },
            Err(AnalyzeError::Unsupported(u)) => SubjectOutcome::Unsupported(u.what),
        };
        SubjectAnswer { outcome, effect }
    }

    fn cursor_result(
        &mut self,
        catalog: &Catalog,
        settings: &SessionSettings,
        sql: &str,
    ) -> Option<ResultDescriptor> {
        let analysis = self
            .analyzer(catalog, settings)
            .analyze_sql(sql, &[], &Session::new())
            .ok()?;
        match analysis.session_effect {
            Some(SessionEffect::Declare(cursor)) => Some(cursor.result),
            _ => Some(analysis.result),
        }
    }
}

/// The Subject before there is an analyzer: everything is Unsupported.
#[derive(Clone, Copy)]
pub struct Stub;

impl Subject for Stub {
    fn wants(&self, _: Shape) -> bool {
        false
    }

    fn analyze(
        &mut self,
        _: &Catalog,
        _: &SessionSettings,
        _: &str,
        _: &Session,
        _: Option<&dyn LiteralValidator>,
    ) -> SubjectAnswer {
        SubjectAnswer {
            outcome: SubjectOutcome::Unsupported("no analyzer yet".to_owned()),
            effect: None,
        }
    }

    fn cursor_result(
        &mut self,
        _: &Catalog,
        _: &SessionSettings,
        _: &str,
    ) -> Option<ResultDescriptor> {
        None
    }
}
