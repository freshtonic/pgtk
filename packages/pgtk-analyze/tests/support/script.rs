//! One script of the corpus while it runs.
//!
//! What psql sends depends on what the server answered: `\gset` puts the
//! columns of a row into variables, and `LAST_ERROR_MESSAGE` holds the message
//! of the last error. A [`Script`] therefore gives its submissions one at a
//! time, and [`Script::executed`] tells it the answer to each one.
//!
//! The script takes an answer in by writing it into its own source, as the
//! `\set` commands that have the same effect, and derives the submissions
//! again. The submissions before that place stay as they are, so the script
//! goes on with the next one.

use std::ops::Range;
use std::path::PathBuf;

use pgtk_psql::Variables;
use pgtk_psql::ast::{PsqlItem, SendCommand, Terminator};

use super::corpus::{Item, ItemKind, submissions};
use super::oracle::Executed;

/// The variable in which psql keeps the message of the last error.
const LAST_ERROR: &str = "LAST_ERROR_MESSAGE";

/// The paths of the machine that pg_regress gives the scripts. A script reads
/// them with `\getenv`, and one of PostgreSQL 14 has a placeholder for each.
#[derive(Clone, Debug)]
pub struct Paths {
    /// The directory of the regression tests, which holds `data`.
    pub source: PathBuf,
    /// A directory in which the scripts may write.
    pub build: PathBuf,
    /// The directory of the `regress` library.
    pub libraries: PathBuf,
}

impl Paths {
    /// The variable, the placeholder and the value of each path.
    fn values(&self) -> [(&'static str, &'static str, String); 4] {
        let suffix = std::env::consts::DLL_SUFFIX;
        // PostgreSQL before 16 names a loadable library `.so` on macOS too.
        let suffix = if self.libraries.join(format!("regress{suffix}")).exists() {
            suffix
        } else {
            ".so"
        };
        [
            (
                "abs_srcdir",
                "@abs_srcdir@",
                self.source.display().to_string(),
            ),
            (
                "abs_builddir",
                "@abs_builddir@",
                self.build.display().to_string(),
            ),
            ("libdir", "@libdir@", self.libraries.display().to_string()),
            ("dlsuffix", "@DLSUFFIX@", suffix.to_owned()),
        ]
    }

    /// Set the variables that the scripts read from the environment.
    pub fn bind(&self, variables: &mut Variables) {
        for (name, _, value) in self.values() {
            variables.set(name, value);
        }
        variables.set("DBNAME", super::oracle::DATABASE);
    }

    /// Replace the placeholders of a script of PostgreSQL 14.
    pub fn fill_in(&self, source: &str) -> String {
        self.values()
            .into_iter()
            .fold(source.to_owned(), |source, (_, placeholder, value)| {
                source.replace(placeholder, &value)
            })
    }
}

/// One script and the place it has reached.
#[derive(Clone, Debug)]
pub struct Script {
    name: String,
    source: String,
    variables: Variables,
    items: Vec<Item>,
    /// The extent of each item in the source.
    extents: Vec<Range<usize>>,
    /// How many items [`Script::submission`] has given.
    given: usize,
}

impl Script {
    pub fn new(name: &str, source: String, variables: Variables) -> Self {
        let (items, extents) = submissions(name, &source, &variables);
        Self {
            name: name.to_owned(),
            source,
            variables,
            items,
            extents,
            given: 0,
        }
    }

    /// The next submission.
    pub fn submission(&mut self) -> Option<Item> {
        let mut item = self.items.get(self.given)?.clone();
        self.given += 1;
        // `\lo_import` sets `LASTOID` in psql, and the harness does not run it.
        // Every other variable that a script sets is known here.
        if item.kind == ItemKind::Unset && !self.source.contains("\\lo_import") {
            item.kind = ItemKind::Statement;
        }
        Some(item)
    }

    /// Take in the server's answer to the last submission.
    pub fn executed(&mut self, answer: &Executed) {
        let extent = self.extents[self.given - 1].clone();
        match answer {
            Executed::Accepted(rows) => {
                // psql refuses any number of rows but one, and changes no
                // variable.
                let [row] = &rows[..] else { return };
                let Some((command, prefix)) = self.gset(&extent) else {
                    return;
                };
                let assignments = row
                    .iter()
                    .map(|(column, value)| {
                        assignment(&format!("{prefix}{column}"), value.as_deref())
                    })
                    .collect::<String>();
                self.rewrite(command, &format!("\\g \\\\ {assignments}"));
            }
            Executed::Rejected(message) => {
                if self.source[extent.end..].contains(LAST_ERROR) {
                    let assignment = assignment(LAST_ERROR, Some(message));
                    self.rewrite(extent.end..extent.end, &format!(" {assignment}"));
                }
            }
        }
    }

    /// The `\gset` that ends the submission of `extent`, and its prefix.
    fn gset(&self, extent: &Range<usize>) -> Option<(Range<usize>, String)> {
        if !self.source[extent.clone()].contains("\\gset") {
            return None;
        }
        let document = pgtk_psql::parse(&self.source).expect("the script parsed before");
        document.items.iter().find_map(|item| {
            let PsqlItem::Terminator(Terminator::Send(send @ SendCommand::Gset(_))) = item else {
                return None;
            };
            let start = send.text().as_ptr() as usize - self.source.as_ptr() as usize;
            let place = start..start + send.text().len();
            if place.end != extent.end {
                return None;
            }
            // No script of the corpus has a variable in the prefix.
            let prefix = send
                .command()
                .arguments()
                .first()
                .and_then(|prefix| prefix.value(&self.variables))
                .unwrap_or_default();
            Some((place, prefix))
        })
    }

    /// Replace the text of `place`, which changes no submission up to the last
    /// one given.
    fn rewrite(&mut self, place: Range<usize>, text: &str) {
        self.source.replace_range(place, text);
        (self.items, self.extents) = submissions(&self.name, &self.source, &self.variables);
    }
}

/// The psql command that sets `name` to `value`, or unsets it for a null. `\\`
/// ends it, so that the rest of the line stays as it is.
fn assignment(name: &str, value: Option<&str>) -> String {
    let Some(value) = value else {
        return format!("\\unset {name} \\\\ ");
    };
    let mut quoted = String::new();
    for character in value.chars() {
        match character {
            '\n' => quoted.push_str("\\n"),
            '\'' | '\\' => quoted.extend(['\\', character]),
            _ => quoted.push(character),
        }
    }
    format!("\\set {name} '{quoted}' \\\\ ")
}
