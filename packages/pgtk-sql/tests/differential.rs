//! Differential parser test: pgtk-sql vs the raw parser of the target
//! version's pinned PostgreSQL release, over what psql sends to the server for
//! PostgreSQL's regression scripts.
//!
//! The statements come from two corpora:
//!
//! - The regression suite of the target version's own release
//!   (`baselines/suites/<feature>.json`). [`the_suite_of_the_target_version`]
//!   checks all of it.
//! - The suite of PostgreSQL 17.9, the same for each version
//!   (`baselines/postgresql-17.9-submissions.json`), with one test for each
//!   file. On an older version it holds syntax that is too new, which the
//!   build must reject, and it gives `minimum_version_corpus.rs` the answer of
//!   every oracle about the same statements.
//!
//! `pgtk-psql/tests/submissions.rs` derives the submissions (issue #10). No
//! psql syntax, COPY data or `\.` line goes to either parser.
//! See docs/plans/2026-05-21-differential-parser-testing-design.md and
//! docs/differential-baseline.md.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use pgtk_oracle::parse_ok;
use support::baseline::{
    Baseline, FrozenStatements, FrozenSubmissions, GapOutcome, OutcomeTotals,
    PendingOverAcceptance, PendingOverAcceptances, SubmissionKind, VersionBaseline, VersionGap,
    render_version_baseline,
};
use support::diff_check::{OVER_ACCEPTANCE, Outcome, check_submission};

fn fixture_name(name: &str) -> &str {
    name.strip_prefix("r#").unwrap_or(name)
}

fn baseline_name(name: &str) -> String {
    format!("{}.sql", fixture_name(name))
}

/// The differential result of one frozen submission with this build's
/// oracle. `None` for a submission that the differential does not check.
struct SubmissionResult {
    oracle_accepts: bool,
    outcome: Outcome,
}

impl SubmissionResult {
    /// The version gap of the submission, or `None` when pgtk-sql agrees
    /// with the oracle.
    fn gap_outcome(&self) -> Option<GapOutcome> {
        match &self.outcome {
            Outcome::Pass => None,
            Outcome::Skip(_) => Some(GapOutcome::Skip),
            Outcome::Fail(_) => Some(GapOutcome::Fail),
        }
    }
}

/// Check every frozen server submission of one file of `corpus` against this
/// build's oracle. `name` is the baseline file name, for example `join.sql`.
fn check_corpus_file(corpus: &FrozenSubmissions, name: &str) -> Vec<Option<SubmissionResult>> {
    let frozen = corpus.file(name);
    // The frozen corpus is read by Git blob ID, so its identity is exact
    // even when the oracle is a different PostgreSQL release.
    let text = frozen.source();
    let submissions = frozen
        .submissions(&text)
        .unwrap_or_else(|error| panic!("{name}: cannot load frozen submissions: {error}"));
    submissions
        .iter()
        .map(|submission| {
            (submission.kind == SubmissionKind::Server).then(|| SubmissionResult {
                oracle_accepts: parse_ok(&submission.text),
                outcome: check_submission(&submission.text),
            })
        })
        .collect()
}

/// One file of the shared PostgreSQL 17.9 corpus.
fn run_corpus_file(name: &str) {
    // Fixture names that collide with Rust keywords (`async`, `box`, `enum`)
    // are written as raw identifiers in `corpus_tests!`. `stringify!` keeps
    // the `r#` prefix, but the fixture file name has none — strip it so
    // the name matches the baseline.
    let problems = compare_file(VersionBaseline::active_shared(), &baseline_name(name));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The regression suite of the release that the target version pins: pgtk-sql
/// gives the answer of that release's own parser for each statement.
#[test]
fn the_suite_of_the_target_version() {
    let version = VersionBaseline::active();
    let problems = for_each_file(version.corpus, |file| compare_file(version, file))
        .into_iter()
        .flat_map(|(_, problems)| problems)
        .collect::<Vec<_>>();
    eprintln!(
        "{}: {:?}",
        version.corpus.corpus.name,
        version.expected_totals()
    );
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Calls `check` for each file of `corpus` on all cores. The results are in
/// file order.
fn for_each_file<T: Send>(
    corpus: &'static FrozenSubmissions,
    check: impl Fn(&str) -> T + Sync,
) -> Vec<(&'static str, T)> {
    let files = corpus.file_names().into_iter().collect::<Vec<_>>();
    let workers = std::thread::available_parallelism().map_or(4, usize::from);
    let next = AtomicUsize::new(0);
    let mut results = std::thread::scope(|scope| {
        let handles = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut results = Vec::new();
                    while let Some(file) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                        results.push((*file, check(file)));
                    }
                    results
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("corpus worker"))
            .collect::<Vec<_>>()
    });
    results.sort_by_key(|(file, _)| *file);
    results
}

