//! The railroad diagrams of the SQL grammar as a set of HTML pages.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use recursa_codegen::diagrams::{DiagramNode, DiagramPlan, NodeDiagramPlan, render_svg};

use crate::names::{plain_name, slug};
use crate::version::Version;

/// The crate that holds the grammar.
const GRAMMAR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../pgtk-sql-grammar");
/// The node of the start page.
const START: &str = "ast::Statement";
/// Marks a page of this task, so that a later run knows that it can replace the pages.
const GENERATOR: &str = "<meta name=\"generator\" content=\"pgtk railroad diagrams\">";
/// The directory of every page except the start page.
const NODES: &str = "nodes";

/// What the pages say about one node.
struct Entry<'plan> {
    node: &'plan NodeDiagramPlan,
    /// The title of the page and the label of each box of the node.
    name: String,
    /// The origin of the node, as the page states it.
    since: String,
}

/// Writes the pages of `version` to `out`, and returns their number.
pub fn write(version: Version, out: &Path) -> Result<usize, String> {
    let plans = plans(version)?;
    let pages = render(version, &plans)?;
    clear(out)?;
    fs::create_dir_all(out.join(NODES)).map_err(|error| failed(out, &error))?;
    let style = ("style.css".to_owned(), include_str!("style.css").to_owned());
    let count = pages.len();
    for (path, content) in pages.into_iter().chain([style]) {
        let path = out.join(path);
        fs::write(&path, content).map_err(|error| failed(&path, &error))?;
    }
    Ok(count)
}

/// Removes the pages of an earlier run. A directory with other content is an error.
fn clear(out: &Path) -> Result<(), String> {
    let occupied = match fs::read_dir(out) {
        Ok(mut entries) => entries.next().is_some(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(failed(out, &error)),
    };
    if !occupied {
        return Ok(());
    }
    let ours = fs::read_to_string(out.join("index.html"))
        .is_ok_and(|start_page| start_page.contains(GENERATOR));
    if !ours {
        return Err(format!(
            "{} is not empty, and this task did not write it",
            out.display()
        ));
    }
    let nodes = out.join(NODES);
    if nodes.exists() {
        fs::remove_dir_all(&nodes).map_err(|error| failed(&nodes, &error))?;
    }
    Ok(())
}

fn failed(path: &Path, error: &std::io::Error) -> String {
    format!("{}: {error}", path.display())
}

/// Plans the diagrams of each version up to `last`. The earlier ones tell when a node came.
fn plans(last: Version) -> Result<Vec<(Version, DiagramPlan)>, String> {
    std::thread::scope(|scope| {
        let workers = Version::through(last)
            .map(|version| {
                scope.spawn(move || {
                    let features = version.features();
                    recursa_codegen::diagram_plan(
                        GRAMMAR,
                        "src/lib.rs",
                        features.iter().map(String::as_str),
                    )
                    .map(|plan| (version, plan))
                    .map_err(|error| format!("the grammar of {version}: {error}"))
                })
            })
            .collect::<Vec<_>>();
        workers
            .into_iter()
            .map(|worker| worker.join().expect("the grammar analysis does not panic"))
            .collect()
    })
}

/// Renders each page as its path and its content. The last plan is the one to draw.
fn render(
    version: Version,
    plans: &[(Version, DiagramPlan)],
) -> Result<Vec<(String, String)>, String> {
    let (_, plan) = plans.last().ok_or("there is no version to draw")?;
    let entries = entries(plans)?;
    let tokens = plan
        .tokens
        .iter()
        .map(|token| {
            let name = if token.label == token.pattern {
                plain_name(&token.ident)
            } else {
                token.label.clone()
            };
            (token.ident.as_str(), (name, token.pattern.as_str()))
        })
        .collect::<BTreeMap<_, _>>();
    entries
        .iter()
        .map(|(key, entry)| {
            let page = Page {
                entries: &entries,
                tokens: &tokens,
                start: *key == START,
            };
            let diagram = page.present(&entry.node.production)?;
            Ok((
                page_path(key, &entry.name),
                page.html(version, entry, &render_svg(&diagram, &entry.name, "")),
            ))
        })
        .collect()
}

/// Returns the nodes that a statement can hold, with what their pages say.
fn entries(plans: &[(Version, DiagramPlan)]) -> Result<BTreeMap<&str, Entry<'_>>, String> {
    let mut first = BTreeMap::new();
    for (version, plan) in plans {
        for key in reachable(plan)?.into_keys() {
            first.entry(key.to_owned()).or_insert(*version);
        }
    }
    let (_, plan) = plans.last().ok_or("there is no version to draw")?;
    let mut names = BTreeMap::new();
    let mut entries = BTreeMap::new();
    let mut repeated = Vec::new();
    for (key, node) in reachable(plan)? {
        if let Some(unknown) = node
            .metadata
            .keys()
            .find(|entry| !["name", "description", "since"].contains(&entry.as_str()))
        {
            return Err(format!(
                "`#[meta({unknown} = ...)]` on `{key}` has no meaning"
            ));
        }
        let name = node
            .metadata
            .get("name")
            .cloned()
            .unwrap_or_else(|| plain_name(&node.ident));
        if let Some(other) = names.insert(slug(&name), key) {
            repeated.push(format!("`{other}` and `{key}` are both named `{name}`"));
        }
        let since = match node.metadata.get("since") {
            Some(feature) => Version::from_feature(feature)
                .ok_or_else(|| format!("`{key}` has an unknown version `{feature}`"))?,
            None => first[key],
        };
        entries.insert(
            key,
            Entry {
                node,
                name,
                since: since.since(),
            },
        );
    }
    if !repeated.is_empty() {
        return Err(format!(
            "give these nodes different names with `#[meta(name = \"...\")]`:\n{}",
            repeated.join("\n")
        ));
    }
    Ok(entries)
}

