//! The Oracle harness: replay PostgreSQL's regression corpus against a live
//! server and against this crate, and hold the per-file outcome counts to a
//! pinned baseline. `docs/oracle-harness.md` explains the design.
//!
//! The server is one of the pinned PostgreSQL releases, built from the vendored
//! source (`pgtk-test-server`); the first run on a machine builds it. The
//! harness starts one server for every file it replays (`support::cluster`).
//! Each version replays the regression corpus of its own release.
//!
//! The replay takes minutes, so it is an ignored test and CI runs it in jobs of
//! its own:
//!
//! ```sh
//! cargo test --release --test oracle -- --include-ignored
//! ```
//!
//! - `PG_ANALYZE_ORACLE_SERVER=pg17` chooses the server (default: the version of
//!   the grammar in the build, which is the newest it can be).
//! - `PG_ANALYZE_ORACLE_JOBS=n` sets the worker count (default: the CPU count,
//!   at most 32).
//! - `PG_ANALYZE_ORACLE_FILES=int4,join` replays only those files and checks
//!   only their counts.
//! - `PG_ANALYZE_ORACLE_REBUILD=1` rebuilds the group snapshots that the harness
//!   keeps between runs.
//! - `PG_ANALYZE_UPDATE_BASELINE=1` pins the run's counts instead of checking
//!   them, and removes the known divergences that did not occur. It never adds
//!   one: `baselines/known-divergences-postgresql-<major>.json` is edited by
//!   hand.
//!
//! Every disagreement is written to
//! `target/oracle/<server>-grammar-<grammar>/<file>.txt`.

mod support;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use pgtk_analyze::{GRAMMAR_VERSION, TargetVersion};
use support::baseline::{Baseline, FileCounts};
use support::cluster::{Host, MAX_WORKERS};
use support::corpus::Corpus;
use support::known::KnownDivergences;
use support::plan::Plan;
use support::scheduler;
use support::snapshots::Snapshots;
use support::subject::{AnalyzerSubject, Subject};

const VERSIONS: [TargetVersion; 6] = [
    TargetVersion::Pg14,
    TargetVersion::Pg15,
    TargetVersion::Pg16,
    TargetVersion::Pg17,
    TargetVersion::Pg18,
    TargetVersion::Pg19,
];

const SERVER_VARIABLE: &str = "PG_ANALYZE_ORACLE_SERVER";
const JOBS_VARIABLE: &str = "PG_ANALYZE_ORACLE_JOBS";
const FILES_VARIABLE: &str = "PG_ANALYZE_ORACLE_FILES";
const REBUILD_VARIABLE: &str = "PG_ANALYZE_ORACLE_REBUILD";
const UPDATE_VARIABLE: &str = "PG_ANALYZE_UPDATE_BASELINE";

/// The PostgreSQL version that the run compares with.
fn server_version() -> TargetVersion {
    let Ok(feature) = std::env::var(SERVER_VARIABLE) else {
        return GRAMMAR_VERSION;
    };
    VERSIONS
        .into_iter()
        .find(|version| version.feature() == feature)
        .unwrap_or_else(|| panic!("{SERVER_VARIABLE}={feature} is not a version, such as pg17"))
}

