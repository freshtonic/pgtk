//! Compares the groups that fingerprints make with PostgreSQL's raw parse trees, over the server
//! submissions of the regression suite of the target version.
//!
//! The reference is `nodeToString` of each statement, reduced to what the documentation of
//! `pgtk_sql::fingerprint` promises: no locations, no constants, no repeats in a list of
//! constants, no names of session objects, and no quotes around a number in an option.

// PostgreSQL has a complete `nodeToString` of raw parse trees from 16.
#![cfg(feature = "since-pg16")]

mod support;

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::hash::Hasher as _;
use std::iter::Peekable;
use std::str::Chars;

use pgtk_sql::fingerprint::{Fingerprint, fingerprint};
use siphasher::sip::SipHasher13;
use support::baseline::{FrozenSubmissions, SubmissionKind};

/// A value in the text of `nodeToString`.
enum Tree {
    Atom(String),
    List(Vec<Tree>),
    Node(String, Vec<(String, Vec<Tree>)>),
}

/// The next word. A backslash keeps the character after it in the word.
fn atom(text: &mut Peekable<Chars<'_>>) -> String {
    let mut word = String::new();
    while let Some(&next) = text.peek() {
        if matches!(next, ' ' | '\n' | '\t' | '(' | ')' | '{' | '}') {
            break;
        }
        word.push(next);
        text.next();
        if next == '\\' {
            word.extend(text.next());
        }
    }
    word
}

fn trees(text: &mut Peekable<Chars<'_>>) -> Vec<Tree> {
    let mut trees = Vec::new();
    while let Some(&next) = text.peek() {
        match next {
            ' ' => {
                text.next();
            }
            '(' => {
                text.next();
                trees.push(Tree::List(self::trees(text)));
                assert_eq!(text.next(), Some(')'));
            }
            '{' => {
                text.next();
                trees.push(node(text));
                assert_eq!(text.next(), Some('}'));
            }
            ')' | '}' => break,
            _ => trees.push(Tree::Atom(atom(text))),
        }
    }
    trees
}

fn node(text: &mut Peekable<Chars<'_>>) -> Tree {
    let kind = atom(text);
    let mut fields = vec![(String::new(), Vec::new())];
    for tree in trees(text) {
        match tree {
            Tree::Atom(word) if word.starts_with(':') => fields.push((word, Vec::new())),
            value => fields.last_mut().expect("a field").1.push(value),
        }
    }
    Tree::Node(kind, fields)
}

/// Where a value is.
#[derive(Clone, Copy)]
struct Place<'a> {
    kind: &'a str,
    field: &'a str,
    /// The constants here are not values: type modifiers and transaction modes.
    keep_constants: bool,
}

const CONSTANT: &str = "$";

/// The number in a string of a number. `(header '2')` and `(header 2)` are a string and a number
/// in PostgreSQL's tree of an option, and they have one fingerprint.
/// `nodeToString` writes a backslash before a string that starts as a number does: `"\2"`.
fn number_in_quotes(word: &str) -> Option<&str> {
    let text = word.strip_prefix('"')?.strip_suffix('"')?;
    let text = text.strip_prefix('\\').unwrap_or(text);
    text.parse::<f64>().is_ok().then_some(text)
}

fn write(tree: &Tree, place: Place<'_>, out: &mut String) {
    match tree {
        Tree::Atom(word) if (place.kind, place.field) == ("DEFELEM", ":arg") => {
            out.push_str(number_in_quotes(word).unwrap_or(word));
        }
        Tree::Atom(word) => out.push_str(word),
        Tree::List(items) => {
            let repeats_do_not_count = matches!(
                (place.kind, place.field),
                ("A_EXPR", ":rexpr")
                    | ("A_ARRAYEXPR", ":elements")
                    | ("SELECTSTMT", ":valuesLists")
            );
            out.push('(');
            let mut previous = String::new();
            // A row of `VALUES` is a list in the list. The number of its columns counts.
            let place = Place { field: "", ..place };
            for item in items {
                let mut text = String::new();
                write(item, place, &mut text);
                if !(repeats_do_not_count && text == previous && text.contains(CONSTANT)) {
                    let _ = write!(out, "{text} ");
                }
                previous = text;
            }
            out.push(')');
        }
        Tree::Node(kind, _)
            if matches!(kind.as_str(), "A_CONST" | "PARAMREF") && !place.keep_constants =>
        {
            out.push_str(CONSTANT);
        }
        Tree::Node(kind, fields) => {
            let _ = write!(out, "{{{kind}");
            for (field, values) in fields {
                // The `:location` of a tablespace is its directory.
                let is_position = field.ends_with("location") && kind != "CREATETABLESPACESTMT"
                    || matches!(
                        field.as_str(),
                        ":stmt_len"
                            | ":jumble_args"
                            | ":rexpr_list_start"
                            | ":rexpr_list_end"
                            | ":list_start"
                            | ":list_end"
                    );
                if is_position {
                    continue;
                }
                let is_session_name = matches!(
                    (kind.as_str(), field.as_str()),
                    ("TRANSACTIONSTMT", ":savepoint_name" | ":gid")
                        | ("PREPARESTMT" | "EXECUTESTMT" | "DEALLOCATESTMT", ":name")
                        | (_, ":portalname" | ":cursor_name")
                );
                let _ = write!(out, " {field}");
                for value in values {
                    out.push(' ');
                    match value {
                        Tree::Atom(name) if is_session_name && name != "<>" => out.push('@'),
                        _ => write(
                            value,
                            Place {
                                kind,
                                field,
                                keep_constants: place.keep_constants
                                    || field == ":typmods"
                                    || kind == "DEFELEM",
                            },
                            out,
                        ),
                    }
                }
            }
            out.push('}');
        }
    }
}

