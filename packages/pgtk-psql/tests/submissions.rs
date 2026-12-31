//! The psql submissions of PostgreSQL's regression suites (issue #10).
//!
//! The PostgreSQL-oracle differential of pgtk-sql gives the raw parser only
//! what psql sends to the server: each query buffer of each regression
//! script, as [`pgtk_psql::Rendered::submissions`] gives it. pgtk-sql cannot
//! depend on pgtk-psql, so the submissions are frozen in
//! `packages/pgtk-sql/baselines`. This test derives them again from the
//! scripts (read by Git blob ID) and requires the same bytes. A change of
//! pgtk-psql that moves a submission thus fails here, and the artifact and the
//! version baselines are regenerated and reviewed together
//! (`packages/pgtk-sql/docs/differential-baseline.md`).
//!
//! There are two kinds of artifact:
//!
//! - `suites/<feature>.json`: the suite of the pinned release of the version
//!   feature of this build (`packages/pgtk-oracle/pins.tsv`).
//! - `postgresql-17.9-submissions.json`: the corpus that every version shares.
//!   Its scripts are those of PostgreSQL 17.9, and pg_regress runs them with
//!   the psql of the same release, so only the `pg17` build derives it.
//!
//! pg_regress gives psql two variables (`src/test/regress/pg_regress_main.c`):
//! `-v HIDE_TABLEAM=on -v HIDE_TOAST_COMPRESSION=on`.
//!
//! ```sh
//! cargo test -p pgtk-psql --no-default-features --features pg17 \
//!   --test submissions -- --ignored regenerate_frozen_submissions
//! ```

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "support/derive.rs"]
mod derive;

#[cfg(feature = "pg17")]
use derive::overlaps;

/// The legacy statement spans of pgtk-sql name the corpus files and their
/// blobs.
const LEGACY_STATEMENTS: &str =
    include_str!("../../pgtk-sql/baselines/postgresql-17.9-statements.json");
/// The PostgreSQL 17.9 commit of the corpus.
const POSTGRES_GITLINK: &str = "6d396980fc5aed4f1a525e0bd75cb16b25ed40ca";
/// The pinned PostgreSQL releases: `feature<TAB>ref<TAB>commit`.
const PINS: &str = include_str!("../../pgtk-oracle/pins.tsv");
/// Where PostgreSQL keeps its regression tests.
const REGRESS: &str = "src/test/regress";

/// One corpus and the artifact that records its submissions.
struct Corpus {
    release: String,
    gitlink: String,
    /// The version feature of the psql that sends the submissions.
    psql: String,
    /// The artifact, relative to `packages/pgtk-sql/baselines`.
    artifact: String,
    files: Vec<CorpusFile>,
}

/// The output of git in the `vendor/postgres` submodule, or why it failed.
fn git(arguments: &[&str]) -> Result<Vec<u8>, String> {
    let repository = concat!(env!("CARGO_MANIFEST_DIR"), "/../../vendor/postgres");
    let output = std::process::Command::new("git")
        .args(["-C", repository])
        .args(arguments)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    Ok(output.stdout)
}

