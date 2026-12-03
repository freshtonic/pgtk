//! The request and the answer that pass between `pgtk-sql-bench` and `pg-query-timer`.
//!
//! The bench writes a [`Request`] as JSON to a file and runs the timer with the file's path. The
//! timer prints its answer as JSON on stdout. Both crates compile this one file.

use serde::{Deserialize, Serialize};

/// One named list of statements: a corpus file or a stress fixture.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workload {
    pub name: String,
    pub statements: Vec<String>,
}

/// What the bench asks the timer to do.
#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    /// Parse each statement once with each pg_query entry, and say which ones it accepts.
    Probe { workloads: Vec<Workload> },
    /// Time each pg_query entry on each workload: one untimed warm-up round, then `rounds`
    /// rounds, the two entries alternating.
    Time {
        rounds: usize,
        workloads: Vec<Workload>,
    },
}

/// The acceptance of one statement by the two pg_query entries.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Acceptance {
    /// `pg_query::parse`: the raw parser, the C protobuf encoding and the Rust decoding.
    pub parse: bool,
    /// `pg_query::split_with_parser`: the raw parser alone, with no tree handed back.
    pub raw: bool,
}

/// The answer to a [`Request::Probe`]: one entry per statement, in request order.
#[derive(Debug, Serialize, Deserialize)]
pub struct ProbeAnswer {
    /// The pg_query crate version, from the bench's Cargo.lock.
    pub pg_query_version: String,
    /// The PostgreSQL release that this pg_query's libpg_query bundles (`PG_VERSION`).
    pub postgres_version: String,
    pub workloads: Vec<Vec<Acceptance>>,
}

/// The answer to a [`Request::Time`]. `parse[round][workload]` and `raw[round][workload]` are the
/// nanoseconds that one pass over the workload's statements took.
#[derive(Debug, Serialize, Deserialize)]
pub struct TimeAnswer {
    pub parse: Vec<Vec<u64>>,
    pub raw: Vec<Vec<u64>>,
}