/// PostgreSQL's tree of one statement without what a fingerprint ignores.
fn reference(sql: &str) -> Option<String> {
    let text = pgtk_oracle::node_to_string(sql)?;
    let mut out = String::new();
    for tree in trees(&mut text.chars().peekable()) {
        let root = Place {
            kind: "",
            field: "",
            keep_constants: false,
        };
        write(&tree, root, &mut out);
    }
    Some(out)
}

/// The equal trees with different fingerprints, for the default Target Version. The reasons:
///
/// - `EXTRACT(year FROM x)`, `SET XML OPTION`, the options of `xmlroot` and the paths of
///   `JSON_TABLE` are constants in PostgreSQL's tree. A fingerprint keeps them on purpose.
/// - Rare spellings: `TABLE t` for `SELECT * FROM t`, `SET TIME ZONE` for `SET timezone`,
///   `EXCLUDE NO OTHERS`, `VACUUM FULL` for `VACUUM (FULL)`, and the words that repeat the
///   default of a clause.
///
/// The test prints them all with `--nocapture`.
#[cfg(feature = "since-pg19")]
const KNOWN_SPLITS: usize = 117;

/// The hash of every fingerprint of the shared PostgreSQL 17.9 corpus. When it changes, stored
/// fingerprints are no longer valid: increase `FINGERPRINT_VERSION`, unless only the corpus
/// changed.
#[cfg(feature = "since-pg19")]
const CORPUS_DIGEST: u64 = 0x1ffe_fd7d_05b3_7f7f;

/// The corpus here is the shared one, because a new minor release does not change it.
#[cfg(feature = "since-pg19")]
#[test]
fn stored_fingerprints_stay_valid() {
    let corpus = FrozenSubmissions::shared();
    let mut digest = SipHasher13::new();
    for name in corpus.file_names() {
        let file = corpus.file(name);
        let source = file.source();
        for submission in file.submissions(&source).expect("the frozen submissions") {
            if submission.kind == SubmissionKind::Server
                && let Ok(fingerprint) = fingerprint(&submission.text)
            {
                digest.write_u64(fingerprint.as_u64());
            }
        }
    }
    assert_eq!(digest.finish(), CORPUS_DIGEST, "{:#x}", digest.finish());
}

/// Compares the groups in both directions, and the formatter's text with the source: it changes
/// the white space and the case, and no meaning.
#[test]
fn the_groups_are_the_groups_of_postgresql() {
    let mut by_fingerprint = HashMap::<Fingerprint, (String, String)>::new();
    let mut by_reference = HashMap::<String, (Fingerprint, String)>::new();
    let mut statements = 0;
    let mut collisions = Vec::new();
    let mut splits = BTreeMap::new();
    let corpus = FrozenSubmissions::suite_of(pgtk_sql::TARGET_VERSION.feature());
    for name in corpus.file_names() {
        let file = corpus.file(name);
        let source = file.source();
        for submission in file.submissions(&source).expect("the frozen submissions") {
            if submission.kind != SubmissionKind::Server {
                continue;
            }
            let sql = submission.text.to_string();
            // PostgreSQL's raw parser refuses some submissions, and a few hold two statements.
            let Some(reference) = reference(&sql) else {
                continue;
            };
            let fingerprint = match fingerprint(&sql) {
                Ok(fingerprint) => fingerprint,
                Err(rejection) => {
                    assert_eq!(
                        rejection.to_string(),
                        r#"syntax error at or near ";""#,
                        "{sql}"
                    );
                    continue;
                }
            };
            statements += 1;
            let (same, other) = by_fingerprint
                .entry(fingerprint)
                .or_insert_with(|| (reference.clone(), sql.clone()));
            if *same != reference {
                collisions.push(format!("{other}\n  and\n{sql}"));
            }
            let (same, other) = by_reference
                .entry(reference)
                .or_insert_with(|| (fingerprint, sql.clone()));
            if *same != fingerprint {
                splits.insert(fingerprint, format!("{other}\n  and\n{sql}"));
            }
        }
    }
    let known_splits = splits.len();
    println!("{statements} statements, {} groups", by_fingerprint.len());
    for split in splits.values() {
        println!("---\n{split}");
    }
    assert!(
        statements > 40_000,
        "the corpus has {statements} statements"
    );
    assert!(
        collisions.is_empty(),
        "{} statements have the fingerprint of a different tree:\n{}",
        collisions.len(),
        collisions.join("\n---\n")
    );
    #[cfg(feature = "since-pg19")]
    assert_eq!(known_splits, KNOWN_SPLITS, "update the list of spellings");
    let _ = known_splits;
}

/// The formatter changes the white space and the case of a statement, and no meaning.
#[test]
fn a_formatted_statement_keeps_its_fingerprint() {
    use pgtk_sql::formatter::{FormatStyle, format_sql};

    let corpus = FrozenSubmissions::suite_of(pgtk_sql::TARGET_VERSION.feature());
    let mut statements = 0;
    // The formatter is slow in a debug build, so this test reads one file in four.
    for name in corpus.file_names().into_iter().step_by(4) {
        let file = corpus.file(name);
        let source = file.source();
        for submission in file.submissions(&source).expect("the frozen submissions") {
            let sql = submission.text.to_string();
            let Ok(expected) = fingerprint(&sql) else {
                continue;
            };
            let Ok(formatted) = format_sql(&sql, FormatStyle::default()) else {
                continue;
            };
            assert_eq!(
                fingerprint(formatted.text()),
                Ok(expected),
                "{sql}\n{}",
                formatted.text()
            );
            statements += 1;
        }
    }
    assert!(statements > 5_000, "{statements} statements");
}
