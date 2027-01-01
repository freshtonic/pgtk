//! The railroad diagrams of the SQL grammar as a set of HTML pages.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use recursa_codegen::diagrams::{DiagramNode, DiagramPlan, NodeDiagramPlan};

use crate::diagram::{self, Part, Piece, Target, escape};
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
/// The directory of the fonts of `style.css`.
const FONTS: &str = "fonts";
/// The start page groups the statements that share a first word when there are more than this.
const FEW: usize = 5;

/// What the pages say about one node.
struct Entry<'plan> {
    node: &'plan NodeDiagramPlan,
    /// The title of the page and the label of each box of the node.
    name: String,
    /// The first version whose grammar has the node.
    since: Version,
}

/// The font files that `style.css` names, and their licence.
const FONT_FILES: [(&str, &[u8]); 6] = [
    ("OFL.txt", include_bytes!("fonts/OFL.txt")),
    (
        "source-code-pro-400.woff2",
        include_bytes!("fonts/source-code-pro-400.woff2"),
    ),
    (
        "source-code-pro-600.woff2",
        include_bytes!("fonts/source-code-pro-600.woff2"),
    ),
    (
        "source-sans-3-400.woff2",
        include_bytes!("fonts/source-sans-3-400.woff2"),
    ),
    (
        "source-sans-3-600.woff2",
        include_bytes!("fonts/source-sans-3-600.woff2"),
    ),
    (
        "source-serif-4.woff2",
        include_bytes!("fonts/source-serif-4.woff2"),
    ),
];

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
    let fonts = out.join(FONTS);
    fs::create_dir_all(&fonts).map_err(|error| failed(&fonts, &error))?;
    for (name, content) in FONT_FILES {
        let path = fonts.join(name);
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
    for directory in [NODES, FONTS] {
        let directory = out.join(directory);
        if directory.exists() {
            fs::remove_dir_all(&directory).map_err(|error| failed(&directory, &error))?;
        }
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
    let users = users(&entries);
    let statements = statements(&entries);
    entries
        .iter()
        .map(|(key, entry)| {
            let page = Page {
                version,
                entries: &entries,
                tokens: &tokens,
                users: &users,
                statements: &statements,
                key,
                entry,
            };
            let content = if *key == START {
                page.start()?
            } else {
                page.node()?
            };
            Ok((page_path(key, &entry.name), page.html(&content)))
        })
        .collect()
}

/// Returns the nodes whose diagrams name each node.
fn users<'plan>(
    entries: &BTreeMap<&'plan str, Entry<'plan>>,
) -> BTreeMap<&'plan str, BTreeSet<&'plan str>> {
    let mut users = BTreeMap::<_, BTreeSet<_>>::new();
    for (key, entry) in entries {
        let mut references = BTreeSet::new();
        collect_references(&entry.node.production, &mut references);
        for reference in references {
            if reference != *key {
                users.entry(reference).or_default().insert(*key);
            }
        }
    }
    users
}

/// One statement of the start page.
struct Statement<'plan> {
    key: &'plan str,
    /// `Create` of "Create Index Statement".
    verb: &'plan str,
    /// `Index` of "Create Index Statement". It is empty for a statement with one word.
    object: &'plan str,
}

impl Statement<'_> {
    fn name(&self) -> String {
        format!("{} {}", self.verb, self.object).trim().to_owned()
    }
}

/// Returns the alternatives of the start node, by name.
fn statements<'plan>(entries: &'plan BTreeMap<&'plan str, Entry<'plan>>) -> Vec<Statement<'plan>> {
    let mut references = Vec::new();
    alternatives(&entries[START].node.production, &mut references);
    let mut statements = references
        .into_iter()
        .filter_map(|key| {
            let name = &entries.get(key)?.name;
            let name = name.strip_suffix(" Statement").unwrap_or(name);
            let (verb, object) = name.split_once(' ').unwrap_or((name, ""));
            Some(Statement { key, verb, object })
        })
        .collect::<Vec<_>>();
    statements.sort_by_key(Statement::name);
    statements
}

