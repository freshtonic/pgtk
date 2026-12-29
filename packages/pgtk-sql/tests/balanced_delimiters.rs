//! The `#[prefix(...)]` and `#[suffix(...)]` of a value write both of its delimiters.
//!
//! A Node that holds only a `(` or only a `)` hides the shape of the syntax
//! from a reader of the AST. It is also a sign of a conflict that gram.y
//! resolves in another way: see `FunctionCallApplication` in
//! `pgtk_sql::ast::shared::expr`.

use std::path::{Path, PathBuf};

const GRAMMAR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../pgtk-sql-grammar/src/ast");

const PAIRS: [(&str, &str); 2] = [("LPAREN", "RPAREN"), ("LBRACKET", "RBRACKET")];

const AFFIXES: [&str; 5] = [
    "prefix(",
    "suffix(",
    "prefix_each(",
    "suffix_each(",
    "token(",
];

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

/// The tokens that `source` writes around each value, or in place of one: the
/// tokens of its `#[prefix(...)]`, `#[suffix(...)]` and `#[token(...)]`
/// attributes. Attributes that only other attributes separate are on one
/// value, so their tokens are one entry. Comments are ignored.
fn affixes(source: &str) -> Vec<String> {
    let code = source
        .lines()
        .map(|line| line.split_once("//").map_or(line, |(code, _)| code))
        .collect::<Vec<_>>()
        .join("\n");
    let mut entries = Vec::new();
    let mut rest = code.as_str();
    while let Some(start) = rest.find("#[") {
        rest = &rest[start..];
        let mut entry = String::new();
        while rest.starts_with("#[") {
            let (attribute, after) = split_attribute(rest);
            if AFFIXES.iter().any(|affix| attribute.contains(affix)) {
                entry.push_str(attribute);
            }
            rest = after.trim_start();
        }
        if !entry.is_empty() {
            entries.push(entry);
        }
    }
    entries
}

/// The attribute at the start of `source`, and the source after it.
fn split_attribute(source: &str) -> (&str, &str) {
    let mut depth = 0;
    for (index, character) in source.char_indices() {
        match character {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return source.split_at(index + 1);
                }
            }
            _ => {}
        }
    }
    panic!("an attribute is not closed: {source}");
}

fn is_balanced(affixes: &str) -> bool {
    let mut open = Vec::new();
    for word in affixes.split(|c: char| !c.is_alphanumeric() && c != '_') {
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
fn each_value_has_balanced_delimiters() {
    let mut files = Vec::new();
    rust_files(Path::new(GRAMMAR), &mut files);
    let mut values = 0;
    let mut unbalanced = Vec::new();
    for file in &files {
        let source = std::fs::read_to_string(file).expect("a UTF-8 source file");
        for affixes in affixes(&source) {
            values += 1;
            if !is_balanced(&affixes) {
                unbalanced.push(format!("{}: {affixes}", file.display()));
            }
        }
    }
    assert!(values > 500, "only {values} values were found");
    assert!(unbalanced.is_empty(), "{}", unbalanced.join("\n"));
}

#[test]
fn the_check_finds_an_unbalanced_value() {
    let balanced = |source| affixes(source).iter().all(|entry| is_balanced(entry));
    assert!(balanced(
        "#[prefix(ROLLUP LPAREN)] #[sep(COMMA)] #[suffix(RPAREN)] a: A"
    ));
    assert!(balanced("#[token(LPAREN RPAREN)] A"));
    assert!(!balanced("#[prefix(ROLLUP LPAREN)] a: A"));
    assert!(!balanced("#[prefix(LPAREN)] a: A, #[suffix(RPAREN)] b: B"));
    assert!(!balanced("#[token(RPAREN_TYPED_LA)] A"));
    assert!(!balanced("#[token(RPAREN LPAREN)] A"));
    assert!(!balanced("#[prefix(LPAREN)] #[suffix(RBRACKET)] a: A"));
}
