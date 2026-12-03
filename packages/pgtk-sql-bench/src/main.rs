//! The parser benchmark of issue #69.
//!
//! It times five parsers on the frozen PostgreSQL regression corpus that the differential suite of
//! pgtk-sql pins (`tests/support/baseline.rs`, `FrozenStatements::pinned()`), one statement per
//! call, and on the generated stress fixtures of pgtk-sql:
//!
//! - **pgtk-sql**: the nested AST, `Statement::parse_without_spans`.
//! - **pgtk-sql flat AST**: `Statement::parse_flat_without_spans`.
//! - **PostgreSQL**: the raw parser of the pinned release, through `pgtk-oracle`.
//! - **pg_query.rs**: `pg_query::parse`, and `pg_query::split_with_parser` for the raw parse
//!   alone. These run in the `pg-query-timer` process (see its crate docs for why).
//! - **sqlparser-rs**: `PostgreSqlDialect`.
//!
//! The **full corpus** is each statement that PostgreSQL accepts. pgtk-sql, its flat AST and
//! pg_query must accept exactly that set: the bench checks each statement first and stops with a
//! list if any engine disagrees. sqlparser accepts a part of it; the bench counts what it accepts,
//! rejects and panics on, and times it on the statements that it accepts only.
//!
//! Each measurement is a round: one pass over every workload, with each engine and statement set,
//! in an order that rotates from round to round. One untimed round warms up; the report gives the
//! median of the timed rounds and their spread.
//!
//! Run it with `scripts/run` (see README.md): it builds both binaries and writes `report.md`,
//! `index.html`, two SVG charts and `data.json` to one directory.

#[allow(dead_code, unused_imports)]
#[path = "../../pgtk-sql/tests/support/mod.rs"]
mod support;

mod machine;
mod protocol;
mod report;
mod stats;

use std::collections::BTreeMap;
use std::hint::black_box;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use pgtk_sql::ast::Statement;
use sqlparser::dialect::PostgreSqlDialect;
use sqlparser::parser::Parser as SqlParser;
use support::baseline::FrozenStatements;
use support::diff_check::lex_statement_source;

use protocol::{ProbeAnswer, Request, TimeAnswer, Workload};

// --- The engines ---

/// Each timed entry. The order is the order of the rows of the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Engine {
    PgtkSql,
    PgtkSqlFlat,
    Postgres,
    PgQueryParse,
    PgQueryRaw,
    Sqlparser,
}

impl Engine {
    pub const ALL: [Engine; 6] = [
        Engine::PgtkSql,
        Engine::PgtkSqlFlat,
        Engine::Postgres,
        Engine::PgQueryParse,
        Engine::PgQueryRaw,
        Engine::Sqlparser,
    ];

    /// A stable identifier for `data.json`.
    pub fn id(self) -> &'static str {
        match self {
            Engine::PgtkSql => "pgtk-sql",
            Engine::PgtkSqlFlat => "pgtk-sql-flat",
            Engine::Postgres => "postgres",
            Engine::PgQueryParse => "pg_query-parse",
            Engine::PgQueryRaw => "pg_query-raw",
            Engine::Sqlparser => "sqlparser",
        }
    }

    /// Whether the engine must accept exactly the statements that PostgreSQL accepts.
    pub fn full_coverage(self) -> bool {
        self != Engine::Sqlparser
    }
}

/// pgtk-sql's nested AST: the generated lex pass, the differential suite's exclusion of the
/// document terminator, then the parser. Lexing and dropping the tree count in the time.
fn parse_pgtk_sql(sql: &str) -> bool {
    let lexed = lex_statement_source(sql);
    if lexed.errors().next().is_some() {
        return false;
    }
    let mut input = lexed.input();
    match Statement::parse_without_spans(&mut input) {
        Ok(parsed) => {
            black_box(&parsed);
            input.is_eof()
        }
        Err(_) => false,
    }
}

/// pgtk-sql's flat AST: the same lex pass and automaton, with the flat reduce actions.
fn parse_pgtk_sql_flat(sql: &str) -> bool {
    let lexed = lex_statement_source(sql);
    if lexed.errors().next().is_some() {
        return false;
    }
    let mut input = lexed.input();
    match Statement::parse_flat_without_spans(&mut input) {
        Ok(flat) => {
            black_box(&flat);
            input.is_eof()
        }
        Err(_) => false,
    }
}