/// Compares pgtk-sql with the oracle on one file of the corpus of `version`,
/// and returns each difference from the baseline.
fn compare_file(version: &VersionBaseline, name: &str) -> Vec<String> {
    let frozen = version.corpus.file(name);
    assert_eq!(
        (pgtk_oracle::POSTGRES_REF, pgtk_oracle::POSTGRES_COMMIT),
        (version.oracle_ref.as_str(), version.oracle_commit.as_str()),
        "the {} version baseline is not from this oracle",
        version.feature
    );
    let recorded_accepts = version.oracle_accepts(name);
    let listed_gaps = version.gaps_in(name);
    let pending_here = pending_in(version.corpus, name);

    let results = check_corpus_file(version.corpus, name);
    assert_eq!(
        results.len(),
        frozen.ranges().len(),
        "{name}: the submission count changed from the frozen submissions"
    );

    let mut actual = OutcomeTotals {
        checked: 0,
        pass: 0,
        skip: 0,
        fail: 0,
    };
    let mut excluded = BTreeMap::<&str, usize>::new();
    let mut oracle_changes = Vec::new();
    let mut skips = Vec::new();
    let mut failures = Vec::new();
    let mut unlisted_gaps = Vec::new();
    let mut stale_gaps = Vec::new();
    let mut stale_pending = Vec::new();
    let mut expected_gaps = 0;

    for (i, result) in results.iter().enumerate() {
        let Some(result) = result else {
            let reason = frozen.kinds()[i]
                .exclusion()
                .expect("only server SQL is checked");
            *excluded.entry(reason).or_default() += 1;
            continue;
        };
        actual.checked += 1;
        if Some(result.oracle_accepts) != recorded_accepts[i] {
            oracle_changes.push(format!(
                "  submission {i}: the oracle now {} it",
                if result.oracle_accepts {
                    "accepts"
                } else {
                    "rejects"
                }
            ));
        }
        // A known over-acceptance (#95) applies only where this version's
        // oracle rejects the submission.
        if let Some(entry) = pending_here.get(&i)
            && !result.oracle_accepts
        {
            assert!(
                !listed_gaps.contains_key(&i),
                "{name}: submission {i} is both a pending over-acceptance and a version gap"
            );
            match &result.outcome {
                Outcome::Fail(reason) if reason.starts_with(OVER_ACCEPTANCE) => expected_gaps += 1,
                other => {
                    stale_pending.push(format!("  submission {i} ({}): now {other:?}", entry.cause))
                }
            }
            continue;
        }
        let gap = result.gap_outcome();
        match (listed_gaps.get(&i), gap) {
            (Some(listed), Some(gap))
                if listed.pg_sql == gap && listed.oracle_accepts == result.oracle_accepts =>
            {
                // An expected version gap: the grammar work of the version
                // removes it.
                expected_gaps += 1;
                continue;
            }
            (Some(listed), _) => {
                stale_gaps.push(format!(
                    "  submission {i}: listed as pg_sql={} oracle={}, now {:?} with oracle {}",
                    listed.pg_sql.name(),
                    if listed.oracle_accepts {
                        "accept"
                    } else {
                        "reject"
                    },
                    result.outcome,
                    if result.oracle_accepts {
                        "accept"
                    } else {
                        "reject"
                    },
                ));
                continue;
            }
            (None, Some(gap)) => unlisted_gaps.push(format!(
                "  submission {i}: {} (oracle {}): {:?}",
                gap.name(),
                if result.oracle_accepts {
                    "accept"
                } else {
                    "reject"
                },
                result.outcome
            )),
            (None, None) => {}
        }
        match &result.outcome {
            Outcome::Pass => actual.pass += 1,
            Outcome::Skip(reason) => {
                actual.skip += 1;
                skips.push(format!("  submission {i}: {reason}"));
            }
            Outcome::Fail(reason) => {
                actual.fail += 1;
                failures.push(format!("  submission {i}: {reason}"));
            }
        }
    }

    eprintln!(
        "[{name}] submissions={} pass={} skip={} fail={} expected_version_gaps={} excluded={:?}",
        results.len(),
        actual.pass,
        actual.skip,
        actual.fail,
        expected_gaps,
        excluded
    );
    let mut problems = Vec::new();
    if !oracle_changes.is_empty() {
        problems.push(format!(
            "{name}: the oracle outcomes differ from the {} version baseline; \
             regenerate it (docs/differential-baseline.md):\n{}",
            version.feature,
            oracle_changes.join("\n")
        ));
    }
    if !stale_pending.is_empty() {
        problems.push(format!(
            "{name}: pending over-acceptances (baselines/pending-over-acceptance.json) \
             changed; remove the entry of each fixed submission \
             (docs/differential-baseline.md):\n{}",
            stale_pending.join("\n")
        ));
    }
    if !(stale_gaps.is_empty() && unlisted_gaps.is_empty()) {
        problems.push(format!(
            "{name}: the expected version gaps of {} are stale; regenerate the version \
             baseline and review the change (docs/differential-baseline.md)\n\
             listed gaps that changed:\n{}\nunlisted disagreements:\n{}",
            version.feature,
            stale_gaps.join("\n"),
            unlisted_gaps.join("\n")
        ));
    }
    if actual.fail != 0 {
        problems.push(format!(
            "{name}: differential failures were introduced:\n{}",
            failures.join("\n")
        ));
    }
    if actual.skip != 0 {
        problems.push(format!(
            "{name}: submissions that are not expected version gaps were skipped:\n{}",
            skips.join("\n")
        ));
    }
    if problems.is_empty() && actual.pass + expected_gaps != actual.checked {
        problems.push(format!(
            "{name}: every checked submission passes or is an expected version gap"
        ));
    }
    problems
}

