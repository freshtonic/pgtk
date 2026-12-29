//! Puts each keyword in each position that takes a word, and compares the accept or reject
//! answer with PostgreSQL's raw parser.
//!
//! The regression corpus uses few keywords as names, so it does not show an admission set that
//! is too wide or too narrow. This test does: every admission set of `crate::tokens` stands for
//! a set of words in gram.y, and most of them head a position of
//! `fixtures/keyword_positions.sql`.

use std::collections::BTreeSet;

use pgtk_sql::{ast::Statement, lex};

/// The positions, one statement for each line, with `{}` for the word.
const POSITIONS: &str = include_str!("fixtures/keyword_positions.sql");

/// The token grammar. Its keywords are the lines with `=> r"WORD" in CATEGORY`.
const TOKENS: &str = include_str!("../../pgtk-sql-grammar/src/tokens.rs");

/// The keywords of pgtk-sql in lower case, for every version and with every gate.
fn pgtk_sql_keywords() -> BTreeSet<String> {
    TOKENS
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once("=> r\"")?;
            let (word, rest) = rest.split_once('"')?;
            rest.starts_with(" in ").then(|| word.to_ascii_lowercase())
        })
        .collect()
}

fn accepts(source: &str) -> bool {
    let lexed = lex(source);
    let mut input = lexed.input();
    // The parser can stop before the end of the text.
    Statement::parse(&mut input).is_ok() && input.is_eof()
}

#[test]
fn pgtk_sql_knows_each_keyword_of_postgres() {
    let known = pgtk_sql_keywords();
    let missing: Vec<_> = pgtk_oracle::keywords()
        .into_iter()
        .filter(|keyword| !known.contains(keyword))
        .collect();
    assert!(missing.is_empty(), "not in tokens.rs: {missing:?}");
}

#[test]
fn each_keyword_has_the_answer_of_postgres_in_each_position() {
    let mut words = pgtk_sql_keywords();
    words.extend(pgtk_oracle::keywords());
    // A name that is no keyword.
    words.insert("foo".to_owned());
    let positions: Vec<_> = POSITIONS
        .lines()
        .filter(|line| !line.starts_with("--"))
        .collect();
    assert!(words.len() > 450 && positions.len() > 250);

    let mut differences = Vec::new();
    for position in &positions {
        assert!(position.contains("{}"), "no word in {position:?}");
        for word in &words {
            let source = position.replace("{}", word);
            let error = pgtk_oracle::parse_error(&source);
            if accepts(&source) != error.is_none() {
                differences.push(match error {
                    None => format!("pgtk-sql rejects {source}"),
                    Some(error) => format!("pgtk-sql accepts {source} ({error})"),
                });
            }
        }
    }
    assert!(
        differences.is_empty(),
        "{} differences from PostgreSQL:\n{}",
        differences.len(),
        differences[..differences.len().min(50)].join("\n")
    );
}