/// PostgreSQL's raw parser through the pgtk-oracle bridge, which allocates a `CString` and takes a
/// global mutex on each call. A NUL byte cannot reach the C parser, so it is a rejection.
fn parse_postgres(sql: &str) -> bool {
    !sql.as_bytes().contains(&0) && pgtk_oracle::parse_ok(sql)
}

fn parse_sqlparser(sql: &str) -> bool {
    SqlParser::parse_sql(&PostgreSqlDialect {}, sql).is_ok()
}

/// What sqlparser did with one statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SqlparserOutcome {
    Accepted,
    Rejected,
    Panicked,
}

fn probe_sqlparser(sql: &str) -> SqlparserOutcome {
    match catch_unwind(AssertUnwindSafe(|| parse_sqlparser(sql))) {
        Ok(true) => SqlparserOutcome::Accepted,
        Ok(false) => SqlparserOutcome::Rejected,
        Err(_) => SqlparserOutcome::Panicked,
    }
}

// --- The corpus ---

/// Whether a workload is a file of the regression corpus or a stress fixture. The headline views
/// cover the corpus; the stress fixtures are reported one by one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Corpus,
    Stress,
}

/// One statement and the answer of each engine.
pub struct Item {
    pub source: String,
    pub pgtk_sql: bool,
    pub pgtk_sql_flat: bool,
    pub postgres: bool,
    pub pg_query_parse: bool,
    pub pg_query_raw: bool,
    pub sqlparser: SqlparserOutcome,
}

/// One workload after the probe.
pub struct ProbedWorkload {
    pub name: String,
    pub group: Group,
    pub items: Vec<Item>,
}

impl ProbedWorkload {
    /// The full corpus of this workload: the statements that PostgreSQL accepts.
    pub fn full(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|item| item.postgres)
    }

    /// The statements that every engine accepts, sqlparser among them.
    pub fn shared(&self) -> impl Iterator<Item = &Item> {
        self.full()
            .filter(|item| item.sqlparser == SqlparserOutcome::Accepted)
    }
}

/// The stress fixtures of pgtk-sql's `parse` bench, each one statement (`src/bin/gen_stress.rs`).
const STRESS_FIXTURES: &[&str] = &[
    "insert_values_100",
    "insert_values_1000",
    "insert_values_10000",
    "bool_chain_10",
    "bool_chain_100",
    "bool_chain_1000",
    "select_list_100",
    "select_list_1000",
    "select_list_10000",
    "nested_subquery_5",
    "nested_subquery_10",
    "nested_subquery_15",
    "in_list_100",
    "in_list_1000",
    "in_list_10000",
    "lexical_mix_1000",
];

fn pgtk_sql_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../pgtk-sql")
}

/// Every workload with every item of it, before any engine looks at it.
fn load_workloads() -> Vec<(String, Group, Vec<String>)> {
    let mut workloads = Vec::new();
    let frozen = FrozenStatements::pinned();
    for name in frozen.file_names() {
        let text = frozen.file(name).source();
        let statements = frozen
            .file(name)
            .statements(&text)
            .unwrap_or_else(|error| panic!("{name}: cannot load frozen statements: {error}"));
        let stem = name.strip_suffix(".sql").unwrap_or(name);
        workloads.push((
            format!("corpus/{stem}"),
            Group::Corpus,
            statements.into_iter().map(str::to_owned).collect(),
        ));
    }
    let stress = pgtk_sql_dir().join("fixtures/stress");
    for stem in STRESS_FIXTURES {
        let path = stress.join(format!("{stem}.sql"));
        let sql = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        workloads.push((format!("stress/{stem}"), Group::Stress, vec![sql]));
    }
    workloads
}

// --- The pg_query process ---

struct Timer {
    path: PathBuf,
    scratch: PathBuf,
}

impl Timer {
    fn ask<T: serde::de::DeserializeOwned>(&self, request: &Request) -> T {
        let file = self.scratch.join("pg-query-request.json");
        std::fs::write(
            &file,
            serde_json::to_vec(request).expect("serialize request"),
        )
        .unwrap_or_else(|e| panic!("write {}: {e}", file.display()));
        let output = Command::new(&self.path)
            .arg(&file)
            .output()
            .unwrap_or_else(|e| panic!("run {}: {e}", self.path.display()));
        let _ = std::fs::remove_file(&file);
        assert!(
            output.status.success(),
            "{} failed ({}):\n{}",
            self.path.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).expect("parse the answer of pg-query-timer")
    }
}

