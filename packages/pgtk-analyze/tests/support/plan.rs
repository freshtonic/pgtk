//! The replay plan: every corpus file in schedule order. A [`Run`] gives the
//! statements of one file, for the snapshot pass and for the comparison pass
//! alike.

use std::collections::VecDeque;

use super::corpus::{Corpus, ItemKind};
use super::oracle::Executed;
use super::replay::{Shape, parse, statements};
use super::script::{Paths, Script};

/// One corpus item, ready to run or compare.
#[derive(Clone, Debug)]
pub struct PlannedItem {
    /// The statement as psql sends it, when the submission is server SQL.
    pub sql: Option<String>,
    /// The query string, when it is not server SQL.
    pub other: Option<String>,
    /// What `pgtk-sql` made of it.
    pub shape: Shape,
    /// Whether psql sends it as server SQL at all.
    pub kind: ItemKind,
}

/// One corpus file with its position in the schedule.
#[derive(Clone, Debug)]
pub struct PlannedFile {
    pub name: String,
    /// Index of the schedule group the file belongs to.
    pub group: usize,
    /// Index of the file inside its group.
    pub index: usize,
    script: Script,
}

impl PlannedFile {
    /// The file from its start.
    pub fn run(&self) -> Run {
        Run {
            script: self.script.clone(),
            pending: VecDeque::new(),
        }
    }
}

/// One pass over a file. What a statement is can depend on the answers to the
/// statements before it, so the caller reports each answer.
pub struct Run {
    script: Script,
    /// The other statements of the submission that the run is in.
    pending: VecDeque<PlannedItem>,
}

impl Run {
    /// The next item.
    pub fn item(&mut self) -> Option<PlannedItem> {
        if self.pending.is_empty() {
            let item = self.script.submission()?;
            match item.kind {
                ItemKind::Statement => {
                    self.pending
                        .extend(statements(&item.text).into_iter().map(|sql| PlannedItem {
                            shape: parse(&sql).unwrap_or(Shape::UNPARSED),
                            sql: Some(sql),
                            other: None,
                            kind: item.kind,
                        }));
                }
                ItemKind::Empty | ItemKind::Unset | ItemKind::Other => {
                    self.pending.push_back(PlannedItem {
                        sql: None,
                        other: (item.kind != ItemKind::Empty).then_some(item.text),
                        shape: Shape::UNPARSED,
                        kind: item.kind,
                    })
                }
            }
        }
        self.pending.pop_front()
    }

    /// Report what the server answered to the last item. psql reads the
    /// answer to a whole submission, which is the answer to its last
    /// statement.
    pub fn executed(&mut self, answer: &Executed) {
        if self.pending.is_empty() {
            self.script.executed(answer);
        }
    }
}

/// The whole corpus, grouped as `parallel_schedule` groups it.
#[derive(Debug)]
pub struct Plan {
    pub groups: Vec<Vec<PlannedFile>>,
}

impl Plan {
    /// Read the whole corpus. The scripts use the paths `paths`.
    pub fn build(corpus: &Corpus, paths: &Paths) -> Self {
        let mut groups = Vec::new();
        for names in corpus.schedule() {
            let group = groups.len();
            let mut files = Vec::new();
            for name in names {
                let Some(script) = corpus.script(&name, paths) else {
                    continue;
                };
                files.push(PlannedFile {
                    name: format!("{name}.sql"),
                    group,
                    index: files.len(),
                    script,
                });
            }
            if !files.is_empty() {
                groups.push(files);
            }
        }
        Self { groups }
    }

    /// Every file in schedule order.
    pub fn files(&self) -> impl Iterator<Item = &PlannedFile> {
        self.groups.iter().flatten()
    }
}
