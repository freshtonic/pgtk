//! Railroad diagrams as HTML. `style.css` draws the lines.
//!
//! The line of every piece is at the same height, so pieces join without a measured layout and a
//! long diagram can wrap. The straight line takes the first alternative and skips the optional
//! pieces. Everything else drops below it.

use std::collections::BTreeSet;
use std::fmt::Write as _;

/// A diagram of this width, in pixels, fits on a page with no parts.
const PAGE_WIDTH: usize = 1200;
/// A group of this width, in pixels, fits in the card of the part that holds it.
const GROUP_WIDTH: usize = 900;

/// A node that a diagram names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Target {
    pub name: String,
    pub href: String,
    /// The version that added the node, when that is later than the version of the page.
    pub since: Option<String>,
}

/// One piece of a diagram. Pieces in a vector follow one another.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Piece {
    /// A keyword or symbol.
    Keyword(String),
    /// A token with no fixed text, and its regular expression.
    Token { name: String, pattern: String },
    /// A box that links to a page, or to a part of this page.
    Link(Target),
    /// A node that is drawn in place.
    Group { target: Target, body: Vec<Self> },
    /// Alternatives. An empty one is a line with nothing on it.
    Choice(Vec<Vec<Self>>),
    /// Alternatives that can all be skipped.
    Optional(Vec<Vec<Self>>),
    /// One or more items.
    Repeat {
        item: Vec<Self>,
        separator: Vec<Self>,
    },
}

/// A group of a diagram that has its own card on the page.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Part {
    pub target: Target,
    pub body: Vec<Piece>,
    /// How the diagram uses the part, such as `Optional`.
    pub role: String,
}

impl Part {
    /// Returns the anchor of the card.
    pub fn id(&self) -> String {
        part_id(&self.target.name)
    }
}

fn part_id(name: &str) -> String {
    format!("part-{}", crate::names::slug(name))
}

/// Splits a diagram into one that fits on a page and the parts that it links to.
///
/// A diagram that fits as it is has no parts.
pub fn split(pieces: Vec<Piece>) -> (Vec<Piece>, Vec<Part>) {
    if width(&pieces) <= PAGE_WIDTH {
        return (pieces, Vec::new());
    }
    let mut folder = Folder {
        limit: 0,
        parts: Vec::new(),
    };
    let pieces = folder.fold(pieces, "Required");
    let mut waiting = folder.parts;
    let mut names = BTreeSet::new();
    let mut parts = Vec::new();
    // The parts inside a part come directly after it.
    waiting.reverse();
    while let Some(mut part) = waiting.pop() {
        if !names.insert(part.target.name.clone()) {
            continue;
        }
        let mut folder = Folder {
            limit: GROUP_WIDTH,
            parts: Vec::new(),
        };
        part.body = folder.fold(part.body, "");
        for mut inner in folder.parts.into_iter().rev() {
            inner.role = format!("Part of {}", part.target.name);
            waiting.push(inner);
        }
        parts.push(part);
    }
    (pieces, parts)
}

/// Replaces each group that is wider than `limit` by a link to its part.
struct Folder {
    limit: usize,
    parts: Vec<Part>,
}

impl Folder {
    fn fold(&mut self, pieces: Vec<Piece>, role: &str) -> Vec<Piece> {
        pieces
            .into_iter()
            .map(|piece| match piece {
                Piece::Group { target, body } if width(&body) > self.limit => {
                    let link = Target {
                        href: format!("#{}", part_id(&target.name)),
                        ..target.clone()
                    };
                    self.parts.push(Part {
                        target,
                        body,
                        role: role.to_owned(),
                    });
                    Piece::Link(link)
                }
                Piece::Choice(rows) => {
                    let role = if role == "Required" {
                        "Alternative"
                    } else {
                        role
                    };
                    Piece::Choice(self.fold_all(rows, role))
                }
                Piece::Optional(rows) => Piece::Optional(self.fold_all(rows, "Optional")),
                Piece::Repeat { item, separator } => Piece::Repeat {
                    item: self.fold(item, role),
                    separator: self.fold(separator, role),
                },
                piece => piece,
            })
            .collect()
    }