// --- The probe ---

/// What the probe found, beside the workloads.
pub struct ProbeInfo {
    pub pg_query_version: String,
    pub pg_query_postgres_version: String,
}

fn probe(
    workloads: Vec<(String, Group, Vec<String>)>,
    timer: &Timer,
) -> (Vec<ProbedWorkload>, ProbeInfo) {
    let answer: ProbeAnswer = timer.ask(&Request::Probe {
        workloads: workloads
            .iter()
            .map(|(name, _, statements)| Workload {
                name: name.clone(),
                statements: statements.clone(),
            })
            .collect(),
    });
    assert_eq!(answer.workloads.len(), workloads.len());

    // sqlparser can panic. Keep the default hook's messages out of the output while it runs.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let probed: Vec<ProbedWorkload> = workloads
        .into_iter()
        .zip(answer.workloads)
        .map(|((name, group, statements), pg_query)| {
            assert_eq!(statements.len(), pg_query.len());
            let items = statements
                .into_iter()
                .zip(pg_query)
                .map(|(source, pg_query)| Item {
                    pgtk_sql: parse_pgtk_sql(&source),
                    pgtk_sql_flat: parse_pgtk_sql_flat(&source),
                    postgres: parse_postgres(&source),
                    pg_query_parse: pg_query.parse,
                    pg_query_raw: pg_query.raw,
                    sqlparser: probe_sqlparser(&source),
                    source,
                })
                .collect();
            ProbedWorkload { name, group, items }
        })
        .collect();
    std::panic::set_hook(hook);

    let info = ProbeInfo {
        pg_query_version: answer.pg_query_version,
        pg_query_postgres_version: answer.postgres_version,
    };
    (probed, info)
}

/// A difference from PostgreSQL that `known-differences.tsv` pins: an engine accepts a statement
/// that PostgreSQL rejects. The statement is outside the full corpus, so it changes no timed set;
/// the report lists it.
pub struct KnownDifference {
    pub workload: String,
    pub index: usize,
    pub engines: String,
    pub reason: String,
    pub source: String,
}

/// The pinned differences: `workload<TAB>index<TAB>engines<TAB>reason` per line.
const KNOWN_DIFFERENCES: &str = include_str!("../known-differences.tsv");

/// Check that the engines that must cover the full corpus accept exactly what PostgreSQL accepts,
/// apart from the pinned differences. Stop with a list otherwise, or when a pinned difference no
/// longer occurs: a timing over different sets would not compare.
fn check_parity(workloads: &[ProbedWorkload]) -> Vec<KnownDifference> {
    let mut pinned: BTreeMap<(String, usize), (String, String)> = KNOWN_DIFFERENCES
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            assert_eq!(fields.len(), 4, "known-differences.tsv: bad line {line:?}");
            let index = fields[1]
                .parse()
                .unwrap_or_else(|e| panic!("known-differences.tsv: bad index in {line:?}: {e}"));
            (
                (fields[0].to_owned(), index),
                (fields[2].to_owned(), fields[3].to_owned()),
            )
        })
        .collect();

    let mut known = Vec::new();
    let mut lines = Vec::new();
    for workload in workloads {
        for (index, item) in workload.items.iter().enumerate() {
            let answers = [
                ("pgtk-sql", item.pgtk_sql),
                ("pgtk-sql-flat", item.pgtk_sql_flat),
                ("pg_query::parse", item.pg_query_parse),
                ("pg_query::split_with_parser", item.pg_query_raw),
            ];
            let wrong: Vec<&str> = answers
                .iter()
                .filter(|(_, accepted)| *accepted != item.postgres)
                .map(|(engine, _)| *engine)
                .collect();
            let key = (workload.name.clone(), index);
            if wrong.is_empty() {
                if pinned.remove(&key).is_some() {
                    lines.push(format!(
                        "  {}#{index}: pinned in known-differences.tsv, but every engine now \
                         agrees with PostgreSQL; remove the line",
                        workload.name
                    ));
                }
                continue;
            }
            let engines = wrong.join(",");
            if let Some((pinned_engines, reason)) = pinned.remove(&key)
                && pinned_engines == engines
                && !item.postgres
            {
                known.push(KnownDifference {
                    workload: workload.name.clone(),
                    index,
                    engines,
                    reason,
                    source: item.source.clone(),
                });
                continue;
            }
            lines.push(format!(
                "  {}#{index}: PostgreSQL {}, {engines} {} — {:?}",
                workload.name,
                if item.postgres { "accepts" } else { "rejects" },
                if item.postgres { "reject" } else { "accept" },
                shorten(&item.source),
            ));
        }
    }
    for ((workload, index), _) in pinned {
        lines.push(format!(
            "  {workload}#{index}: pinned in known-differences.tsv, but there is no such statement"
        ));
    }
    if !lines.is_empty() {
        eprintln!(
            "the engines that must cover the full corpus disagree with PostgreSQL on {} \
             statement(s), so the bench cannot time them on one set. A difference where \
             PostgreSQL rejects the statement can be pinned in known-differences.tsv with its \
             reason:\n{}",
            lines.len(),
            lines.join("\n")
        );
        std::process::exit(1);
    }
    known
}