#[test]
#[ignore = "replays the whole regression corpus against a server, in a CI job of its own"]
fn regression_corpus_matches_the_pinned_baseline() {
    let version = server_version();
    assert!(
        version == GRAMMAR_VERSION || std::env::var_os(UPDATE_VARIABLE).is_none(),
        "{UPDATE_VARIABLE} needs a Grammar Version that is the version of the server"
    );
    let host = Host::ensure(version);
    host.reset();
    let major = version.major();
    assert_eq!(host.major(), major, "the major version of the server");

    let started = Instant::now();
    let corpus = Corpus::of(version);
    let plan = Plan::build(&corpus, &host.paths());
    eprintln!(
        "planned {} files in {} groups in {:.1?}",
        plan.files().count(),
        plan.groups.len(),
        started.elapsed()
    );

    let snapshots = Snapshots::new(&host, corpus.commit());
    let rebuild = std::env::var_os(REBUILD_VARIABLE).is_some();
    snapshots.ensure(&host, &plan, rebuild);

    let only = std::env::var(FILES_VARIABLE).ok().map(|list| {
        list.split(',')
            .map(|name| {
                let name = name.trim();
                if name.ends_with(".sql") {
                    name.to_owned()
                } else {
                    format!("{name}.sql")
                }
            })
            .collect::<Vec<_>>()
    });
    let selected = plan
        .files()
        .filter(|file| only.as_ref().is_none_or(|only| only.contains(&file.name)))
        .collect::<Vec<_>>();
    if let Some(only) = &only {
        for name in only {
            assert!(
                selected.iter().any(|file| &file.name == name),
                "{name} is not in the corpus schedule"
            );
        }
    }

    let jobs = std::env::var(JOBS_VARIABLE)
        .ok()
        .and_then(|jobs| jobs.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get()))
        .min(MAX_WORKERS);
    let report_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/oracle/{}-grammar-{}",
        version.feature(),
        GRAMMAR_VERSION.feature()
    ));
    std::fs::create_dir_all(&report_dir).expect("create report dir");

    let mut known = KnownDivergences::load(major);
    eprintln!("known divergences by cause: {:?}", known.counts());
    let replay_started = Instant::now();
    let results = scheduler::run(&host, &snapshots, &plan, &selected, &known, jobs, || {
        Box::new(AnalyzerSubject { target: version }) as Box<dyn Subject>
    });
    let loads = results
        .values()
        .map(|result| result.catalog_loads)
        .sum::<usize>();
    eprintln!(
        "replayed {} files with {jobs} workers in {:.1?} with {loads} catalog loads",
        results.len(),
        replay_started.elapsed()
    );

    let mut files = BTreeMap::new();
    let mut stale = Vec::new();
    for (name, result) in results {
        let report_path = report_dir.join(format!("{name}.txt"));
        if result.report.is_empty() {
            let _ = std::fs::remove_file(&report_path);
        } else {
            std::fs::write(&report_path, &result.report).expect("write report");
        }
        for pin in &result.stale {
            stale.push(format!(
                "{name} item {} ({}): {}",
                pin.item, pin.cause, pin.sql
            ));
        }
        known.remove(&name, &result.stale);
        files.insert(name, FileCounts::from(result.counts));
    }

    let pinned = Baseline::load(major);
    if std::env::var_os(UPDATE_VARIABLE).is_some() {
        let updated = match (pinned, only.is_some()) {
            (Some(pinned), true) => pinned.with_files(files),
            _ => Baseline::from_results(major, files),
        };
        updated.save();
        known.save();
        eprintln!("pinned {}", Baseline::path(major).display());
        return;
    }
    assert!(
        stale.is_empty(),
        "these known divergences did not occur; remove them with {UPDATE_VARIABLE}=1:\n{}",
        stale.join("\n")
    );
    let Some(pinned) = pinned else {
        panic!(
            "no baseline at {}; run once with {UPDATE_VARIABLE}=1 to pin one",
            Baseline::path(major).display()
        );
    };
    let actual = Baseline::from_results(major, files);
    let pinned = match &only {
        Some(_) => pinned.restricted_to(actual.files.keys().map(String::as_str)),
        None => pinned,
    };
    // The baseline holds the counts of a Grammar Version that is the version of
    // the server.
    let pinned = if version == GRAMMAR_VERSION {
        pinned
    } else {
        pinned.with_newer_grammar(|name| known.of_newer_grammar(name))
    };
    let differences = pinned.differences(&actual);
    assert!(
        differences.is_empty(),
        "the run differs from the pinned baseline; pin it with {UPDATE_VARIABLE}=1 if the change is intended:\n{}",
        differences.join("\n")
    );
}

/// The two pinned files agree on the number of known divergences of each
/// corpus file. This needs no server.
#[test]
fn every_counted_divergence_has_a_pin() {
    for version in VERSIONS {
        every_counted_divergence_of_a_version_has_a_pin(version.major());
    }
}

fn every_counted_divergence_of_a_version_has_a_pin(major: u32) {
    let baseline = Baseline::load(major)
        .unwrap_or_else(|| panic!("no baseline at {}", Baseline::path(major).display()));
    let known = KnownDivergences::load(major);
    for (name, counts) in &baseline.files {
        assert_eq!(
            counts.known_divergence,
            known.of_file(name, false).len(),
            "PostgreSQL {major}, {name}: the counts and the pinned divergences differ"
        );
    }
    for name in known.files.keys() {
        assert!(
            baseline.files.contains_key(name),
            "{name} is not in the baseline of PostgreSQL {major}"
        );
    }
}
