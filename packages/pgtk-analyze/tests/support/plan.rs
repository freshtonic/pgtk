//! The replay plan: every corpus file in schedule order, every statement of
//! every psql submission parsed once, so both the snapshot pass and the
//! comparison pass work from the same view of the corpus.

use super::corpus::{Corpus, ItemKind};
use super::replay::{Shape, parse, statements};

/// One corpus item, ready to run or compare.
#[derive(Clone, Debug)]
pub struct PlannedItem {
    /// The statement as psql sends it, when the submission is server SQL.
    pub sql: Option<String>,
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
    pub items: Vec<PlannedItem>,
}

/// The whole corpus, grouped as `parallel_schedule` groups it.
#[derive(Debug)]
pub struct Plan {
    pub groups: Vec<Vec<PlannedFile>>,
}

impl Plan {
    /// Read and parse the whole corpus.
    pub fn build(corpus: &Corpus) -> Self {
        let mut groups = Vec::new();
        for names in corpus.schedule() {
            let group = groups.len();
            let mut files = Vec::new();
            for name in names {
                let Some(submissions) = corpus.submissions(&name) else {
                    continue;
                };
                let items = submissions
                    .into_iter()
                    .flat_map(|item| match item.kind {
                        ItemKind::Statement => statements(&item.text)
                            .into_iter()
                            .map(|sql| PlannedItem {
                                shape: parse(&sql).unwrap_or(Shape::UNPARSED),
                                sql: Some(sql),
                                kind: item.kind,
                            })
                            .collect::<Vec<_>>(),
                        ItemKind::Empty | ItemKind::Other => vec![PlannedItem {
                            sql: None,
                            shape: Shape::UNPARSED,
                            kind: item.kind,
                        }],
                    })
                    .collect::<Vec<_>>();
                files.push(PlannedFile {
                    name: format!("{name}.sql"),
                    group,
                    index: files.len(),
                    items,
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