/// One line of a statement, cut at 160 characters.
pub fn shorten(source: &str) -> String {
    let source: String = source.split_whitespace().collect::<Vec<_>>().join(" ");
    if source.chars().count() > 160 {
        format!("{}…", source.chars().take(160).collect::<String>())
    } else {
        source
    }
}

// --- Timing ---

/// Which statements of a workload a timing covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Set {
    /// The statements that PostgreSQL accepts.
    Full,
    /// The statements that every engine accepts, sqlparser among them.
    Shared,
}

/// The timings of one engine on one set: `rounds[round][workload]` in nanoseconds.
pub struct Timing {
    pub engine: Engine,
    pub set: Set,
    pub rounds: Vec<Vec<u64>>,
}

/// A parse entry: does the engine accept the statement?
type Parse = fn(&str) -> bool;

fn pass(statements: &[&str], parse: Parse) -> u64 {
    let start = Instant::now();
    for sql in statements {
        black_box(parse(black_box(sql)));
    }
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn time_engines(workloads: &[ProbedWorkload], rounds: usize, timer: &Timer) -> Vec<Timing> {
    let full: Vec<Vec<&str>> = workloads
        .iter()
        .map(|w| w.full().map(|i| i.source.as_str()).collect())
        .collect();
    let shared: Vec<Vec<&str>> = workloads
        .iter()
        .map(|w| w.shared().map(|i| i.source.as_str()).collect())
        .collect();

    // sqlparser is timed on the statements that it accepts only, which is the shared set.
    let plan: [(Engine, Set, Parse); 7] = [
        (Engine::PgtkSql, Set::Full, parse_pgtk_sql),
        (Engine::PgtkSqlFlat, Set::Full, parse_pgtk_sql_flat),
        (Engine::Postgres, Set::Full, parse_postgres),
        (Engine::PgtkSql, Set::Shared, parse_pgtk_sql),
        (Engine::PgtkSqlFlat, Set::Shared, parse_pgtk_sql_flat),
        (Engine::Postgres, Set::Shared, parse_postgres),
        (Engine::Sqlparser, Set::Shared, parse_sqlparser),
    ];
    let mut timings: Vec<Timing> = plan
        .iter()
        .map(|&(engine, set, _)| Timing {
            engine,
            set,
            rounds: Vec::with_capacity(rounds),
        })
        .collect();

    for round in 0..=rounds {
        let started = Instant::now();
        for step in 0..plan.len() {
            // Rotate the order, so that no engine always runs first or after the same one.
            let slot = (step + round) % plan.len();
            let (_, set, parse) = plan[slot];
            let statements = match set {
                Set::Full => &full,
                Set::Shared => &shared,
            };
            let times: Vec<u64> = statements.iter().map(|s| pass(s, parse)).collect();
            if round > 0 {
                timings[slot].rounds.push(times);
            }
        }
        eprintln!(
            "  round {round}/{rounds}{} in {:.1} s",
            if round == 0 { " (warm-up)" } else { "" },
            started.elapsed().as_secs_f64()
        );
    }

    // pg_query, in its own process, on the same two sets.
    for set in [Set::Full, Set::Shared] {
        let statements = match set {
            Set::Full => &full,
            Set::Shared => &shared,
        };
        eprintln!("  pg_query, {set:?} set: {rounds} rounds");
        let answer: TimeAnswer = timer.ask(&Request::Time {
            rounds,
            workloads: workloads
                .iter()
                .zip(statements)
                .map(|(w, s)| Workload {
                    name: w.name.clone(),
                    statements: s.iter().map(|sql| (*sql).to_owned()).collect(),
                })
                .collect(),
        });
        timings.push(Timing {
            engine: Engine::PgQueryParse,
            set,
            rounds: answer.parse,
        });
        timings.push(Timing {
            engine: Engine::PgQueryRaw,
            set,
            rounds: answer.raw,
        });
    }
    timings
}

// --- The command line ---

struct Options {
    rounds: usize,
    out: Option<PathBuf>,
    timer: Option<PathBuf>,
    release: Option<String>,
}

fn options() -> Options {
    let mut options = Options {
        rounds: std::env::var("PGTK_BENCH_ROUNDS")
            .ok()
            .map(|s| {
                s.parse()
                    .unwrap_or_else(|e| panic!("PGTK_BENCH_ROUNDS={s:?}: {e}"))
            })
            .unwrap_or(31),
        out: None,
        timer: None,
        release: std::env::var("PGTK_BENCH_RELEASE")
            .ok()
            .filter(|s| !s.is_empty()),
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .unwrap_or_else(|| panic!("{name} needs a value"))
        };
        match arg.as_str() {
            "--rounds" => {
                let v = value("--rounds");
                options.rounds = v.parse().unwrap_or_else(|e| panic!("--rounds {v:?}: {e}"));
            }
            "--out" => options.out = Some(PathBuf::from(value("--out"))),
            "--timer" => options.timer = Some(PathBuf::from(value("--timer"))),
            "--release" => options.release = Some(value("--release")),
            "-h" | "--help" => {
                println!(
                    "usage: pgtk-sql-bench [--rounds N] [--out DIR] [--timer PATH] [--release TAG]\n\
                     \n\
                     --rounds N      timed rounds (default 31, or PGTK_BENCH_ROUNDS)\n\
                     --out DIR       the report directory (default target/reports/<time>-<commit>)\n\
                     --timer PATH    the pg-query-timer binary (default: beside this binary)\n\
                     --release TAG   the release that the report is for (or PGTK_BENCH_RELEASE)"
                );
                std::process::exit(0);
            }
            other => panic!("unknown argument {other:?} (try --help)"),
        }
    }
    assert!(options.rounds >= 1, "--rounds must be at least 1");
    options
}