/// Returns the nodes that the start node leads to, and the start node.
fn reachable(plan: &DiagramPlan) -> Result<BTreeMap<&str, &NodeDiagramPlan>, String> {
    let nodes = plan
        .nodes
        .iter()
        .map(|node| (node.semantic_key.as_str(), node))
        .collect::<BTreeMap<_, _>>();
    let mut found = BTreeMap::new();
    let mut pending = vec![START];
    while let Some(key) = pending.pop() {
        if found.contains_key(key) {
            continue;
        }
        let node = *nodes
            .get(key)
            .ok_or_else(|| format!("the grammar has no node `{key}`"))?;
        found.insert(key, node);
        let mut references = BTreeSet::new();
        collect_references(&node.production, &mut references);
        pending.extend(references);
    }
    Ok(found)
}

/// Collects the nodes that one diagram links.
fn collect_references<'plan>(node: &'plan DiagramNode, references: &mut BTreeSet<&'plan str>) {
    match node {
        DiagramNode::NonTerminal { reference, .. } => {
            references.extend(reference.as_deref());
        }
        DiagramNode::Inline {
            reference, body, ..
        } => {
            references.insert(reference);
            collect_references(body, references);
        }
        DiagramNode::Annotated { body, .. } | DiagramNode::Optional(body) => {
            collect_references(body, references);
        }
        DiagramNode::Sequence(nodes) | DiagramNode::Choice(nodes) => {
            for node in nodes {
                collect_references(node, references);
            }
        }
        DiagramNode::Repeat { item, separator } => {
            collect_references(item, references);
            collect_references(separator, references);
        }
        DiagramNode::Empty
        | DiagramNode::Terminal(_)
        | DiagramNode::Comment(_)
        | DiagramNode::LinkedComment { .. } => {}
    }
}

/// Returns the path of the page of one node, relative to the output directory.
fn page_path(key: &str, name: &str) -> String {
    if key == START {
        "index.html".to_owned()
    } else {
        format!("{NODES}/{}.html", slug(name))
    }
}

/// What one page needs to name and link the boxes of its diagram.
struct Page<'plan> {
    entries: &'plan BTreeMap<&'plan str, Entry<'plan>>,
    /// The name and the regular expression of each token with no fixed text.
    tokens: &'plan BTreeMap<&'plan str, (String, &'plan str)>,
    /// Whether this is the start page, which is not in the directory of the other pages.
    start: bool,
}