/// The pending over-acceptances of one file. The list names submissions of
/// the shared corpus.
fn pending_in(
    corpus: &FrozenSubmissions,
    name: &str,
) -> BTreeMap<usize, &'static PendingOverAcceptance> {
    if corpus.corpus == FrozenSubmissions::shared().corpus {
        PendingOverAcceptances::pinned().entries_in(name)
    } else {
        BTreeMap::new()
    }
}

/// Regenerate the version baselines of this build's target version, over its
/// own suite and over the shared corpus, from its oracle. It is not a normal test: run it explicitly and review the diff.
///
/// ```sh
/// cargo test -p pgtk-sql --no-default-features --features pg16,spans,postgres-oracle \
///   --test differential -- --ignored regenerate_version_baseline
/// ```
#[test]
#[ignore = "writes baselines/{target-versions,postgresql-17.9-outcomes}/<feature>.json"]
fn regenerate_version_baseline() {
    let feature = pgtk_sql::TARGET_VERSION.feature();
    for (directory, corpus) in [
        ("target-versions", FrozenSubmissions::suite_of(feature)),
        ("postgresql-17.9-outcomes", FrozenSubmissions::shared()),
    ] {
        let path = format!(
            "{}/baselines/{directory}/{feature}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        regenerate(feature, corpus, &path);
    }
}

fn regenerate(feature: &str, corpus: &'static FrozenSubmissions, path: &str) {
    let per_file = for_each_file(corpus, |file| check_corpus_file(corpus, file));

    let mut oracle_accepts = BTreeMap::new();
    let mut gaps = Vec::new();
    for (file, results) in per_file {
        let ranges = corpus.file(file).ranges();
        let pending = pending_in(corpus, file);
        for (index, result) in results.iter().enumerate() {
            let Some(result) = result else {
                continue;
            };
            if !result.oracle_accepts
                && let Some(entry) = pending.get(&index)
            {
                // A pending over-acceptance is in its own list, not a gap.
                eprintln!(
                    "pending over-acceptance {file}:{index} ({}): {:?}",
                    entry.cause, result.outcome
                );
                continue;
            }
            if let Some(pg_sql) = result.gap_outcome() {
                // The reason is not in the baseline; print it for the review.
                eprintln!(
                    "gap {file}:{index} {} oracle={}: {:?}",
                    pg_sql.name(),
                    if result.oracle_accepts {
                        "accept"
                    } else {
                        "reject"
                    },
                    result.outcome
                );
                gaps.push(VersionGap {
                    file: file.to_owned(),
                    submission_index: index,
                    byte_range: ranges[index].clone(),
                    pg_sql,
                    oracle_accepts: result.oracle_accepts,
                });
            }
        }
        oracle_accepts.insert(
            file.to_owned(),
            results
                .iter()
                .map(|result| result.as_ref().map(|result| result.oracle_accepts))
                .collect::<Vec<_>>(),
        );
    }
    gaps.sort_by(|a, b| (&a.file, a.submission_index).cmp(&(&b.file, b.submission_index)));

    std::fs::write(
        path,
        render_version_baseline(feature, corpus, &oracle_accepts, &gaps),
    )
    .unwrap_or_else(|error| panic!("cannot write {path}: {error}"));
    eprintln!("wrote {path}: {} expected version gaps", gaps.len());
}

macro_rules! corpus_tests {
    ($($name:ident),* $(,)?) => {
        const CORPUS_FILES: &[&str] = &[$(stringify!($name)),*];

        $(
            #[test]
            fn $name() { run_corpus_file(stringify!($name)); }
        )*

        #[test]
        fn corpus_membership_matches_frozen_baseline() {
            let declared = CORPUS_FILES
                .iter()
                .map(|name| baseline_name(name))
                .collect::<BTreeSet<_>>();
            let expected = Baseline::pinned()
                .file_names()
                .into_iter()
                .map(str::to_owned)
                .collect::<BTreeSet<_>>();

            assert_eq!(declared, expected);
            assert_eq!(
                FrozenStatements::pinned().file_names(),
                Baseline::pinned().file_names()
            );
            assert_eq!(
                FrozenSubmissions::shared().file_names(),
                Baseline::pinned().file_names()
            );
            for name in Baseline::pinned().file_names() {
                assert_eq!(
                    FrozenSubmissions::shared().file(name).source_git_blob,
                    FrozenStatements::pinned().file(name).source_git_blob,
                    "{name}: the submissions and the legacy spans read the same blob"
                );
            }
            assert_eq!(FrozenStatements::pinned().total_statements(), 43_474);
            assert_eq!(FrozenSubmissions::shared().total(), TOTAL_SUBMISSIONS);
        }
    };
}

/// The number of psql submissions of the shared corpus (docs/differential-baseline.md).
const TOTAL_SUBMISSIONS: usize = 44_428;

// One entry per file in the PostgreSQL submodule's regression SQL
// corpus (vendor/postgres/src/test/regress/sql/). Generated with:
//   ls vendor/postgres/src/test/regress/sql/*.sql \
//     | xargs -n1 basename | sed 's/\.sql$//' \
//     | grep -E '^[A-Za-z_][A-Za-z0-9_]*$' | tr '\n' ','
//
// The four `collate.*` fixtures (collate.icu.utf8, collate.linux.utf8,
// collate.utf8, collate.windows.win1252) carry dots and are not valid Rust
// identifiers, so they cannot be macro-generated test functions and are
// omitted. The dotless `collate` fixture is included.
corpus_tests! {
    advisory_lock, aggregates, alter_generic, alter_operator, alter_table,
    amutils, arrays, r#async, bit, bitmapops, boolean, r#box, brin_bloom,
    brin_multi, brin, btree_index, case, char, circle, cluster, collate,
    combocid, comments, compression, constraints, conversion, copy, copy2,
    copydml, copyselect, create_aggregate, create_am, create_cast,
    create_function_c, create_function_sql, create_index_spgist,
    create_index, create_misc, create_operator, create_procedure,
    create_role, create_schema, create_table_like, create_table,
    create_type, create_view, database, date, dbsize, delete, dependency,
    domain, drop_if_exists, drop_operator, encoding, r#enum, equivclass,
    errors, euc_kr, event_trigger_login, event_trigger, explain,
    expressions, fast_default, float4, float8, foreign_data, foreign_key,
    functional_deps, generated, geometry, gin, gist, groupingsets, guc,
    hash_func, hash_index, hash_part, horology, identity, incremental_sort,
    index_including_gist, index_including, indexing, indirect_toast, inet,
    infinite_recurse, inherit, init_privs, insert_conflict, insert, int2,
    int4, int8, interval, join_hash, join, json_encoding, json,
    jsonb_jsonpath, jsonb, jsonpath_encoding, jsonpath, largeobject, limit,
    line, lock, lseg, macaddr, macaddr8, maintain_every, matview, md5,
    memoize, merge, misc_functions, misc_sanity, misc, money,
    multirangetypes, mvcc, name, namespace, numeric_big, numeric,
    numerology, object_address, oid, oidjoins, opr_sanity,
    partition_aggregate, partition_info, partition_join, partition_prune,
    password, path, pg_lsn, plancache, plpgsql, point, polygon,
    polymorphism, portals_p2, portals, predicate, prepare, prepared_xacts,
    privileges, psql_crosstab, psql, publication, random, rangefuncs,
    rangetypes, regex, regproc, reindex_catalog, reloptions,
    replica_identity, returning, roleattributes, rowsecurity, rowtypes,
    rules, sanity_check, security_label, select_distinct_on,
    select_distinct, select_having, select_implicit, select_into,
    select_parallel, select_views, select, sequence, spgist,
    sqljson_jsontable, sqljson_queryfuncs, sqljson, stats_ext, stats,
    strings, subscription, subselect, sysviews, tablesample, tablespace,
    temp, test_setup, text, tid, tidrangescan, tidscan, time, timestamp,
    timestamptz, timetz, transactions, triggers, truncate, tsdicts,
    tsearch, tsrf, tstypes, tuplesort, txid, type_sanity, typed_table,
    unicode, union, updatable_views, update, uuid, vacuum_parallel, vacuum,
    varchar, window, with, write_parallel, xid, xml, xmlmap,
}

/// The rejected submissions of the shared corpus whose PostgreSQL part does not yet agree with
/// PostgreSQL, as `(file, submission index, PostgreSQL's message, target
/// versions)`.
///
/// Each is a `gram.y` action that refuses what its rule matched with an
/// `ereport` of its own, where pgtk-sql's grammar does not match the
/// construct at all. pgtk-sql rejects each of them, as PostgreSQL does, but
/// with a syntax error at a later token. Each needs the grammar to match the
/// construct and refuse it with a declared rejection. A gap belongs to the
/// versions that name it: another version accepts the construct, words the
/// refusal otherwise, or has no such `ereport`.
#[cfg(feature = "spans")]
const REJECTION_GAPS: &[(&str, usize, &str, &[u8])] = &[
    (
        "aggregates.sql",
        214,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "merge.sql",
        36,
        "subquery in FROM must have an alias",
        &[15],
    ),
    (
        "random.sql",
        27,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "random.sql",
        28,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "random.sql",
        29,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "subselect.sql",
        5,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "subselect.sql",
        36,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "subselect.sql",
        37,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "subselect.sql",
        38,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "subselect.sql",
        39,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "subselect.sql",
        42,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "union.sql",
        190,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
    (
        "window.sql",
        45,
        "subquery in FROM must have an alias",
        &[14, 15],
    ),
];

/// The major version of the build.
#[cfg(feature = "spans")]
const fn target_major() -> u8 {
    if cfg!(feature = "since-pg19") {
        19
    } else if cfg!(feature = "since-pg18") {
        18
    } else if cfg!(feature = "since-pg17") {
        17
    } else if cfg!(feature = "since-pg16") {
        16
    } else if cfg!(feature = "since-pg15") {
        15
    } else {
        14
    }
}

/// The rejections of one corpus file, compared with PostgreSQL's.
#[cfg(feature = "spans")]
#[derive(Default)]
struct RejectionReport {
    checked: usize,
    /// `(submission index, PostgreSQL's message, both reports)`.
    mismatches: Vec<(usize, String, String)>,
}

#[cfg(feature = "spans")]
fn compare_rejections(corpus: &FrozenSubmissions, name: &str) -> RejectionReport {
    use pgtk_sql::document::{SqlParseError, parse_sql};

    let frozen = corpus.file(name);
    let text = frozen.source();
    let submissions = frozen
        .submissions(&text)
        .unwrap_or_else(|error| panic!("{name}: cannot load frozen submissions: {error}"));
    let mut report = RejectionReport::default();
    for (index, submission) in submissions.iter().enumerate() {
        if submission.kind != SubmissionKind::Server {
            continue;
        }
        let Some(expected) = pgtk_oracle::parse_report(&submission.text) else {
            continue;
        };
        let rejection = match parse_sql(&submission.text) {
            Err(SqlParseError::Rejected(rejection)) => rejection,
            // An over-acceptance is the differential's failure, not this one's.
            Ok(_) => continue,
            Err(SqlParseError::Fatal(fatal)) => panic!("{name} #{index}: {fatal}"),
        };
        report.checked += 1;
        let actual = rejection.postgres();
        let actual = (
            actual.sqlstate().to_owned(),
            actual.message().to_owned(),
            actual.position(),
        );
        let expected = (expected.sqlstate, expected.message, expected.position);
        if actual != expected {
            let text = format!(
                "{name} #{index}: {:?}\n  pgtk-sql:   {actual:?}\n  PostgreSQL: {expected:?}",
                submission.text
            );
            report.mismatches.push((index, expected.1, text));
        }
    }
    report
}

/// Each submission that PostgreSQL rejects and pgtk-sql rejects: the
/// PostgreSQL part of the Rejection is the SQLSTATE, message and cursor
/// position that the oracle reports (issue #76), except for the
/// [`REJECTION_GAPS`].
#[cfg(feature = "spans")]
#[test]
fn rejections_report_what_postgresql_reports() {
    let mut gaps = REJECTION_GAPS
        .iter()
        .filter(|(_, _, _, versions)| versions.contains(&target_major()))
        .map(|(file, index, message, _)| (*file, *index, (*message).to_owned()))
        .collect::<BTreeSet<_>>();
    let corpus = FrozenSubmissions::shared();
    let mut checked = 0;
    let mut mismatches = Vec::new();
    for (name, report) in for_each_file(corpus, |name| compare_rejections(corpus, name)) {
        checked += report.checked;
        for (index, message, text) in report.mismatches {
            if !gaps.remove(&(name, index, message)) {
                mismatches.push(text);
            }
        }
    }
    eprintln!("checked {checked} rejections");
    assert!(checked > 0, "the corpus has rejected submissions");
    assert!(
        gaps.is_empty(),
        "these agree with PostgreSQL now; remove them from REJECTION_GAPS: {gaps:?}"
    );
    assert!(
        mismatches.is_empty(),
        "{} of {checked} rejections disagree with PostgreSQL:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

/// The same for the suite of the target version, which has none of the gaps.
#[cfg(feature = "spans")]
#[test]
fn suite_rejections_report_what_postgresql_reports() {
    let corpus = FrozenSubmissions::suite_of(pgtk_sql::TARGET_VERSION.feature());
    let mut checked = 0;
    let mut mismatches = Vec::new();
    for (_, report) in for_each_file(corpus, |name| compare_rejections(corpus, name)) {
        checked += report.checked;
        mismatches.extend(report.mismatches.into_iter().map(|(_, _, text)| text));
    }
    eprintln!("checked {checked} rejections of the suite");
    assert!(checked > 0, "the suite has rejected submissions");
    assert!(
        mismatches.is_empty(),
        "{} of {checked} rejections disagree with PostgreSQL:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}