    fn fold_all(&mut self, rows: Vec<Vec<Piece>>, role: &str) -> Vec<Vec<Piece>> {
        rows.into_iter().map(|row| self.fold(row, role)).collect()
    }
}

/// Estimates the width of a diagram from the sizes in `style.css`.
fn width(pieces: &[Piece]) -> usize {
    let text = |text: &str, letter: usize| text.chars().count() * letter + 47;
    let widest = |rows: &[Vec<Piece>]| 48 + rows.iter().map(|row| width(row)).max().unwrap_or(0);
    pieces
        .iter()
        .map(|piece| match piece {
            Piece::Keyword(word) => text(word, 9),
            Piece::Token { name, .. } => text(name, 8),
            Piece::Link(target) => text(&target.name, 8),
            Piece::Group { target, body } => width(body).max(target.name.chars().count() * 8 + 18),
            Piece::Choice(rows) | Piece::Optional(rows) => widest(rows),
            Piece::Repeat { item, separator } => 48 + width(item).max(width(separator)),
        })
        .sum()
}

/// Returns the pieces of the shortest path through a diagram. On a tie, a path that ends in a name
/// wins, because it reads best.
pub fn shortest(pieces: &[Piece]) -> Vec<&Piece> {
    pieces
        .iter()
        .flat_map(|piece| match piece {
            Piece::Keyword(_) | Piece::Token { .. } | Piece::Link(_) => vec![piece],
            Piece::Group { body, .. } => shortest(body),
            Piece::Choice(rows) => rows
                .iter()
                .map(|row| shortest(row))
                .min_by_key(|path| {
                    let name = match path.last() {
                        Some(Piece::Link(Target { name, .. }) | Piece::Token { name, .. }) => {
                            name.ends_with("Name") || name.ends_with("Identifier")
                        }
                        _ => false,
                    };
                    (path.len(), !name)
                })
                .unwrap_or_default(),
            Piece::Optional(_) => Vec::new(),
            Piece::Repeat { item, .. } => shortest(item),
        })
        .collect()
}

/// Writes a diagram that wraps to the width of the page.
pub fn html(pieces: &[Piece]) -> String {
    const ENTER: &str = "<i class=\"enter\"></i>";
    const LEAVE: &str = "<i class=\"leave\"></i>";
    const END: &str = "<i class=\"end\"></i>";
    let mut html = "<div class=\"rail\"><div class=\"rows\">".to_owned();
    for (index, piece) in pieces.iter().enumerate() {
        let before = if index == 0 {
            "<i class=\"start\"></i>"
        } else {
            ENTER
        };
        let after = if index + 1 == pieces.len() {
            END
        } else {
            LEAVE
        };
        let _ = write!(
            html,
            "<div class=\"piece\">{before}{}{after}</div>",
            draw(piece)
        );
    }
    html + "</div></div>"
}

fn draw(piece: &Piece) -> String {
    match piece {
        Piece::Keyword(word) => format!("<span class=\"keyword\">{}</span>", escape(word)),
        Piece::Token { name, pattern } => format!(
            "<span class=\"token\" tabindex=\"0\">{}<span class=\"pattern\" role=\"tooltip\">{}</span></span>",
            escape(name),
            escape(pattern)
        ),
        Piece::Link(target) => {
            let link = format!(
                "<a class=\"node\" href=\"{}\">{}</a>",
                escape(&target.href),
                escape(&target.name)
            );
            match &target.since {
                Some(since) => format!(
                    "<div class=\"dated\">{link}<span class=\"added\">since {}</span></div>",
                    escape(since)
                ),
                None => link,
            }
        }
        Piece::Group { target, body } => format!(
            "<div class=\"group\">{}<div class=\"bracket\"></div><a class=\"label\" href=\"{}\">{}</a>{}</div>",
            line(body),
            escape(&target.href),
            escape(&target.name),
            target
                .since
                .as_ref()
                .map(|since| format!("<span class=\"added\">since {}</span>", escape(since)))
                .unwrap_or_default()
        ),
        Piece::Choice(rows) => format!("<div class=\"choice\">{}</div>", branches(rows)),
        Piece::Optional(rows) => format!(
            "<div class=\"choice\">{}{}</div>",
            branch("skip", ""),
            branches(rows)
        ),
        Piece::Repeat { item, separator } => format!(
            "<div class=\"repeat\">{}{}</div>",
            branch("branch", &line(item)),
            branch("branch back", &draw_all(separator))
        ),
    }
}