impl Page<'_> {
    /// Returns the name of a node and the link from this page to its page.
    fn reference(&self, key: &str) -> Result<(String, String), String> {
        let entry = self
            .entries
            .get(key)
            .ok_or_else(|| format!("no page for `{key}`"))?;
        let path = page_path(key, &entry.name);
        let link = match path.strip_prefix("nodes/") {
            Some(sibling) if !self.start => sibling.to_owned(),
            None if !self.start => format!("../{path}"),
            _ => path,
        };
        Ok((entry.name.clone(), link))
    }

    /// Replaces the Rust names and links of a diagram, and leaves its shape.
    fn present(&self, node: &DiagramNode) -> Result<DiagramNode, String> {
        let present_all = |nodes: &[DiagramNode]| {
            nodes
                .iter()
                .map(|node| self.present(node))
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(match node {
            DiagramNode::NonTerminal {
                reference: Some(key),
                ..
            } => {
                let (label, link) = self.reference(key)?;
                DiagramNode::NonTerminal {
                    label,
                    link: Some(link),
                    reference: Some(key.clone()),
                }
            }
            DiagramNode::NonTerminal {
                label,
                reference: None,
                ..
            } => {
                let (name, pattern) = self
                    .tokens
                    .get(label.as_str())
                    .ok_or_else(|| format!("there is no token `{label}`"))?;
                DiagramNode::Annotated {
                    note: (*pattern).to_owned(),
                    body: Box::new(DiagramNode::NonTerminal {
                        label: name.clone(),
                        link: None,
                        reference: None,
                    }),
                }
            }
            DiagramNode::Inline {
                reference, body, ..
            } => {
                let (label, link) = self.reference(reference)?;
                DiagramNode::Inline {
                    label,
                    link: Some(link),
                    reference: reference.clone(),
                    body: Box::new(self.present(body)?),
                }
            }
            // The name of a variant.
            DiagramNode::LinkedComment { .. } => DiagramNode::Empty,
            DiagramNode::Empty | DiagramNode::Terminal(_) | DiagramNode::Comment(_) => node.clone(),
            DiagramNode::Annotated { note, body } => DiagramNode::Annotated {
                note: note.clone(),
                body: Box::new(self.present(body)?),
            },
            DiagramNode::Sequence(nodes) => {
                let mut nodes = present_all(nodes)?;
                nodes.retain(|node| *node != DiagramNode::Empty);
                match nodes.len() {
                    0 => DiagramNode::Empty,
                    1 => nodes.remove(0),
                    _ => DiagramNode::Sequence(nodes),
                }
            }
            DiagramNode::Choice(nodes) => DiagramNode::Choice(present_all(nodes)?),
            DiagramNode::Optional(node) => DiagramNode::Optional(Box::new(self.present(node)?)),
            DiagramNode::Repeat { item, separator } => DiagramNode::Repeat {
                item: Box::new(self.present(item)?),
                separator: Box::new(self.present(separator)?),
            },
        })
    }

    /// Writes the page around its diagram.
    fn html(&self, version: Version, entry: &Entry<'_>, svg: &str) -> String {
        let root = if self.start { "" } else { "../" };
        let name = escape(&entry.name);
        let description = entry
            .node
            .metadata
            .get("description")
            .map(|text| format!("<p>{}</p>\n", escape(text)))
            .unwrap_or_default();
        format!(
            "<!DOCTYPE html>\n\
             <html lang=\"en\">\n\
             <head>\n\
             <meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             {GENERATOR}\n\
             <title>{name} - {version} grammar</title>\n\
             <link rel=\"stylesheet\" href=\"{root}style.css\">\n\
             </head>\n\
             <body>\n\
             <header><a href=\"{root}index.html\">{version} grammar</a></header>\n\
             <main>\n\
             <h1>{name}</h1>\n\
             {description}\
             <p class=\"since\">Since {since}</p>\n\
             <div class=\"diagram\">{svg}</div>\n\
             </main>\n\
             </body>\n\
             </html>\n",
            since = entry.since,
        )
    }
}