/// Collects the outermost nodes of a diagram.
fn alternatives<'plan>(node: &'plan DiagramNode, references: &mut Vec<&'plan str>) {
    match node {
        DiagramNode::NonTerminal { reference, .. } => references.extend(reference.as_deref()),
        DiagramNode::Inline { reference, .. } => references.push(reference),
        DiagramNode::Annotated { body, .. } | DiagramNode::Optional(body) => {
            alternatives(body, references);
        }
        DiagramNode::Sequence(nodes) | DiagramNode::Choice(nodes) => {
            for node in nodes {
                alternatives(node, references);
            }
        }
        DiagramNode::Repeat { item, .. } => alternatives(item, references),
        DiagramNode::Empty
        | DiagramNode::Terminal(_)
        | DiagramNode::Comment(_)
        | DiagramNode::LinkedComment { .. } => {}
    }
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
        entries.insert(key, Entry { node, name, since });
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
    version: Version,
    entries: &'plan BTreeMap<&'plan str, Entry<'plan>>,
    /// The name and the regular expression of each token with no fixed text.
    tokens: &'plan BTreeMap<&'plan str, (String, &'plan str)>,
    /// The nodes whose diagrams name each node.
    users: &'plan BTreeMap<&'plan str, BTreeSet<&'plan str>>,
    statements: &'plan [Statement<'plan>],
    key: &'plan str,
    entry: &'plan Entry<'plan>,
}

