//! The known divergences: every statement for which the Subject is expected
//! to answer differently from the Oracle, pinned one by one with its cause.
//!
//! A pin names one statement of one file and both answers. A difference that
//! matches no pin is a disagreement, and a pin that no difference matches is
//! stale. Both fail the run, so no difference is accepted by its SQLSTATE
//! alone.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::oracle::OracleOutcome;
use super::subject::SubjectOutcome;

/// An error, as a pin records it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedError {
    pub sqlstate: String,
    pub message: String,
}

/// One statement whose two answers are known to differ.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnownDivergence {
    /// The index of the item in its file.
    pub item: usize,
    /// A key of [`KnownDivergences::causes`].
    pub cause: String,
    /// The statement, as psql sends it.
    pub sql: String,
    /// The error of the Oracle, or nothing when it accepts the statement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oracle: Option<PinnedError>,
    /// The error of the Subject, or nothing when it analyses the statement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<PinnedError>,
    /// Whether the difference occurs only when the Grammar Version is newer
    /// than the server.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub newer_grammar: bool,
}

/// `sql` without its `--` comments. The derivation of the statements follows
/// the psql of the Grammar Version, and psql keeps these comments only from 15.
fn without_line_comments(sql: &str) -> impl Iterator<Item = &str> {
    sql.lines()
        .map(|line| line.split_once("--").map_or(line, |(code, _)| code).trim())
        .filter(|line| !line.is_empty())
}

/// `text` without the OID in the name of each TOAST table. It is the OID of
/// the table that has the TOAST table, and a run can give that another one.
fn without_toast_oids(text: &str) -> String {
    const PREFIX: &str = "pg_toast_";
    let mut parts = text.split(PREFIX);
    let mut result = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        result.push_str(PREFIX);
        result.push_str(part.trim_start_matches(|c: char| c.is_ascii_digit()));
    }
    result
}

fn same_error(a: Option<&PinnedError>, b: Option<&PinnedError>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.sqlstate == b.sqlstate
                && without_toast_oids(&a.message) == without_toast_oids(&b.message)
        }
        _ => false,
    }
}

impl KnownDivergence {
    /// The pin that would record this difference, with an empty cause.
    pub fn of(item: usize, sql: &str, oracle: &OracleOutcome, subject: &SubjectOutcome) -> Self {
        Self {
            item,
            cause: String::new(),
            sql: sql.to_owned(),
            oracle: match oracle {
                OracleOutcome::Accepted { .. } => None,
                OracleOutcome::Rejected(error) => Some(PinnedError {
                    sqlstate: error.sqlstate.clone(),
                    message: error.message.clone(),
                }),
            },
            subject: match subject {
                SubjectOutcome::Diagnostic {
                    sqlstate, message, ..
                } => Some(PinnedError {
                    sqlstate: sqlstate.clone(),
                    message: message.clone(),
                }),
                SubjectOutcome::Analysed { .. } | SubjectOutcome::Unsupported(_) => None,
            },
            newer_grammar: false,
        }
    }

    /// Whether the two pins record the same difference, whatever its cause.
    pub fn matches(&self, other: &Self) -> bool {
        self.item == other.item
            && without_line_comments(&without_toast_oids(&self.sql))
                .eq(without_line_comments(&without_toast_oids(&other.sql)))
            && same_error(self.oracle.as_ref(), other.oracle.as_ref())
            && same_error(self.subject.as_ref(), other.subject.as_ref())
    }
}

/// Every known divergence of one PostgreSQL major version.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnownDivergences {
    pub schema_version: u32,
    pub postgres_major: u32,
    /// What each cause means.
    pub causes: BTreeMap<String, String>,
    pub files: BTreeMap<String, Vec<KnownDivergence>>,
}

impl KnownDivergences {
    fn path(postgres_major: u32) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("baselines")
            .join(format!(
                "known-divergences-postgresql-{postgres_major}.json"
            ))
    }

    /// Read the pins, and check that each one names a cause that the file
    /// describes.
    pub fn load(postgres_major: u32) -> Self {
        let path = Self::path(postgres_major);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        let known: Self = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("cannot parse {}: {error}", path.display()));
        assert_eq!(known.postgres_major, postgres_major, "{}", path.display());
        for (file, pins) in &known.files {
            for pin in pins {
                assert!(
                    known.causes.contains_key(&pin.cause),
                    "{file} item {}: the cause {:?} is not described in {}",
                    pin.item,
                    pin.cause,
                    path.display()
                );
            }
        }
        known
    }

    pub fn save(&self) {
        let path = Self::path(self.postgres_major);
        let mut text = serde_json::to_string_pretty(self).expect("serialise known divergences");
        text.push('\n');
        std::fs::write(&path, text)
            .unwrap_or_else(|error| panic!("cannot write {}: {error}", path.display()));
    }

    /// The pins of one corpus file that apply to a run. The pins of
    /// `newer_grammar` apply only when the Grammar Version is newer than the
    /// server.
    pub fn of_file(&self, name: &str, newer_grammar: bool) -> Vec<KnownDivergence> {
        self.files
            .get(name)
            .into_iter()
            .flatten()
            .filter(|pin| newer_grammar || !pin.newer_grammar)
            .cloned()
            .collect()
    }

    /// The number of pins of one corpus file that apply only to a newer
    /// Grammar Version.
    pub fn of_newer_grammar(&self, name: &str) -> usize {
        self.of_file(name, true).len() - self.of_file(name, false).len()
    }

    /// Remove the pins that a run of `file` did not match.
    pub fn remove(&mut self, file: &str, stale: &[KnownDivergence]) {
        if let Some(pins) = self.files.get_mut(file) {
            pins.retain(|pin| !stale.contains(pin));
            if pins.is_empty() {
                self.files.remove(file);
            }
        }
    }

    /// The number of pins for each cause.
    pub fn counts(&self) -> BTreeMap<&str, usize> {
        let mut counts = BTreeMap::new();
        for pin in self.files.values().flatten() {
            *counts.entry(pin.cause.as_str()).or_default() += 1;
        }
        counts
    }
}
