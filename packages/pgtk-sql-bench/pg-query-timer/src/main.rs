//! Times pg_query.rs for `pgtk-sql-bench`.
//!
//! Usage: `pg-query-timer <request.json>`. The request is a `protocol::Request`; the answer goes
//! to stdout as JSON. This runs in a process of its own because libpg_query and pgtk-oracle both
//! compile PostgreSQL's parser with the same C symbol names.

#[path = "../../src/protocol.rs"]
mod protocol;

use std::hint::black_box;
use std::time::Instant;

use protocol::{Acceptance, ProbeAnswer, Request, TimeAnswer, Workload};

/// One pg_query entry: the function, and whether it is `parse` (else the raw parse).
type Entry = (fn(&str) -> bool, bool);

/// `pg_query::parse`: what a user of pg_query pays for a tree. libpg_query runs the raw parser,
/// encodes the tree as protobuf in C, and the crate decodes the protobuf into Rust structs.
fn parse(sql: &str) -> bool {
    match pg_query::parse(sql, 0) {
        Ok(result) => {
            black_box(&result);
            true
        }
        Err(_) => false,
    }
}

/// `pg_query::split_with_parser`: the raw parser alone. libpg_query runs `raw_parser()` and hands
/// back only the statement boundaries, so no tree crosses into Rust.
fn raw(sql: &str) -> bool {
    match pg_query::split_with_parser(sql) {
        Ok(statements) => {
            black_box(&statements);
            true
        }
        Err(_) => false,
    }
}

fn pass(workload: &Workload, entry: fn(&str) -> bool) -> u64 {
    let start = Instant::now();
    for sql in &workload.statements {
        black_box(entry(black_box(sql)));
    }
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: pg-query-timer <request.json>");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
    let request: Request =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {path}: {e}"));

    let answer = match request {
        Request::Probe { workloads } => serde_json::to_string(&ProbeAnswer {
            pg_query_version: env!("PG_QUERY_VERSION").to_owned(),
            postgres_version: env!("PG_QUERY_POSTGRES_VERSION").to_owned(),
            workloads: workloads
                .iter()
                .map(|w| {
                    w.statements
                        .iter()
                        .map(|sql| Acceptance {
                            parse: parse(sql),
                            raw: raw(sql),
                        })
                        .collect()
                })
                .collect(),
        }),
        Request::Time { rounds, workloads } => {
            let mut answer = TimeAnswer {
                parse: Vec::with_capacity(rounds),
                raw: Vec::with_capacity(rounds),
            };
            for round in 0..=rounds {
                // Alternate which entry goes first, so that neither always runs on a warmer cache.
                let order: [Entry; 2] = if round % 2 == 0 {
                    [(parse, true), (raw, false)]
                } else {
                    [(raw, false), (parse, true)]
                };
                for (entry, is_parse) in order {
                    let times: Vec<u64> = workloads.iter().map(|w| pass(w, entry)).collect();
                    // Round 0 is the warm-up.
                    if round > 0 {
                        if is_parse {
                            answer.parse.push(times);
                        } else {
                            answer.raw.push(times);
                        }
                    }
                }
            }
            serde_json::to_string(&answer)
        }
    }
    .expect("serialize the answer");
    println!("{answer}");
}