impl Page<'_> {
    fn is_start(&self) -> bool {
        self.key == START
    }

    fn find(&self, key: &str) -> Result<&Entry<'_>, String> {
        self.entries
            .get(key)
            .ok_or_else(|| format!("no page for `{key}`"))
    }

    /// Returns a node as this page names and links it.
    fn target(&self, key: &str) -> Result<Target, String> {
        let entry = self.find(key)?;
        let path = page_path(key, &entry.name);
        let href = match path.strip_prefix("nodes/") {
            Some(sibling) if !self.is_start() => sibling.to_owned(),
            None if !self.is_start() => format!("../{path}"),
            _ => path,
        };
        Ok(Target {
            name: entry.name.clone(),
            href,
            since: (entry.since > self.entry.since).then(|| entry.since.number()),
        })
    }

    /// Turns the diagram of a Rust type into pieces with plain names, and leaves its shape.
    fn pieces(&self, node: &DiagramNode) -> Result<Vec<Piece>, String> {
        let rows = |nodes: &[DiagramNode]| {
            nodes
                .iter()
                .map(|node| self.pieces(node))
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(match node {
            // A variant name, and "0+" or "1+" beside a loop that shows the same.
            DiagramNode::Empty | DiagramNode::LinkedComment { .. } | DiagramNode::Comment(_) => {
                Vec::new()
            }
            DiagramNode::Terminal(word) => vec![Piece::Keyword(word.clone())],
            DiagramNode::NonTerminal {
                reference: Some(key),
                ..
            } => vec![Piece::Link(self.target(key)?)],
            DiagramNode::NonTerminal {
                label,
                reference: None,
                ..
            } => {
                let (name, pattern) = self
                    .tokens
                    .get(label.as_str())
                    .ok_or_else(|| format!("there is no token `{label}`"))?;
                vec![Piece::Token {
                    name: name.clone(),
                    pattern: (*pattern).to_owned(),
                }]
            }
            DiagramNode::Inline {
                reference, body, ..
            } => vec![Piece::Group {
                target: self.target(reference)?,
                body: self.pieces(body)?,
            }],
            DiagramNode::Annotated { body, .. } => self.pieces(body)?,
            DiagramNode::Sequence(nodes) => rows(nodes)?.into_iter().flatten().collect(),
            DiagramNode::Choice(nodes) => match rows(nodes)? {
                mut rows if rows.len() == 1 => rows.remove(0),
                rows => vec![Piece::Choice(rows)],
            },
            DiagramNode::Optional(node) => {
                let mut pieces = self.pieces(node)?;
                match pieces.as_mut_slice() {
                    [] => pieces,
                    [Piece::Choice(rows)] => vec![Piece::Optional(std::mem::take(rows))],
                    _ => vec![Piece::Optional(vec![pieces])],
                }
            }
            DiagramNode::Repeat { item, separator } => vec![Piece::Repeat {
                item: self.pieces(item)?,
                separator: self.pieces(separator)?,
            }],
        })
    }

    /// Writes the content of the page of one node.
    fn node(&self) -> Result<String, String> {
        let whole = self.pieces(&self.entry.node.production)?;
        let shortest = if self.statements.iter().any(|it| it.key == self.key) {
            shortest_form(&whole)
        } else {
            String::new()
        };
        let additions = self.additions(&whole);
        let (pieces, parts) = diagram::split(whole);
        Ok(format!(
            "<header class=\"in\">\n{navigation}{heading}{shortest}</header>\n\
             <div class=\"main\" role=\"group\" aria-label=\"{name} diagram\">{diagram}</div>\n\
             <div class=\"in\">\n\
             <p class=\"key\">{key}</p>\n\
             {parts}<div class=\"foot\">\n{additions}{users}</div>\n\
             </div>\n",
            navigation = self.navigation()?,
            heading = self.heading(
                self.entry
                    .node
                    .metadata
                    .get("description")
                    .map(String::as_str)
            ),
            name = escape(&self.entry.name),
            diagram = diagram::html(&pieces),
            key = reading_key(&pieces, !parts.is_empty()),
            parts = cards(&parts),
            users = self.used_in()?,
        ))
    }

    fn heading(&self, description: Option<&str>) -> String {
        let description = description
            .map(|text| format!("<p class=\"description\">{}</p>\n", escape(text)))
            .unwrap_or_default();
        format!(
            "<h1>{}</h1>\n{description}<p class=\"since\">Since {}</p>\n",
            escape(&self.entry.name),
            self.entry.since.since()
        )
    }

    /// Writes the link to the start page, and the statements about the same kind of object.
    fn navigation(&self) -> Result<String, String> {
        let mut related = String::new();
        if let Some(this) = self
            .statements
            .iter()
            .find(|it| it.key == self.key && !it.object.is_empty())
        {
            let same = self
                .statements
                .iter()
                .filter(|it| it.object == this.object)
                .collect::<Vec<_>>();
            if same.len() > 1 {
                related.push_str("<ul>");
                for statement in same {
                    let name = escape(&statement.name());
                    related += &if statement.key == self.key {
                        format!("<li><b aria-current=\"page\">{name}</b></li>")
                    } else {
                        let href = escape(&self.target(statement.key)?.href);
                        format!("<li><a href=\"{href}\">{name}</a></li>")
                    };
                }
                related.push_str("</ul>");
            }
        }
        Ok(format!(
            "<nav><a href=\"../index.html\">{} grammar</a>{related}</nav>\n",
            self.version
        ))
    }

    /// Writes what later versions added to the diagram. It is empty when they added nothing.
    fn additions(&self, pieces: &[Piece]) -> String {
        let mut names = BTreeMap::<String, BTreeSet<&str>>::new();
        collect_additions(pieces, &mut names);
        if names.is_empty() {
            return String::new();
        }
        let mut items = String::new();
        for version in Version::through(self.version).filter(|it| *it >= self.entry.since) {
            let number = version.number();
            let (class, text) = if version == self.entry.since {
                let earlier = if version.is_oldest() {
                    ", in this version or earlier"
                } else {
                    ""
                };
                (" class=\"new\"", format!("{}{earlier}", self.entry.name))
            } else if let Some(names) = names.get(&number) {
                let names = names.iter().copied().collect::<Vec<_>>();
                (" class=\"new\"", names.join(", "))
            } else {
                ("", String::new())
            };
            items += &format!(
                "<li{class}><strong>{number}</strong><span>{}</span></li>\n",
                escape(&text)
            );
        }
        format!(
            "<section class=\"versions\"><h2>New in each version</h2>\n<ol>\n{items}</ol></section>\n"
        )
    }

    /// Writes the pages whose diagrams name this node.
    fn used_in(&self) -> Result<String, String> {
        let Some(users) = self.users.get(self.key) else {
            return Ok(String::new());
        };
        let mut targets = users
            .iter()
            .map(|key| self.target(key))
            .collect::<Result<Vec<_>, _>>()?;
        targets.sort_by(|left, right| left.name.cmp(&right.name));
        let list = targets
            .iter()
            .map(|it| {
                format!(
                    "<li><a href=\"{}\">{}</a></li>\n",
                    escape(&it.href),
                    escape(&it.name)
                )
            })
            .collect::<String>();
        let list = format!("<ul>\n{list}</ul>");
        let list = if targets.len() > 24 {
            format!(
                "<details><summary>Show all {} diagrams</summary>\n{list}</details>",
                targets.len()
            )
        } else {
            list
        };
        Ok(format!(
            "<section class=\"users\"><h2>Used in</h2>\n{list}</section>\n"
        ))
    }

    /// Writes the content of the start page: each statement, by its first word.
    fn start(&self) -> Result<String, String> {
        let mut groups = BTreeMap::<&str, Vec<&Statement<'_>>>::new();
        for statement in self.statements {
            groups.entry(statement.verb).or_default().push(statement);
        }
        let mut verbs = String::new();
        let mut others = String::new();
        for (verb, statements) in groups {
            if statements.len() > FEW {
                let mut items = String::new();
                for statement in statements {
                    let target = self.target(statement.key)?;
                    items += &format!(
                        "<li><a href=\"{}\">{}</a>{}</li>\n",
                        escape(&target.href),
                        escape(statement.object),
                        target
                            .since
                            .map(|since| format!(" <small>since {since}</small>"))
                            .unwrap_or_default()
                    );
                }
                verbs += &format!(
                    "<section class=\"verb\"><h2><span class=\"keyword\">{}</span></h2>\n<ul>\n{items}</ul></section>\n",
                    escape(&verb.to_uppercase())
                );
            } else {
                for statement in statements {
                    let target = self.target(statement.key)?;
                    let entry = self.find(statement.key)?;
                    let description = entry.node.metadata.get("description");
                    others += &format!(
                        "<li><a class=\"node\" href=\"{}\">{}</a><span>{}{}</span></li>\n",
                        escape(&target.href),
                        escape(&statement.name()),
                        description.map(|text| escape(text)).unwrap_or_default(),
                        target
                            .since
                            .map(|since| format!(" <small>Since PostgreSQL {since}</small>"))
                            .unwrap_or_default()
                    );
                }
            }
        }
        let description = self.entry.node.metadata.get("description").cloned();
        let description =
            description.unwrap_or_else(|| format!("Every statement of {}, by name.", self.version));
        Ok(format!(
            "<header class=\"in\">\n<nav><b aria-current=\"page\">{} grammar</b></nav>\n{}</header>\n\
             <div class=\"in\">\n\
             <div class=\"verbs\">\n{verbs}</div>\n\
             <h2>Other statements</h2>\n\
             <ul class=\"others\">\n{others}</ul>\n\
             </div>\n",
            self.version,
            self.heading(Some(&description)),
        ))
    }

    /// Writes the page around its content.
    fn html(&self, content: &str) -> String {
        let root = if self.is_start() { "" } else { "../" };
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
             <main>\n\
             {content}\
             </main>\n\
             </body>\n\
             </html>\n",
            name = escape(&self.entry.name),
            version = self.version,
        )
    }
}