fn main() {
    let options = options();
    let meta = machine::RunMeta::collect(options.release.clone(), options.rounds);
    let out = options.out.clone().unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/reports")
            .join(format!("{}-{}", meta.timestamp_slug, meta.commit_short))
    });
    std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("create {}: {e}", out.display()));
    let timer = Timer {
        path: options.timer.clone().unwrap_or_else(|| {
            std::env::current_exe()
                .expect("current_exe")
                .with_file_name(format!("pg-query-timer{}", std::env::consts::EXE_SUFFIX))
        }),
        scratch: out.clone(),
    };

    eprintln!("loading the corpus...");
    let workloads = load_workloads();
    eprintln!("probing {} workloads with every engine...", workloads.len());
    let (workloads, info) = probe(workloads, &timer);
    let known = check_parity(&workloads);

    eprintln!("timing: {} rounds after one warm-up round", options.rounds);
    let timings = time_engines(&workloads, options.rounds, &timer);

    let report = report::Report::build(&meta, &info, &workloads, &timings, &known);
    let write = |name: &str, content: &str| {
        let path = out.join(name);
        std::fs::write(&path, content).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
    };
    write("report.md", &report.markdown());
    write("full-corpus.svg", &report.chart(report::View::FullCorpus));
    write("head-to-head.svg", &report.chart(report::View::HeadToHead));
    write("index.html", &report.html());
    write("data.json", &report.data_json());

    println!("{}", report.summary_text());
    println!("report written to {}", out.display());
}