/// The suite of the pinned release of this build's version feature.
///
/// PostgreSQL 14 keeps ten more scripts in `src/test/regress/input`, where
/// pg_regress fills in the paths of the machine. The paths are inside
/// strings, so the parser gives the same answer without them.
fn suite() -> Corpus {
    let feature = pgtk_sql::TARGET_VERSION.feature();
    let (reference, commit) = PINS
        .lines()
        .filter_map(|line| line.strip_prefix(feature)?.strip_prefix('\t'))
        .find_map(|pin| pin.split_once('\t'))
        .unwrap_or_else(|| panic!("pins.tsv has no {feature}"));
    let mut files = Vec::new();
    for (directory, extension) in [("sql", ".sql"), ("input", ".source")] {
        let tree = format!("{commit}:{REGRESS}/{directory}");
        let listing = match git(&["ls-tree", &tree]) {
            Ok(listing) => listing,
            // Only PostgreSQL 14 has the `input` directory.
            Err(_) if directory == "input" && feature != "pg14" => continue,
            Err(error) => panic!(
                "cannot list {tree} ({error}); run \
                 `packages/pgtk-sql/scripts/fetch-postgres-pins`"
            ),
        };
        for entry in String::from_utf8(listing).expect("file names").lines() {
            let (attributes, file) = entry.split_once('\t').expect("a tree entry");
            let Some(name) = file.strip_suffix(extension) else {
                continue;
            };
            files.push(CorpusFile {
                name: format!("{name}.sql"),
                blob: attributes.rsplit(' ').next().expect("a blob ID").to_owned(),
                legacy_ranges: Vec::new(),
                legacy_kinds: Vec::new(),
            });
        }
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Corpus {
        release: reference
            .strip_prefix("REL_")
            .unwrap_or_else(|| panic!("the pin {reference} is not a release tag"))
            .replace('_', "."),
        gitlink: commit.to_owned(),
        psql: feature.to_owned(),
        artifact: format!("suites/{feature}.json"),
        files,
    }
}

/// The PostgreSQL 17.9 corpus that every target version shares.
fn shared() -> Corpus {
    Corpus {
        release: "17.9".to_owned(),
        gitlink: POSTGRES_GITLINK.to_owned(),
        psql: "pg17".to_owned(),
        artifact: "postgresql-17.9-submissions.json".to_owned(),
        files: legacy_files(),
    }
}

/// The corpora whose submissions the psql of this build sends.
fn corpora() -> Vec<Corpus> {
    let mut corpora = vec![suite()];
    if cfg!(feature = "pg17") {
        corpora.push(shared());
    }
    corpora
}

/// One corpus file, with its legacy statement spans if the legacy split read it.
#[cfg_attr(
    not(feature = "pg17"),
    expect(dead_code, reason = "only the pg17 build compares the legacy spans")
)]
struct CorpusFile {
    name: String,
    blob: String,
    legacy_ranges: Vec<Range<usize>>,
    legacy_kinds: Vec<u8>,
}

fn parse_range(encoded: &str) -> Range<usize> {
    let (start, end) = encoded.split_once(':').expect("encoded byte range");
    start.parse().expect("range start")..end.parse().expect("range end")
}

fn legacy_files() -> Vec<CorpusFile> {
    let document: serde_json::Value =
        serde_json::from_str(LEGACY_STATEMENTS).expect("legacy statement spans");
    assert_eq!(
        document["postgres"]["gitlink"].as_str(),
        Some(POSTGRES_GITLINK)
    );
    document["files"]
        .as_array()
        .expect("files")
        .iter()
        .map(|file| {
            let ranges = file["byte_ranges"].as_str().expect("byte ranges");
            CorpusFile {
                name: file["file"].as_str().expect("file").to_owned(),
                blob: file["source_git_blob"].as_str().expect("blob").to_owned(),
                legacy_ranges: if ranges.is_empty() {
                    Vec::new()
                } else {
                    ranges.split(',').map(parse_range).collect()
                },
                legacy_kinds: file["legacy_item_kinds"]
                    .as_str()
                    .expect("kinds")
                    .bytes()
                    .collect(),
            }
        })
        .collect()
}

impl CorpusFile {
    /// The source, read by its Git blob ID from `vendor/postgres`. One script,
    /// for a collation of Windows, is not UTF-8. A replacement character
    /// stands for each of its other bytes, in names and comments.
    fn source(&self) -> String {
        let bytes = git(&["cat-file", "blob", &self.blob]).unwrap_or_else(|error| {
            panic!(
                "cannot read the corpus blob {} of {}: {error}",
                self.blob, self.name
            )
        });
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

fn derive(file: &CorpusFile, source: &str) -> derive::Derived {
    derive::derive(&file.name, source, &derive::regression_variables())
}

/// The source and the submissions of each file, in order, derived on all cores.
fn derive_all(files: &[CorpusFile]) -> Vec<(String, derive::Derived)> {
    let workers = std::thread::available_parallelism().map_or(4, usize::from);
    let next = AtomicUsize::new(0);
    let mut results = std::thread::scope(|scope| {
        let handles = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut results = Vec::new();
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(file) = files.get(index) else {
                            return results;
                        };
                        let source = file.source();
                        let derived = derive(file, &source);
                        results.push((index, (source, derived)));
                    }
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("corpus worker"))
            .collect::<Vec<_>>()
    });
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, result)| result).collect()
}

