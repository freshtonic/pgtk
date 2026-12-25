//! Each `#[tok(...)]` attribute of the grammar writes both of its delimiters.
//!
//! A Node that holds only a `(` or only a `)` hides the shape of the syntax
//! from a reader of the AST. It is also a sign of a conflict that gram.y
//! resolves in another way: see `FunctionCallApplication` in
//! `pgtk_sql::ast::shared::expr`.

use std::path::{Path, PathBuf};

const GRAMMAR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../pgtk-sql-grammar/src/ast");

const PAIRS: [(&str, &str); 2] = [("LPAREN", "RPAREN"), ("LBRACKET", "RBRACKET")];

fn rust_files(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).expect("the grammar source is readable") {
        let path = entry.expect("a directory entry").path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// The token lists of the `#[tok(...)]` attributes of `source`, which
/// comments do not hold.
fn tok_attributes(source: &str) -> Vec<String> {
    let code = source
        .lines()
        .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
        .collect::<Vec<_>>()
        .join("\n");
    code.split("#[tok(")
        .skip(1)
        .map(|rest| {
            rest.split_once(")]")
                .expect("a closed attribute")
                .0
                .to_owned()
        })
        .collect()
}

fn is_balanced(attribute: &str) -> bool {
    let mut open = Vec::new();
    for word in attribute.split(|c: char| !c.is_alphanumeric() && c != '_') {
        for (opening, closing) in PAIRS {
            // A merged lookahead kind has the name of its token as a prefix.
            if word.starts_with(opening) {
                open.push(closing);
            } else if word.starts_with(closing) && open.pop() != Some(closing) {
                return false;
            }
        }
    }
    open.is_empty()
}

#[test]
fn each_tok_attribute_has_balanced_delimiters() {
    let mut files = Vec::new();
    rust_files(Path::new(GRAMMAR), &mut files);
    let mut attributes = 0;
    let mut unbalanced = Vec::new();
    for file in &files {
        let source = std::fs::read_to_string(file).expect("a UTF-8 source file");
        for attribute in tok_attributes(&source) {
            attributes += 1;
            if !is_balanced(&attribute) {
                unbalanced.push(format!("{}: #[tok({attribute})]", file.display()));
            }
        }
    }
    assert!(attributes > 500, "only {attributes} attributes were found");
    assert!(unbalanced.is_empty(), "{}", unbalanced.join("\n"));
}

#[test]
fn the_check_finds_an_unbalanced_attribute() {
    assert!(is_balanced("ROLLUP, LPAREN, this, RPAREN"));
    assert!(!is_balanced("ROLLUP, LPAREN, this"));
    assert!(!is_balanced("RPAREN_TYPED_LA"));
    assert!(!is_balanced("RPAREN, LPAREN"));
    assert!(!is_balanced("LPAREN, this, RBRACKET"));
}