/// Collects the names that each later version added to a diagram.
fn collect_additions<'page>(
    pieces: &'page [Piece],
    names: &mut BTreeMap<String, BTreeSet<&'page str>>,
) {
    let mut add = |target: &'page Target| {
        if let Some(since) = &target.since {
            names.entry(since.clone()).or_default().insert(&target.name);
        }
    };
    for piece in pieces {
        match piece {
            Piece::Keyword(_) | Piece::Token { .. } => {}
            Piece::Link(target) => add(target),
            Piece::Group { target, .. } => add(target),
            Piece::Choice(_) | Piece::Optional(_) | Piece::Repeat { .. } => {}
        }
    }
    for piece in pieces {
        match piece {
            Piece::Keyword(_) | Piece::Token { .. } | Piece::Link(_) => {}
            Piece::Group { body, .. } => collect_additions(body, names),
            Piece::Choice(rows) | Piece::Optional(rows) => {
                for row in rows {
                    collect_additions(row, names);
                }
            }
            Piece::Repeat { item, separator } => {
                collect_additions(item, names);
                collect_additions(separator, names);
            }
        }
    }
}

/// Writes the shortest path through a statement, with a bracket under each group.
fn shortest_form(pieces: &[Piece]) -> String {
    format!(
        "<figure><figcaption>Shortest form</figcaption>\n<div class=\"form\">\n{}</div></figure>\n",
        shortest_spans(pieces)
    )
}

fn shortest_spans(pieces: &[Piece]) -> String {
    pieces
        .iter()
        .map(|piece| match piece {
            Piece::Optional(_) => String::new(),
            Piece::Repeat { item, .. } => shortest_spans(item),
            Piece::Group { target, body } => format!(
                "<span class=\"typed\"><span>{}</span><a href=\"{}\">{}</a></span>\n",
                shortest_words(body),
                escape(&target.href),
                escape(&target.name)
            ),
            _ => format!(
                "<span>{}</span>\n",
                shortest_words(std::slice::from_ref(piece))
            ),
        })
        .collect()
}