fn draw_all(pieces: &[Piece]) -> String {
    pieces.iter().map(draw).collect()
}

/// Writes pieces that stay on one row.
fn line(pieces: &[Piece]) -> String {
    match pieces {
        [] => String::new(),
        _ => format!("<div class=\"line\">{}</div>", draw_all(pieces)),
    }
}

fn branches(rows: &[Vec<Piece>]) -> String {
    rows.iter()
        .map(|row| branch("branch", &line(row)))
        .collect()
}

/// Writes one row of a choice or a loop, with the curves that join it to the other rows.
fn branch(class: &str, content: &str) -> String {
    let class = if class == "skip" {
        "branch skip"
    } else {
        class
    };
    format!(
        "<div class=\"{class}\"><i class=\"curve left\"></i><i class=\"curve right\"></i>{content}</div>"
    )
}

/// Escapes text for HTML.
pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(name: &str) -> Target {
        Target {
            name: name.to_owned(),
            href: format!("{}.html", crate::names::slug(name)),
            since: None,
        }
    }

    fn keyword(word: &str) -> Piece {
        Piece::Keyword(word.to_owned())
    }

    fn link(name: &str) -> Piece {
        Piece::Link(target(name))
    }

    fn group(name: &str, body: Vec<Piece>) -> Piece {
        Piece::Group {
            target: target(name),
            body,
        }
    }

    fn names(parts: &[Part]) -> Vec<(&str, &str)> {
        parts
            .iter()
            .map(|part| (part.target.name.as_str(), part.role.as_str()))
            .collect()
    }

    #[test]
    fn a_diagram_that_fits_has_no_parts() {
        let pieces = vec![keyword("LOAD"), group("File Name", vec![link("String")])];
        assert_eq!(split(pieces.clone()), (pieces, Vec::new()));
    }

    #[test]
    fn a_wide_diagram_links_to_its_parts_in_order() {
        let wide = "a name that makes the group too wide to draw in place".repeat(3);
        let inner = group("Inner", vec![link(&wide)]);
        let pieces = vec![
            keyword("LOAD"),
            group("First", vec![keyword("("), inner, keyword(")")]),
            Piece::Optional(vec![vec![group("Second", vec![link("Small")])]]),
            Piece::Choice(vec![vec![group("Third", vec![link("Small")])], vec![]]),
            group("Second", vec![link("Small")]),
        ];
        let (pieces, parts) = split(pieces);
        assert_eq!(
            names(&parts),
            [
                ("First", "Required"),
                ("Inner", "Part of First"),
                ("Second", "Optional"),
                ("Third", "Alternative"),
            ]
        );
        let Piece::Link(first) = &pieces[1] else {
            panic!("a link: {pieces:?}");
        };
        assert_eq!(first.href, format!("#{}", parts[0].id()));
        assert_eq!(parts[0].target.href, "first.html");
    }

    #[test]
    fn the_shortest_path_skips_options_and_prefers_a_name() {
        let pieces = [
            keyword("LOAD"),
            Piece::Optional(vec![vec![keyword("NOW")]]),
            Piece::Choice(vec![
                vec![keyword("ONLY"), link("Qualified Name")],
                vec![link("Expression")],
                vec![link("Qualified Name")],
            ]),
        ];
        assert_eq!(
            shortest(&pieces),
            [&keyword("LOAD"), &link("Qualified Name")]
        );
    }

    #[test]
    fn a_diagram_marks_where_a_row_can_end() {
        let html = html(&[keyword("A"), keyword("<"), keyword("B")]);
        assert_eq!(html.matches("class=\"start\"").count(), 1);
        assert_eq!(html.matches("class=\"leave\"").count(), 2);
        assert_eq!(html.matches("class=\"enter\"").count(), 2);
        assert_eq!(html.matches("class=\"end\"").count(), 1);
        assert!(html.contains("&lt;"));
    }
}