/// Escapes text for HTML.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reference to a node, as Recursa plans it.
    fn node(key: &str) -> DiagramNode {
        DiagramNode::NonTerminal {
            label: "RustName".to_owned(),
            link: Some("struct.RustName.html".to_owned()),
            reference: Some(key.to_owned()),
        }
    }

    fn planned(key: &str, metadata: &[(&str, &str)], production: DiagramNode) -> NodeDiagramPlan {
        NodeDiagramPlan {
            semantic_key: key.to_owned(),
            ident: key.rsplit("::").next().expect("a name").to_owned(),
            public_path: None,
            metadata: metadata
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect(),
            production,
        }
    }

    fn plan(nodes: Vec<NodeDiagramPlan>) -> DiagramPlan {
        DiagramPlan {
            grammar_name: "crate".to_owned(),
            anchor_depth: 0,
            nodes,
            tokens: vec![recursa_codegen::diagrams::TokenDiagramPlan {
                semantic_key: "tokens::UnicodeStringLit".to_owned(),
                ident: "UnicodeStringLit".to_owned(),
                pattern: "U&'[^']*'".to_owned(),
                label: "U&'[^']*'".to_owned(),
                public_path: None,
                production: DiagramNode::Empty,
            }],
            fixed_tokens: Vec::new(),
        }
    }

    fn version(feature: &str) -> Version {
        Version::from_feature(feature).expect("a supported version")
    }

    /// A statement that holds a `LoadStmt`, which holds a token and a statement.
    fn sample() -> DiagramPlan {
        plan(vec![
            planned(
                START,
                &[("name", "SQL Statement")],
                DiagramNode::Choice(vec![DiagramNode::Sequence(vec![
                    DiagramNode::LinkedComment {
                        label: "LoadVariant".to_owned(),
                        link: Some("enum.Statement.html#variant.LoadVariant".to_owned()),
                    },
                    node("ast::LoadStmt"),
                ])]),
            ),
            planned(
                "ast::LoadStmt",
                &[("description", "Load a <file>.")],
                DiagramNode::Sequence(vec![
                    DiagramNode::Terminal("LOAD".to_owned()),
                    DiagramNode::NonTerminal {
                        label: "UnicodeStringLit".to_owned(),
                        link: Some("type.UnicodeStringLit.html".to_owned()),
                        reference: None,
                    },
                    node(START),
                ]),
            ),
            planned("ast::Unused", &[], DiagramNode::Empty),
        ])
    }

    #[test]
    fn pages_hold_plain_names_relative_links_and_the_expression_of_a_token() {
        let older = plan(vec![planned(START, &[], DiagramNode::Empty)]);
        let plans = [(version("pg14"), older), (version("pg15"), sample())];
        let pages = render(version("pg15"), &plans)
            .expect("the sample renders")
            .into_iter()
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            pages.keys().collect::<Vec<_>>(),
            ["index.html", "nodes/load-statement.html"]
        );
        let start = &pages["index.html"];
        assert!(start.contains(
            "<h1>SQL Statement</h1>\n<p class=\"since\">Since PostgreSQL 14 or earlier</p>"
        ));
        assert!(start.contains("href=\"nodes/load-statement.html\""));
        let load = &pages["nodes/load-statement.html"];
        assert!(load.contains(
            "<h1>Load Statement</h1>\n<p>Load a &lt;file&gt;.</p>\n\
             <p class=\"since\">Since PostgreSQL 15</p>\n<div class=\"diagram\">"
        ));
        assert!(load.contains("href=\"../index.html\""));
        assert!(load.contains(">Unicode String Literal</text>"));
        assert!(
            load.contains("<title>U&amp;&#x27;&#91;^&#x27;&#93;*&#x27;</title>"),
            "{load}"
        );
        for page in pages.values() {
            for rust in ["RustName", "LoadVariant", "LoadStmt", "StringLit", "ast::"] {
                assert!(!page.contains(rust), "{rust}: {page}");
            }
        }
    }

    #[test]
    fn metadata_can_state_an_older_version() {
        let mut sample = sample();
        sample.nodes[1]
            .metadata
            .insert("since".to_owned(), "pg14".to_owned());
        let plans = [
            (
                version("pg14"),
                plan(vec![planned(START, &[], DiagramNode::Empty)]),
            ),
            (version("pg15"), sample),
        ];
        let entries = entries(&plans).expect("the sample has names");
        assert_eq!(entries["ast::LoadStmt"].since, "PostgreSQL 14 or earlier");
    }

    #[test]
    fn a_repeated_name_and_an_unknown_key_are_errors() {
        for (key, value, message) in [
            ("name", "SQL Statement", "are both named"),
            ("title", "Load", "has no meaning"),
            ("since", "pg13", "unknown version"),
        ] {
            let mut sample = sample();
            sample.nodes[1]
                .metadata
                .insert(key.to_owned(), value.to_owned());
            let plans = [(version("pg19"), sample)];
            let error = entries(&plans).err().unwrap_or_default();
            assert!(error.contains(message), "{key}: {error}");
        }
    }

    #[test]
    fn a_directory_with_other_content_is_refused() {
        let out = tempfile::tempdir().expect("a temporary directory");
        clear(out.path()).expect("an empty directory is free");
        fs::write(out.path().join("index.html"), "mine").expect("write a file");
        assert!(clear(out.path()).is_err());
        fs::write(out.path().join("index.html"), GENERATOR).expect("write a page");
        fs::create_dir(out.path().join(NODES)).expect("make the directory of pages");
        clear(out.path()).expect("an earlier run is replaced");
        assert!(!out.path().join(NODES).exists());
    }
}
