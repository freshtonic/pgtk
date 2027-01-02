//! The official descriptions of the grammar, as `scripts/update-postgres-docs` wrote them.

use std::collections::BTreeMap;
use std::fs;

use crate::version::Version;

const DIRECTORY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/postgres-docs");
/// The name of the record that holds the copyright notice.
const NOTICE: &str = "COPYRIGHT";

/// What the documentation of PostgreSQL says about one page, section or term.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Description {
    /// Such as `CREATE INDEX: UNIQUE`.
    pub title: String,
    /// The address of the official text.
    pub href: String,
    /// The text, as HTML.
    pub text: String,
    /// The official page says more than `text`.
    pub more: bool,
}

/// The descriptions of one version, by reference.
#[derive(Debug, Default)]
pub struct Docs {
    /// A reference that this version does not document has no description.
    descriptions: BTreeMap<String, Option<Description>>,
    /// The copyright notice and the licence of the text.
    pub notice: String,
}

impl Docs {
    /// Reads the descriptions of one version.
    pub fn read(version: Version) -> Result<Self, String> {
        let path = format!("{DIRECTORY}/{}.txt", version.feature());
        let text = fs::read_to_string(&path).map_err(|error| format!("{path}: {error}"))?;
        Self::parse(version, &text).map_err(|error| format!("{path}: {error}"))
    }

    pub fn parse(version: Version, text: &str) -> Result<Self, String> {
        let site = format!("https://www.postgresql.org/docs/{}/", version.number());
        let mut docs = Self::default();
        let mut name = None;
        for line in text.lines() {
            if let Some(reference) = line.strip_prefix('[').and_then(|it| it.strip_suffix(']')) {
                name = Some(reference.to_owned());
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let name = name.clone().ok_or("text before the first reference")?;
            if name == NOTICE {
                docs.notice += line.strip_prefix("notice").unwrap_or(line).trim();
                docs.notice.push('\n');
                continue;
            }
            let entry = docs.descriptions.entry(name).or_default();
            if line == "absent" {
                continue;
            }
            let description = entry.get_or_insert_default();
            if let Some(title) = line.strip_prefix("title ") {
                description.title = title.to_owned();
            } else if let Some(href) = line.strip_prefix("href ") {
                description.href = format!("{site}{href}");
            } else if line == "more" {
                description.more = true;
            } else {
                description.text += &line.replace("href=\"docs:", &format!("href=\"{site}"));
                description.text.push('\n');
            }
        }
        if docs.notice.is_empty() {
            return Err("there is no copyright notice".to_owned());
        }
        Ok(docs)
    }

    /// Returns the descriptions that `#[meta(docs = "...")]` names, without those that this version
    /// of PostgreSQL does not have.
    pub fn find(&self, references: &str) -> Result<Vec<&Description>, String> {
        let mut found = Vec::new();
        for reference in references.split("; ") {
            let description = self.descriptions.get(reference).ok_or_else(|| {
                format!("there is no text for `{reference}`: run scripts/update-postgres-docs")
            })?;
            found.extend(description);
        }
        Ok(found)
    }

    /// Returns the lines of the notice that name the owners of the copyright.
    pub fn owners(&self) -> impl Iterator<Item = &str> {
        self.notice
            .lines()
            .filter(|line| line.contains("Copyright (c)"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn version(feature: &str) -> Version {
        Version::from_feature(feature).expect("a supported version")
    }

    #[test]
    fn a_description_has_links_to_its_version() {
        let text = "# A comment.\n\n[COPYRIGHT]\nnotice Portions Copyright (c) 2026, A\nnotice\n\
                    notice Terms\n\n[a: B]\ntitle A: B\nhref a.html#B\n\
                    <p>See <a href=\"docs:c.html\">C</a>.</p>\nmore\n\n[d]\nabsent\n";
        let docs = Docs::parse(version("pg18"), text).expect("a complete file");
        assert_eq!(
            docs.find("a: B; d").expect("known references"),
            [&Description {
                title: "A: B".to_owned(),
                href: "https://www.postgresql.org/docs/18/a.html#B".to_owned(),
                text: "<p>See <a href=\"https://www.postgresql.org/docs/18/c.html\">C</a>.</p>\n"
                    .to_owned(),
                more: true,
            }]
        );
        assert!(docs.find("e").is_err());
        assert_eq!(docs.notice, "Portions Copyright (c) 2026, A\n\nTerms\n");
        assert_eq!(docs.owners().count(), 1);
        assert!(Docs::parse(version("pg18"), "[d]\nabsent\n").is_err());
    }

    /// Collects each `docs = "..."` in the source files of the grammar.
    fn references(directory: &Path, found: &mut Vec<String>) {
        for entry in fs::read_dir(directory).expect("the grammar") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                references(&path, found);
            } else {
                let source = fs::read_to_string(&path).expect("a source file");
                found.extend(
                    source
                        .lines()
                        .filter(|line| line.trim_start().starts_with("#[meta("))
                        .filter_map(|line| line.split_once("docs = \"")?.1.split_once('"'))
                        .map(|(docs, _)| docs.to_owned()),
                );
            }
        }
    }

    /// The website is built after a merge, so a missing description must fail here.
    #[test]
    fn every_reference_of_the_grammar_has_text() {
        let mut found = Vec::new();
        let grammar = concat!(env!("CARGO_MANIFEST_DIR"), "/../pgtk-sql-grammar/src");
        references(Path::new(grammar), &mut found);
        assert!(found.len() > 700, "{}", found.len());
        for version in Version::through(version("pg19")) {
            let docs = Docs::read(version).expect("the descriptions");
            for references in &found {
                let texts = docs.find(references).expect("a current file");
                if version.feature() == "pg19" {
                    assert_eq!(texts.len(), references.split("; ").count(), "{references}");
                }
            }
        }
    }
}