/// The artifact text for one corpus.
fn render_artifact(corpus: &Corpus) -> String {
    let files = &corpus.files;
    let mut lines = Vec::new();
    let mut totals = std::collections::BTreeMap::<char, usize>::new();
    let mut total = 0;
    for (file, (source, derived)) in files.iter().zip(derive_all(files)) {
        for kind in derived.kinds.chars() {
            *totals.entry(kind).or_default() += 1;
        }
        total += derived.ranges.len();
        let ranges = derived
            .ranges
            .iter()
            .map(|range| format!("{}:{}", range.start, range.end))
            .collect::<Vec<_>>()
            .join(",");
        let rewrites = derived
            .rewrites
            .iter()
            .map(|(index, origin, text)| {
                serde_json::json!([index, format!("{}:{}", origin.start, origin.end), text])
            })
            .collect::<Vec<_>>();
        // The keys in a fixed order, the name first.
        let value = |value: serde_json::Value| value.to_string();
        lines.push(format!(
            "{{\"file\":{},\"source_git_blob\":{},\"source_bytes\":{},\
             \"submission_count\":{},\"kinds\":{},\"byte_ranges\":{},\"rewrites\":{}}}",
            value(serde_json::json!(file.name)),
            value(serde_json::json!(file.blob)),
            source.len(),
            derived.ranges.len(),
            value(serde_json::json!(derived.kinds)),
            value(serde_json::json!(ranges)),
            value(serde_json::json!(rewrites)),
        ));
    }
    let line = |value: serde_json::Value| serde_json::to_string(&value).expect("render JSON");
    format!(
        "{{\n  \"schema_version\": 1,\n  \"name\": {},\n  \
         \"postgres\": {},\n  \"corpus_root\": \"vendor/postgres/src/test/regress/sql\",\n  \
         \"derivation\": {},\n  \"encoding\": \"comma-separated-byte-ranges-v1\",\n  \
         \"kinds\": {},\n  \"totals\": {},\n  \"files\": [\n    {}\n  ]\n}}\n",
        line(serde_json::json!(format!("postgresql-{}", corpus.release))),
        line(serde_json::json!({"release": corpus.release, "gitlink": corpus.gitlink})),
        line(serde_json::json!({
            "method": "pgtk_psql::Rendered::submissions",
            "psql": corpus.psql,
            "variables": {"HIDE_TABLEAM": "on", "HIDE_TOAST_COMPRESSION": "on"},
            "test": "packages/pgtk-psql/tests/submissions.rs",
        })),
        line(serde_json::json!({
            "S": "server SQL: the differential checks it",
            "E": "an empty query buffer: no SQL token but `;`. At a `;` psql sends an empty query, and at a send command it sends the previous query again",
            "U": "an interpolation of a variable that is not set, also through the value of another variable: the value comes from the execution (\\gset, \\getenv, LASTOID)",
            "C": "an unknown meta-command: psql sends none of it, and pgtk-psql keeps it in the text",
        })),
        line(serde_json::json!({
            "files": files.len(),
            "submissions": total,
            "S": totals.get(&'S').copied().unwrap_or(0),
            "E": totals.get(&'E').copied().unwrap_or(0),
            "U": totals.get(&'U').copied().unwrap_or(0),
            "C": totals.get(&'C').copied().unwrap_or(0),
        })),
        lines.join(",\n    "),
    )
}

fn artifact_path(corpus: &Corpus) -> String {
    format!(
        "{}/../pgtk-sql/baselines/{}",
        env!("CARGO_MANIFEST_DIR"),
        corpus.artifact
    )
}

#[test]
fn the_frozen_submissions_are_what_psql_sends() {
    for corpus in corpora() {
        let expected = render_artifact(&corpus);
        let path = artifact_path(&corpus);
        let actual = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("cannot read {path}: {error}"));
        if actual != expected {
            let actual = actual.lines().collect::<BTreeSet<_>>();
            let changed = expected
                .lines()
                .filter(|line| !actual.contains(line))
                .map(|line| line.chars().take(120).collect::<String>())
                .collect::<Vec<_>>();
            panic!(
                "the psql submissions of the corpus changed; regenerate {} and the \
                 version baselines, and review the change \
                 (packages/pgtk-sql/docs/differential-baseline.md):\n{}",
                corpus.artifact,
                changed.join("\n")
            );
        }
    }
}

#[test]
#[ignore = "writes the submissions files in packages/pgtk-sql/baselines"]
fn regenerate_frozen_submissions() {
    for corpus in corpora() {
        let path = artifact_path(&corpus);
        std::fs::write(&path, render_artifact(&corpus))
            .unwrap_or_else(|error| panic!("cannot write {path}: {error}"));
        eprintln!("wrote {path}");
    }
}

