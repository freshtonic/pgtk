//! Diagnostic, no server needed: which statements of the regression scripts
//! of the Grammar Version does `pgtk-sql` reject? Run with
//! `cargo test --test corpus_parse -- --ignored --nocapture`.

mod support;

use support::corpus::{Corpus, ItemKind};
use support::replay::{parse, statements};

#[test]
#[ignore = "diagnostic listing, not a gate"]
fn list_parse_failures() {
    let corpus = Corpus::of(pgtk_analyze::GRAMMAR_VERSION);
    let mut total = 0;
    for name in corpus.schedule().into_iter().flatten() {
        for item in corpus.submissions(&name).unwrap_or_default() {
            if item.kind != ItemKind::Statement {
                continue;
            }
            for sql in statements(&item.text) {
                if parse(&sql).is_some() {
                    continue;
                }
                total += 1;
                let shown = sql.replace('\n', " ").chars().take(110).collect::<String>();
                println!("PARSE {name}: {shown}");
            }
        }
    }
    println!("total {total}");
}
