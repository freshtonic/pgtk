//! The regression corpus: PostgreSQL's `src/test/regress/sql/*.sql`, as psql
//! sends it to the server.
//!
//! Each PostgreSQL version is tested with the scripts of its own pinned
//! release (`packages/pgtk-oracle/pins.tsv`), read from the object store of
//! the `vendor/postgres` submodule. PostgreSQL 14 keeps ten more scripts in
//! `src/test/regress/input`, where pg_regress fills in the paths of the
//! machine. The harness leaves the placeholders of those paths, such as
//! `@libdir@`, as they are.
//!
//! The scripts are psql documents. `pgtk-psql` derives the submissions: a
//! submission is one query string that psql sends, the text of one query
//! buffer, with psql's own rewrites (`\\;` and a send command become `;`, and
//! a variable becomes its value). Only a submission of server SQL is a
//! statement.

use std::path::{Path, PathBuf};
use std::process::Command;

use pgtk_analyze::TargetVersion;

#[path = "../../../pgtk-psql/tests/support/derive.rs"]
mod derive;

/// The pinned PostgreSQL releases: `feature<TAB>ref<TAB>commit`.
const PINS: &str = include_str!("../../../pgtk-oracle/pins.tsv");

/// Where PostgreSQL keeps its regression tests.
const REGRESS: &str = "src/test/regress";

/// The vendored PostgreSQL repository, the `vendor/postgres` submodule at the
/// repository root. Its checkout is one release, so the tests read each
/// corpus from its object store, not from its checkout.
fn postgres_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/postgres")
}

/// Runs git in the vendored PostgreSQL repository and returns its output, or
/// why it failed.
fn git(arguments: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(postgres_dir())
        .args(arguments)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(output.stdout)
}

/// What one item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    /// A submission of server SQL.
    Statement,
    /// An empty query: the server has nothing to parse, so there is nothing
    /// to compare, and the harness does not count it.
    Empty,
    /// A submission that is not server SQL: an interpolation of a variable
    /// that is not set, or an unknown meta-command.
    Other,
}

/// One submission of one corpus file.
#[derive(Clone, Debug)]
pub struct Item {
    pub kind: ItemKind,
    /// The query string that psql sends.
    pub text: String,
}

/// The regression scripts of one pinned PostgreSQL release.
pub struct Corpus {
    commit: &'static str,
    /// The path of each script, by the name that the schedule gives it.
    scripts: std::collections::BTreeMap<String, String>,
}

impl Corpus {
    /// The corpus of the pinned release of `version`.
    ///
    /// # Panics
    ///
    /// Panics when the object store of `vendor/postgres` does not hold the
    /// pinned commit.
    pub fn of(version: TargetVersion) -> Self {
        let commit = PINS
            .lines()
            .filter_map(|line| line.strip_prefix(version.feature())?.strip_prefix('\t'))
            .find_map(|pin| Some(pin.split_once('\t')?.1))
            .unwrap_or_else(|| panic!("pins.tsv has no {}", version.feature()));
        if let Err(error) = git(&["cat-file", "-e", &format!("{commit}^{{commit}}")]) {
            panic!(
                "vendor/postgres does not hold the commit {commit} of {} ({error}); run \
                 `packages/pgtk-sql/scripts/fetch-postgres-pins`",
                version.feature()
            );
        }
        let mut scripts = std::collections::BTreeMap::new();
        for (directory, extension) in [("sql", ".sql"), ("input", ".source")] {
            let tree = format!("{commit}:{REGRESS}/{directory}");
            // Only PostgreSQL 14 has the `input` directory.
            let Ok(listing) = git(&["ls-tree", "--name-only", &tree]) else {
                continue;
            };
            for file in String::from_utf8_lossy(&listing).lines() {
                if let Some(name) = file.strip_suffix(extension) {
                    scripts.insert(name.to_owned(), format!("{REGRESS}/{directory}/{file}"));
                }
            }
        }
        Self { commit, scripts }
    }

    /// The PostgreSQL commit of the corpus.
    pub fn commit(&self) -> &str {
        self.commit
    }

    /// The text of one file of the release. One script, for a collation of
    /// Windows, is not UTF-8. Its other bytes are in names that both sides read
    /// alike, so a replacement character stands for each of them.
    fn file(&self, path: &str) -> String {
        let spec = format!("{}:{path}", self.commit);
        let bytes = git(&["cat-file", "-p", &spec])
            .unwrap_or_else(|error| panic!("cannot read {spec} from vendor/postgres: {error}"));
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// The submissions of one script, in order. `None` when the release has no
    /// script of that name.
    pub fn submissions(&self, name: &str) -> Option<Vec<Item>> {
        let source = self.file(self.scripts.get(name)?);
        let derived = derive::derive(name, &source);
        Some(
            derived
                .kinds
                .chars()
                .zip(derived.texts)
                .map(|(kind, text)| Item {
                    kind: match kind {
                        'S' => ItemKind::Statement,
                        'E' => ItemKind::Empty,
                        _ => ItemKind::Other,
                    },
                    text,
                })
                .collect(),
        )
    }

    /// The groups in which pg_regress runs the scripts, from
    /// `parallel_schedule`.
    ///
    /// Later scripts depend on tables that earlier ones make, so the replay
    /// must follow this order. The scripts of one group run in the listed
    /// order, which is one valid serialisation of the group.
    pub fn schedule(&self) -> Vec<Vec<String>> {
        self.file(&format!("{REGRESS}/parallel_schedule"))
            .lines()
            .filter_map(|line| line.strip_prefix("test:"))
            .map(|names| names.split_whitespace().map(str::to_owned).collect())
            .collect()
    }
}