/// The end of the last SQL token of a legacy statement range: the legacy
/// split kept the trivia after the terminator in the range.
#[cfg(feature = "pg17")]
fn legacy_core(source: &str, range: &Range<usize>) -> Range<usize> {
    let text = &source[range.clone()];
    let start = range.start + (text.len() - text.trim_start().len());
    let lexed = pgtk_sql::lex(text);
    let end = match lexed.tokens().last() {
        Some(token) if lexed.errors().next().is_none() => range.start + token.span().range().end,
        _ => range.start + text.trim_end().len(),
    };
    start..end.max(start)
}

/// The membership change from the legacy statement ranges to the psql
/// submissions, file by file. A diagnostic for the baseline review, not a
/// gate.
///
/// ```sh
/// cargo test -p pgtk-psql --no-default-features --features pg17 \
///   --test submissions -- --ignored --nocapture compare_with_the_legacy_ranges
/// ```
#[cfg(feature = "pg17")]
#[test]
#[ignore = "diagnostic listing for the baseline review"]
fn compare_with_the_legacy_ranges() {
    let verbose = std::env::var_os("PGTK_SUBMISSIONS_VERBOSE").is_some();
    let mut totals = [0usize; 13];
    println!(
        "file | legacy (S/E) | submissions (S/E/U/C) | same | merged | earlier start | \
         other end | new | legacy only (S/E)"
    );
    for file in legacy_files() {
        let source = file.source();
        let derived = derive(&file, &source);
        let legacy = file
            .legacy_ranges
            .iter()
            .map(|range| legacy_core(&source, range))
            .collect::<Vec<_>>();
        let mut matched_legacy = vec![false; legacy.len()];
        let (mut same, mut new) = (0, 0);
        // A submission that holds more than one legacy item, one that starts
        // before its legacy item (a block comment that psql keeps), and one
        // that ends at another place (a send command and its arguments).
        let (mut merged, mut earlier_start, mut other_end) = (0, 0, 0);
        for (index, range) in derived.ranges.iter().enumerate() {
            let overlapping = legacy
                .iter()
                .enumerate()
                .filter(|(_, core)| overlaps(core, range))
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            for i in &overlapping {
                matched_legacy[*i] = true;
            }
            let text = derived.texts[index].replace('\n', " ");
            let shown = text.chars().take(100).collect::<String>();
            match overlapping.as_slice() {
                [] => {
                    new += 1;
                    if verbose {
                        println!(
                            "  NEW {} {index} [{}] {shown}",
                            file.name,
                            &derived.kinds[index..=index]
                        );
                    }
                }
                [one] if legacy[*one] == *range => same += 1,
                many => {
                    let class = match many {
                        [one] if legacy[*one].end == range.end => {
                            earlier_start += 1;
                            "EARLIER-START"
                        }
                        [_] => {
                            other_end += 1;
                            "OTHER-END"
                        }
                        _ => {
                            merged += 1;
                            "MERGED"
                        }
                    };
                    if verbose {
                        println!(
                            "  {class} {} {index} [{}] legacy {:?} {shown}",
                            file.name,
                            &derived.kinds[index..=index],
                            many
                        );
                    }
                }
            }
        }
        let mut gone = [0usize; 2];
        for (i, matched) in matched_legacy.iter().enumerate() {
            if !matched {
                let kind = usize::from(file.legacy_kinds[i] == b'E');
                gone[kind] += 1;
                if verbose {
                    let text = source[legacy[i].clone()].replace('\n', " ");
                    println!(
                        "  LEGACY-ONLY {} {i} [{}] {}",
                        file.name,
                        file.legacy_kinds[i] as char,
                        text.chars().take(100).collect::<String>()
                    );
                }
            }
        }
        let count = |kind: char| derived.kinds.chars().filter(|k| *k == kind).count();
        let legacy_s = file.legacy_kinds.iter().filter(|k| **k == b'S').count();
        let row = [
            legacy_s,
            file.legacy_kinds.len() - legacy_s,
            count('S'),
            count('E'),
            count('U'),
            count('C'),
            same,
            merged,
            earlier_start,
            other_end,
            new,
            gone[0],
            gone[1],
        ];
        for (total, value) in totals.iter_mut().zip(row) {
            *total += value;
        }
        if row[7..].iter().any(|count| *count != 0) || count('S') != derived.ranges.len() {
            println!(
                "{} | {}/{} | {}/{}/{}/{} | {same} | {merged} | {earlier_start} | {other_end} \
                 | {new} | {}/{}",
                file.name, row[0], row[1], row[2], row[3], row[4], row[5], gone[0], gone[1]
            );
        }
    }
    println!("totals {totals:?}");
}