fn shortest_words(pieces: &[Piece]) -> String {
    diagram::shortest(pieces)
        .into_iter()
        .map(|piece| match piece {
            Piece::Keyword(word) => format!("<b>{}</b>", escape(word)),
            Piece::Link(Target { name, .. }) | Piece::Token { name, .. } => escape(name),
            _ => String::new(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Says how to read a diagram.
fn reading_key(pieces: &[Piece], has_parts: bool) -> String {
    let only_options = pieces.iter().all(|piece| {
        !matches!(
            piece,
            Piece::Choice(_) | Piece::Repeat { .. } | Piece::Group { .. }
        )
    });
    let drops = if only_options {
        "Follow the straight line for the shortest form. Anything that drops below it is optional."
    } else {
        "Anything that drops below the straight line is optional, an alternative or a repeat."
    };
    let parts = if has_parts {
        " Select a red box to see its part."
    } else {
        ""
    };
    format!("{drops} A dashed line continues on the next row.{parts}")
}

/// Writes one card for each part.
fn cards(parts: &[Part]) -> String {
    if parts.is_empty() {
        return String::new();
    }
    let cards = parts
        .iter()
        .map(|part| {
            let name = escape(&part.target.name);
            let since = part
                .target
                .since
                .as_ref()
                .map(|since| format!(", since PostgreSQL {since}"))
                .unwrap_or_default();
            format!(
                "<section class=\"part\" id=\"{id}\"><header><h3><a href=\"{href}\">{name}</a></h3>\
                 <span>{role}{since}</span></header>\n\
                 <div class=\"scroll\" role=\"group\" aria-label=\"{name} diagram\" tabindex=\"0\">{diagram}</div></section>\n",
                id = part.id(),
                href = escape(&part.target.href),
                role = escape(&part.role),
                diagram = diagram::html(&part.body),
            )
        })
        .collect::<String>();
    format!("<h2>Parts</h2>\n<div class=\"parts\">\n{cards}</div>\n")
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
        assert!(start.contains("<h1>SQL Statement</h1>"));
        assert!(start.contains("<p class=\"since\">Since PostgreSQL 14 or earlier</p>"));
        assert!(start.contains("<a class=\"node\" href=\"nodes/load-statement.html\">Load</a>"));
        assert!(start.contains("<span>Load a &lt;file&gt;. <small>Since PostgreSQL 15</small>"));
        assert!(start.contains("href=\"style.css\""));
        let load = &pages["nodes/load-statement.html"];
        assert!(load.contains("<h1>Load Statement</h1>"));
        assert!(load.contains("<p class=\"description\">Load a &lt;file&gt;.</p>"));
        assert!(load.contains("<p class=\"since\">Since PostgreSQL 15</p>"));
        assert!(load.contains("<b>LOAD</b>"), "the shortest form: {load}");
        assert!(load.contains("<h2>Used in</h2>"));
        assert!(load.contains("href=\"../index.html\""));
        assert!(load.contains("href=\"../style.css\""));
        assert!(load.contains("Unicode String Literal<span class=\"pattern\""));
        assert!(load.contains(">U&amp;'[^']*'</span>"), "{load}");
        for page in pages.values() {
            for inline in ["<style", "style=", "<svg", "<script"] {
                assert!(!page.contains(inline), "{inline}: {page}");
            }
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
        assert_eq!(entries["ast::LoadStmt"].since, version("pg14"));
    }

    #[test]
    fn a_page_marks_what_a_later_version_added() {
        let mut older = sample();
        older.nodes[1].production = DiagramNode::Terminal("LOAD".to_owned());
        let mut newer = sample();
        newer.nodes[1].production = DiagramNode::Sequence(vec![
            DiagramNode::Terminal("LOAD".to_owned()),
            DiagramNode::Optional(Box::new(node("ast::Unused"))),
        ]);
        let plans = [(version("pg14"), older), (version("pg15"), newer)];
        let pages = render(version("pg15"), &plans)
            .expect("the sample renders")
            .into_iter()
            .collect::<BTreeMap<_, _>>();
        let load = &pages["nodes/load-statement.html"];
        assert!(load.contains(">Unused</a><span class=\"added\">since 15</span>"));
        assert!(load.contains("<strong>15</strong><span>Unused</span>"));
        assert!(!pages["nodes/unused.html"].contains("New in each version"));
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
