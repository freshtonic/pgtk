//! The report: `report.md`, `index.html`, the two SVG charts and `data.json`.
//!
//! The Markdown and the HTML render one list of [`Block`]s, so the two say the same thing.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::Serialize;

use crate::machine::RunMeta;
use crate::stats::{Summary, mib_per_s};
use crate::{
    Engine, Group, KnownDifference, ProbeInfo, ProbedWorkload, Set, SqlparserOutcome, Timing,
    shorten,
};

/// The two views of the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// Each engine on the full corpus; sqlparser on its accepted subset, marked partial.
    FullCorpus,
    /// Each engine on the statements that every engine accepts.
    HeadToHead,
}

/// One engine's row of a view.
#[derive(Serialize)]
pub struct Row {
    pub engine: &'static str,
    pub label: String,
    /// The statements that this row times.
    pub statements: usize,
    /// The statements of the full corpus.
    pub corpus_statements: usize,
    pub bytes: u64,
    /// Timed on fewer statements than the view's other rows.
    pub partial: bool,
    /// Over the timed rounds: the time of one pass over every corpus file, in nanoseconds.
    pub time_ns: Summary,
    pub throughput_mib_s: f64,
    /// This row's median time over pgtk-sql's on the same statements, when they are the same.
    pub relative_to_pgtk_sql: Option<f64>,
    pub rounds_ns: Vec<u64>,
    #[serde(skip)]
    pub colour: &'static str,
}

impl Row {
    pub fn coverage(&self) -> f64 {
        if self.corpus_statements == 0 {
            0.0
        } else {
            self.statements as f64 / self.corpus_statements as f64
        }
    }

    fn coverage_text(&self) -> String {
        if self.statements == self.corpus_statements {
            "100%".to_owned()
        } else {
            format!(
                "{} ({} of {})",
                percent(self.coverage()),
                thousands(self.statements),
                thousands(self.corpus_statements)
            )
        }
    }
}

/// One workload's counts and per-engine medians, for the per-workload tables and `data.json`.
#[derive(Serialize)]
pub struct WorkloadRow {
    pub name: String,
    pub stress: bool,
    pub items: usize,
    pub full: usize,
    pub full_bytes: u64,
    pub shared: usize,
    pub shared_bytes: u64,
    pub sqlparser_rejected: usize,
    pub sqlparser_panicked: usize,
    /// Median nanoseconds per engine on the full set (sqlparser: on the shared set).
    pub median_ns: BTreeMap<&'static str, f64>,
}

/// The counts over the regression corpus.
#[derive(Serialize)]
pub struct Counts {
    pub frozen_items: usize,
    pub postgres_rejected: usize,
    pub full: usize,
    pub full_bytes: u64,
    pub shared: usize,
    pub shared_bytes: u64,
    pub sqlparser_accepted: usize,
    pub sqlparser_rejected: usize,
    pub sqlparser_panicked: usize,
    /// Statements that sqlparser accepts and PostgreSQL rejects.
    pub sqlparser_over_accepted: usize,
}

pub struct Report<'a> {
    meta: &'a RunMeta,
    info: &'a ProbeInfo,
    counts: Counts,
    full: Vec<Row>,
    head_to_head: Vec<Row>,
    workloads: Vec<WorkloadRow>,
    known: &'a [KnownDifference],
}

const BLUE: &str = "#2563eb";
const GREEN: &str = "#059669";
const PINK: &str = "#db2777";
const CYAN: &str = "#0891b2";
const AMBER: &str = "#d97706";

fn colour(engine: Engine) -> &'static str {
    match engine {
        Engine::PgtkSql => BLUE,
        Engine::Postgres => GREEN,
        Engine::PgQueryParse => PINK,
        Engine::PgQueryRaw => CYAN,
        Engine::Sqlparser => AMBER,
    }
}

fn percent(share: f64) -> String {
    let p = share * 100.0;
    if p > 99.95 && p < 100.0 {
        "99.9%".to_owned()
    } else {
        format!("{p:.1}%")
    }
}

fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn ms(nanos: f64) -> String {
    format!("{:.2} ms", nanos / 1e6)
}

impl<'a> Report<'a> {
    pub fn label(&self, engine: Engine) -> String {
        match engine {
            Engine::PgtkSql => "pgtk-sql".to_owned(),
            Engine::Postgres => format!("PostgreSQL {}", self.meta.postgres_release),
            Engine::PgQueryParse => "pg_query.rs".to_owned(),
            Engine::PgQueryRaw => "pg_query.rs (raw parse)".to_owned(),
            Engine::Sqlparser => "sqlparser-rs".to_owned(),
        }
    }

    fn what(&self, engine: Engine) -> String {
        match engine {
            Engine::PgtkSql => "`Statement::parse`: lex, parse, the arena AST".to_owned(),
            Engine::Postgres => {
                "`raw_parser()` of the pinned release, through pgtk-oracle (no tree comes back)"
                    .to_owned()
            }
            Engine::PgQueryParse => {
                "`pg_query::parse`: the raw parser, the protobuf encoding in C and the decoding \
                 into Rust structs"
                    .to_owned()
            }
            Engine::PgQueryRaw => {
                "`pg_query::split_with_parser`: the raw parser alone, no tree comes back".to_owned()
            }
            Engine::Sqlparser => "`Parser::parse_sql` with `PostgreSqlDialect`".to_owned(),
        }
    }

    pub fn build(
        meta: &'a RunMeta,
        info: &'a ProbeInfo,
        workloads: &[ProbedWorkload],
        timings: &[Timing],
        known: &'a [KnownDifference],
    ) -> Self {
        let corpus: Vec<usize> = workloads
            .iter()
            .enumerate()
            .filter(|(_, w)| w.group == Group::Corpus)
            .map(|(i, _)| i)
            .collect();

        let mut counts = Counts {
            frozen_items: 0,
            postgres_rejected: 0,
            full: 0,
            full_bytes: 0,
            shared: 0,
            shared_bytes: 0,
            sqlparser_accepted: 0,
            sqlparser_rejected: 0,
            sqlparser_panicked: 0,
            sqlparser_over_accepted: 0,
        };
        for &i in &corpus {
            for item in &workloads[i].items {
                counts.frozen_items += 1;
                if !item.postgres {
                    counts.postgres_rejected += 1;
                    counts.sqlparser_over_accepted +=
                        usize::from(item.sqlparser == SqlparserOutcome::Accepted);
                    continue;
                }
                counts.full += 1;
                counts.full_bytes += item.source.len() as u64;
                match item.sqlparser {
                    SqlparserOutcome::Accepted => {
                        counts.sqlparser_accepted += 1;
                        counts.shared += 1;
                        counts.shared_bytes += item.source.len() as u64;
                    }
                    SqlparserOutcome::Rejected => counts.sqlparser_rejected += 1,
                    SqlparserOutcome::Panicked => counts.sqlparser_panicked += 1,
                }
            }
        }

        let timing = |engine: Engine, set: Set| -> &Timing {
            timings
                .iter()
                .find(|t| t.engine == engine && t.set == set)
                .unwrap_or_else(|| panic!("no timing of {engine:?} on {set:?}"))
        };
        // One pass over the corpus files, per round.
        let corpus_rounds = |t: &Timing| -> Vec<u64> {
            t.rounds
                .iter()
                .map(|round| corpus.iter().map(|&i| round[i]).sum())
                .collect()
        };

        let mut report = Report {
            meta,
            info,
            counts,
            full: Vec::new(),
            head_to_head: Vec::new(),
            workloads: Vec::new(),
            known,
        };

        for view in [View::FullCorpus, View::HeadToHead] {
            let mut rows: Vec<Row> = Engine::ALL
                .iter()
                .map(|&engine| {
                    let set = match view {
                        View::FullCorpus if engine.full_coverage() => Set::Full,
                        _ => Set::Shared,
                    };
                    let (statements, bytes) = match set {
                        Set::Full => (report.counts.full, report.counts.full_bytes),
                        Set::Shared => (report.counts.shared, report.counts.shared_bytes),
                    };
                    let rounds_ns = corpus_rounds(timing(engine, set));
                    let time_ns = Summary::of(&rounds_ns);
                    Row {
                        engine: engine.id(),
                        label: report.label(engine),
                        statements,
                        corpus_statements: report.counts.full,
                        bytes,
                        partial: view == View::FullCorpus && set == Set::Shared,
                        throughput_mib_s: mib_per_s(bytes, time_ns.median),
                        time_ns,
                        relative_to_pgtk_sql: None,
                        rounds_ns,
                        colour: colour(engine),
                    }
                })
                .collect();
            let base = rows[0].time_ns.median;
            for row in &mut rows {
                if !row.partial && base > 0.0 {
                    row.relative_to_pgtk_sql = Some(row.time_ns.median / base);
                }
            }
            match view {
                View::FullCorpus => report.full = rows,
                View::HeadToHead => report.head_to_head = rows,
            }
        }

        for (i, w) in workloads.iter().enumerate() {
            let mut median_ns = BTreeMap::new();
            for engine in Engine::ALL {
                let set = if engine.full_coverage() {
                    Set::Full
                } else {
                    Set::Shared
                };
                let values: Vec<u64> = timing(engine, set).rounds.iter().map(|r| r[i]).collect();
                median_ns.insert(engine.id(), Summary::of(&values).median);
            }
            report.workloads.push(WorkloadRow {
                name: w.name.clone(),
                stress: w.group == Group::Stress,
                items: w.items.len(),
                full: w.full().count(),
                full_bytes: w.full().map(|i| i.source.len() as u64).sum(),
                shared: w.shared().count(),
                shared_bytes: w.shared().map(|i| i.source.len() as u64).sum(),
                sqlparser_rejected: w
                    .full()
                    .filter(|i| i.sqlparser == SqlparserOutcome::Rejected)
                    .count(),
                sqlparser_panicked: w
                    .full()
                    .filter(|i| i.sqlparser == SqlparserOutcome::Panicked)
                    .count(),
                median_ns,
            });
        }
        report
    }

    fn rows(&self, view: View) -> &[Row] {
        match view {
            View::FullCorpus => &self.full,
            View::HeadToHead => &self.head_to_head,
        }
    }

    fn title(&self) -> String {
        match &self.meta.release {
            Some(release) => format!("Parser benchmark: {release}"),
            None => format!("Parser benchmark: commit {}", self.meta.commit_short),
        }
    }

    // --- The content ---

    fn blocks(&self) -> Vec<Block> {
        let m = self.meta;
        let c = &self.counts;
        let mut b = Vec::new();
        b.push(Block::Heading(1, self.title()));

        let mut facts = vec![
            format!(
                "**Run:** {}, {} timed rounds after one warm-up round",
                m.timestamp, m.rounds
            ),
            format!(
                "**Commit:** [`{}`](https://github.com/freshtonic/pgtk/commit/{})",
                m.commit_short, m.commit
            ),
            format!("**Machine:** {}, {} cores, {}", m.cpu, m.cores, m.os),
        ];
        if let Some(runner) = &m.runner {
            let run = m
                .run_url
                .as_ref()
                .map(|url| format!(" ([run]({url}))"))
                .unwrap_or_default();
            facts.push(format!("**Runner:** {runner}{run}"));
        }
        facts.push(format!("**Rust:** `{}`", m.rustc));
        facts.push(format!(
            "**Versions:** pgtk-sql {} (target version pg18), PostgreSQL {} (pgtk-oracle), \
             pg_query {} (libpg_query of PostgreSQL {}), sqlparser {}",
            m.pgtk_sql_version,
            m.postgres_release,
            self.info.pg_query_version,
            self.info.pg_query_postgres_version,
            m.sqlparser_version,
        ));
        facts.push(format!(
            "**Corpus:** the frozen PostgreSQL 17.9 regression corpus (`src/test/regress/sql`), \
             one statement per call: {} items, of which PostgreSQL accepts **{}** ({:.2} MiB). \
             This is the full corpus.",
            thousands(c.frozen_items),
            thousands(c.full),
            c.full_bytes as f64 / (1024.0 * 1024.0),
        ));
        b.push(Block::List(facts));

        b.push(Block::Para(
            "Shared runners are noisy. Compare the engines of this run with each other, not the \
             absolute numbers of two runs. Each round is one pass over every corpus file with \
             every engine, in an order that rotates from round to round; a row gives the median \
             round and the spread of the rounds."
                .to_owned(),
        ));

        // Full corpus.
        let partial = self.full.iter().find(|r| r.partial);
        b.push(Block::Heading(2, "Full corpus".to_owned()));
        b.push(Block::Para(format!(
            "pgtk-sql, PostgreSQL and pg_query parse **all {} statements** that \
             PostgreSQL accepts. Before it times anything, the bench checks that they accept \
             exactly the same statements as PostgreSQL. sqlparser accepts only a part of the \
             corpus, so its row is timed on its own accepted subset and does not compare with \
             the others: the chart hatches its bar, and its relative time is left out.",
            thousands(c.full)
        )));
        b.push(self.table(View::FullCorpus));
        b.push(Block::Image(
            "full-corpus.svg".to_owned(),
            "Throughput on the full corpus".to_owned(),
        ));

        // Head to head.
        b.push(Block::Heading(2, "Head to head".to_owned()));
        b.push(Block::Para(format!(
            "All engines on the statements that every engine accepts, sqlparser among them: \
             {} of {} statements ({}). This is the like-for-like comparison with sqlparser.",
            thousands(c.shared),
            thousands(c.full),
            percent(c.shared as f64 / c.full.max(1) as f64)
        )));
        b.push(self.table(View::HeadToHead));
        b.push(Block::Image(
            "head-to-head.svg".to_owned(),
            "Throughput on the shared subset".to_owned(),
        ));

        // Where sqlparser fails.
        b.push(Block::Heading(2, "Where sqlparser fails".to_owned()));
        b.push(Block::Para(format!(
            "Of the {} statements of the full corpus, sqlparser accepts {} ({}), rejects {} and \
             panics on {}. It also accepts {} statements that PostgreSQL rejects. The corpus \
             files where it rejects or panics on a statement:",
            thousands(c.full),
            thousands(c.sqlparser_accepted),
            partial.map_or_else(|| "100%".to_owned(), |r| percent(r.coverage())),
            thousands(c.sqlparser_rejected),
            thousands(c.sqlparser_panicked),
            thousands(c.sqlparser_over_accepted),
        )));
        let mut failing: Vec<&WorkloadRow> = self
            .workloads
            .iter()
            .filter(|w| !w.stress && w.sqlparser_rejected + w.sqlparser_panicked > 0)
            .collect();
        failing.sort_by_key(|w| {
            (
                std::cmp::Reverse(w.sqlparser_rejected + w.sqlparser_panicked),
                w.name.clone(),
            )
        });
        b.push(Block::Details(
            format!("{} corpus files", failing.len()),
            vec![Block::Table(Table {
                head: [
                    "Corpus file",
                    "Statements",
                    "Rejected",
                    "Panicked",
                    "sqlparser coverage",
                ]
                .map(str::to_owned)
                .to_vec(),
                numeric: vec![false, true, true, true, true],
                rows: failing
                    .iter()
                    .map(|w| {
                        vec![
                            format!("`{}`", w.name.trim_start_matches("corpus/")),
                            thousands(w.full),
                            thousands(w.sqlparser_rejected),
                            thousands(w.sqlparser_panicked),
                            percent(w.shared as f64 / w.full.max(1) as f64),
                        ]
                    })
                    .collect(),
            })],
        ));

        if !self.known.is_empty() {
            b.push(Block::Heading(
                2,
                "Known differences from PostgreSQL".to_owned(),
            ));
            b.push(Block::Para(
                "Statements of the corpus that an engine accepts and PostgreSQL rejects. They are \
                 outside the full corpus, so no timing includes them. The bench stops on any \
                 other difference (`packages/pgtk-sql-bench/known-differences.tsv`)."
                    .to_owned(),
            ));
            b.push(Block::Table(Table {
                head: ["Statement", "Engines", "Why", "Source"]
                    .map(str::to_owned)
                    .to_vec(),
                numeric: vec![false; 4],
                rows: self
                    .known
                    .iter()
                    .map(|k| {
                        vec![
                            format!("`{}` #{}", k.workload, k.index),
                            k.engines.replace(',', ", "),
                            k.reason.clone(),
                            format!("`{}`", shorten(&k.source).replace('`', "'")),
                        ]
                    })
                    .collect(),
            }));
        }

        // Per workload.
        b.push(Block::Heading(2, "Per corpus file".to_owned()));
        b.push(Block::Para(
            "The median time of one pass over each file. sqlparser's column covers its accepted \
             subset of the file only."
                .to_owned(),
        ));
        b.push(Block::Details(
            format!(
                "{} corpus files",
                self.workloads.iter().filter(|w| !w.stress).count()
            ),
            vec![Block::Table(self.workload_table(false))],
        ));
        b.push(Block::Heading(2, "Stress fixtures".to_owned()));
        b.push(Block::Para(
            "One generated statement each (`packages/pgtk-sql/fixtures/stress`), outside the \
             corpus totals above. A blank time means that the engine does not accept the \
             statement."
                .to_owned(),
        ));
        b.push(Block::Table(self.workload_table(true)));

        // Method.
        b.push(Block::Heading(2, "What each row times".to_owned()));
        b.push(Block::List(
            Engine::ALL
                .iter()
                .map(|&e| format!("**{}**: {}", self.label(e), self.what(e)))
                .collect(),
        ));
        b.push(Block::Para(
            "Each call parses one statement from a `&str` and drops its result. pgtk-sql's time \
             includes its lexer. The PostgreSQL and pg_query rows include the copy into a C \
             string. pg_query runs in a process of its own, because libpg_query and pgtk-oracle \
             compile the same PostgreSQL C symbols; its rounds run after the in-process engines' \
             rounds. The pg_query.rs row is what a user of `pg_query::parse` pays: most of its \
             time is the protobuf encoding and decoding, which the raw-parse row leaves out. \
             `data.json` holds every round."
                .to_owned(),
        ));
        b.push(Block::Para(
            "Made by `packages/pgtk-sql-bench` ([README](https://github.com/freshtonic/pgtk/tree/main/packages/pgtk-sql-bench)).".to_owned(),
        ));
        b
    }

    fn table(&self, view: View) -> Block {
        let rows = self.rows(view);
        Block::Table(Table {
            head: [
                "Engine",
                "Coverage",
                "Median time",
                "Spread (p25–p75)",
                "Min–max",
                "Throughput",
                "Time vs pgtk-sql",
            ]
            .map(str::to_owned)
            .to_vec(),
            numeric: vec![false, true, true, true, true, true, true],
            rows: rows
                .iter()
                .map(|r| {
                    vec![
                        if r.partial {
                            format!("{} (partial)", r.label)
                        } else {
                            r.label.clone()
                        },
                        r.coverage_text(),
                        ms(r.time_ns.median),
                        format!(
                            "{:.2}–{:.2} ms (±{:.1}%)",
                            r.time_ns.p25 / 1e6,
                            r.time_ns.p75 / 1e6,
                            r.time_ns.relative_iqr() * 50.0
                        ),
                        format!("{:.2}–{:.2} ms", r.time_ns.min / 1e6, r.time_ns.max / 1e6),
                        format!("{:.1} MiB/s", r.throughput_mib_s),
                        r.relative_to_pgtk_sql
                            .map_or_else(|| "n/a (own subset)".to_owned(), |x| format!("{x:.2}×")),
                    ]
                })
                .collect(),
        })
    }

    fn workload_table(&self, stress: bool) -> Table {
        let engines = Engine::ALL;
        let mut head = vec!["Workload".to_owned(), "Stmts".to_owned(), "KiB".to_owned()];
        head.extend(engines.iter().map(|&e| self.label(e)));
        head.push("sqlparser coverage".to_owned());
        let mut numeric = vec![false];
        numeric.resize(head.len(), true);
        let rows = self
            .workloads
            .iter()
            .filter(|w| w.stress == stress)
            .map(|w| {
                let mut row = vec![
                    format!("`{}`", w.name),
                    thousands(w.full),
                    format!("{:.1}", w.full_bytes as f64 / 1024.0),
                ];
                for engine in engines {
                    let timed = if engine.full_coverage() {
                        w.full
                    } else {
                        w.shared
                    };
                    row.push(if timed == 0 {
                        String::new()
                    } else {
                        format!("{:.3} ms", w.median_ns[engine.id()] / 1e6)
                    });
                }
                row.push(if w.full == 0 {
                    String::new()
                } else {
                    percent(w.shared as f64 / w.full as f64)
                });
                row
            })
            .collect();
        Table {
            head,
            numeric,
            rows,
        }
    }

    // --- Renderers ---

    pub fn markdown(&self) -> String {
        let mut md = String::new();
        for block in self.blocks() {
            block.markdown(&mut md);
        }
        md
    }

    pub fn html(&self) -> String {
        let mut body = String::new();
        for block in self.blocks() {
            block.html(&mut body, self);
        }
        format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <title>{title}</title>\n<style>{CSS}</style>\n</head>\n<body>\n\
             <nav><a href=\"/pgtk/\">pgtk</a> <a href=\"/pgtk/benchmarks/\">All benchmarks</a></nav>\n<main>\n{body}</main>\n\
             </body>\n</html>\n",
            title = escape(&self.title()),
        )
    }

    pub fn data_json(&self) -> String {
        #[derive(Serialize)]
        struct Data<'r> {
            schema_version: u32,
            timestamp: &'r str,
            commit: &'r str,
            release: Option<&'r str>,
            rounds: usize,
            machine: Machine<'r>,
            versions: Versions<'r>,
            counts: &'r Counts,
            full_corpus: &'r [Row],
            head_to_head: &'r [Row],
            workloads: &'r [WorkloadRow],
            known_differences: Vec<Known<'r>>,
        }
        #[derive(Serialize)]
        struct Known<'r> {
            workload: &'r str,
            index: usize,
            engines: &'r str,
            reason: &'r str,
            source: &'r str,
        }
        #[derive(Serialize)]
        struct Machine<'r> {
            cpu: &'r str,
            cores: usize,
            os: &'r str,
            runner: Option<&'r str>,
            run_url: Option<&'r str>,
            rustc: &'r str,
        }
        #[derive(Serialize)]
        struct Versions<'r> {
            pgtk_sql: &'r str,
            postgres: &'r str,
            pg_query: &'r str,
            pg_query_postgres: &'r str,
            sqlparser: &'r str,
        }
        let m = self.meta;
        let data = Data {
            schema_version: 1,
            timestamp: &m.timestamp,
            commit: &m.commit,
            release: m.release.as_deref(),
            rounds: m.rounds,
            machine: Machine {
                cpu: &m.cpu,
                cores: m.cores,
                os: &m.os,
                runner: m.runner.as_deref(),
                run_url: m.run_url.as_deref(),
                rustc: &m.rustc,
            },
            versions: Versions {
                pgtk_sql: &m.pgtk_sql_version,
                postgres: &m.postgres_release,
                pg_query: &self.info.pg_query_version,
                pg_query_postgres: &self.info.pg_query_postgres_version,
                sqlparser: &m.sqlparser_version,
            },
            counts: &self.counts,
            full_corpus: &self.full,
            head_to_head: &self.head_to_head,
            workloads: &self.workloads,
            known_differences: self
                .known
                .iter()
                .map(|k| Known {
                    workload: &k.workload,
                    index: k.index,
                    engines: &k.engines,
                    reason: &k.reason,
                    source: &k.source,
                })
                .collect(),
        };
        let mut json = serde_json::to_string_pretty(&data).expect("serialize data.json");
        json.push('\n');
        json
    }

    /// A short summary for the terminal.
    pub fn summary_text(&self) -> String {
        let mut s = String::new();
        for (name, view) in [
            ("full corpus", View::FullCorpus),
            ("head to head", View::HeadToHead),
        ] {
            let _ = writeln!(s, "{name}:");
            for r in self.rows(view) {
                let _ = writeln!(
                    s,
                    "  {:<26} {:>8.1} MiB/s  {:>10}  coverage {}",
                    r.label,
                    r.throughput_mib_s,
                    ms(r.time_ns.median),
                    r.coverage_text()
                );
            }
        }
        s
    }

    /// A horizontal bar chart of the throughput of each row of a view, as a standalone SVG.
    /// A partial row's bar is hatched and lighter, and says its coverage.
    pub fn chart(&self, view: View) -> String {
        let rows = self.rows(view);
        let (title, subtitle) = match view {
            View::FullCorpus => (
                "Throughput on the full corpus (higher is better)".to_owned(),
                format!(
                    "{} statements that PostgreSQL {} accepts, one per call",
                    thousands(self.counts.full),
                    self.meta.postgres_release
                ),
            ),
            View::HeadToHead => (
                "Throughput head to head (higher is better)".to_owned(),
                format!(
                    "{} statements that every engine accepts: {} of the corpus",
                    thousands(self.counts.shared),
                    percent(self.counts.shared as f64 / self.counts.full.max(1) as f64)
                ),
            ),
        };

        let label_w = 190.0_f64;
        let plot_w = 400.0;
        let value_w = 210.0;
        let width = label_w + plot_w + value_w + 20.0;
        let row_h = 34.0;
        let top = 62.0;
        let plot_h = row_h * rows.len() as f64;
        let height = top + plot_h + 78.0;
        let x0 = label_w + 10.0;

        // The axis covers the whisker ends too: throughput at the p25 time.
        let max = rows
            .iter()
            .map(|r| mib_per_s(r.bytes, r.time_ns.p25))
            .fold(0.0_f64, f64::max);
        let step = nice_step(max / 4.0);
        let ceiling = (max / step).ceil().max(1.0) * step;
        let x = |v: f64| x0 + v / ceiling * plot_w;

        let ink = "#111827";
        let muted = "#4b5563";
        let grid = "#e5e7eb";
        let mut s = String::new();
        let _ = writeln!(
            s,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\" \
             viewBox=\"0 0 {width:.0} {height:.0}\" font-family=\"-apple-system,Segoe UI,Helvetica,Arial,sans-serif\" \
             role=\"img\" aria-label=\"{}\">",
            escape(&title)
        );
        let _ = writeln!(s, "<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>");
        let _ = writeln!(s, "<defs>");
        for r in rows.iter().filter(|r| r.partial) {
            let _ = writeln!(s, "{}", hatch(&format!("hatch-{}", r.engine), r.colour));
        }
        let _ = writeln!(s, "{}", hatch("hatch-legend", muted));
        let _ = writeln!(s, "</defs>");
        let _ = writeln!(
            s,
            "<text x=\"10\" y=\"24\" font-size=\"15\" font-weight=\"600\" fill=\"{ink}\">{}</text>",
            escape(&title)
        );
        let _ = writeln!(
            s,
            "<text x=\"10\" y=\"44\" font-size=\"12\" fill=\"{muted}\">{}</text>",
            escape(&subtitle)
        );

        // Grid and axis.
        let mut tick = 0.0;
        while tick <= ceiling + step / 2.0 {
            let gx = x(tick);
            let _ = writeln!(
                s,
                "<line x1=\"{gx:.1}\" y1=\"{top:.1}\" x2=\"{gx:.1}\" y2=\"{:.1}\" stroke=\"{grid}\"/>\
                 <text x=\"{gx:.1}\" y=\"{:.1}\" font-size=\"11\" fill=\"{muted}\" text-anchor=\"middle\">{}</text>",
                top + plot_h,
                top + plot_h + 15.0,
                format_tick(tick, step)
            );
            tick += step;
        }
        let _ = writeln!(
            s,
            "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"11\" fill=\"{muted}\" text-anchor=\"middle\">MiB/s</text>",
            x0 + plot_w / 2.0,
            top + plot_h + 31.0
        );

        for (i, r) in rows.iter().enumerate() {
            let cy = top + row_h * i as f64 + row_h / 2.0;
            let bar_h = 20.0;
            let by = cy - bar_h / 2.0;
            let value = r.throughput_mib_s;
            let bw = (x(value) - x0).max(1.0);
            let _ = writeln!(
                s,
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12\" fill=\"{ink}\" text-anchor=\"end\">{}</text>",
                label_w,
                cy + 4.0,
                escape(&r.label)
            );
            if r.partial {
                let _ = writeln!(
                    s,
                    "<rect x=\"{x0:.1}\" y=\"{by:.1}\" width=\"{bw:.1}\" height=\"{bar_h}\" \
                     fill=\"url(#hatch-{})\" stroke=\"{}\" stroke-width=\"1.5\" stroke-dasharray=\"4 2\"/>",
                    r.engine, r.colour
                );
            } else {
                let _ = writeln!(
                    s,
                    "<rect x=\"{x0:.1}\" y=\"{by:.1}\" width=\"{bw:.1}\" height=\"{bar_h}\" fill=\"{}\"/>",
                    r.colour
                );
            }
            // The whisker: the throughput at the p75 and the p25 round times.
            let lo = x(mib_per_s(r.bytes, r.time_ns.p75));
            let hi = x(mib_per_s(r.bytes, r.time_ns.p25));
            let _ = writeln!(
                s,
                "<path d=\"M{lo:.1} {cy:.1}H{hi:.1}M{lo:.1} {:.1}V{:.1}M{hi:.1} {:.1}V{:.1}\" stroke=\"{ink}\" stroke-width=\"1.2\" fill=\"none\"/>",
                cy - 4.0,
                cy + 4.0,
                cy - 4.0,
                cy + 4.0
            );
            let mut text = format!("{value:.1} MiB/s");
            if r.partial {
                text.push_str(&format!(" · {} of corpus", percent(r.coverage())));
            }
            let _ = writeln!(
                s,
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"12\" fill=\"{ink}\"{}>{}</text>",
                hi.max(x0 + bw) + 6.0,
                cy + 4.0,
                if r.partial {
                    " font-style=\"italic\""
                } else {
                    ""
                },
                escape(&text)
            );
        }

        // Legend.
        let ly = top + plot_h + 52.0;
        match view {
            View::FullCorpus => {
                let _ = writeln!(
                    s,
                    "<rect x=\"10\" y=\"{:.1}\" width=\"14\" height=\"12\" fill=\"{muted}\"/>\
                     <text x=\"30\" y=\"{:.1}\" font-size=\"12\" fill=\"{ink}\">Full corpus (100%)</text>\
                     <rect x=\"170\" y=\"{:.1}\" width=\"14\" height=\"12\" fill=\"url(#hatch-legend)\" stroke=\"{muted}\" stroke-dasharray=\"4 2\"/>\
                     <text x=\"190\" y=\"{:.1}\" font-size=\"12\" fill=\"{ink}\">Partial coverage: timed on its own accepted subset only, not comparable</text>",
                    ly - 10.0,
                    ly,
                    ly - 10.0,
                    ly
                );
            }
            View::HeadToHead => {
                let _ = writeln!(
                    s,
                    "<text x=\"10\" y=\"{ly:.1}\" font-size=\"12\" fill=\"{ink}\">Every bar covers the same statements.</text>"
                );
            }
        }
        let _ = writeln!(
            s,
            "<text x=\"10\" y=\"{:.1}\" font-size=\"11\" fill=\"{muted}\">Whiskers: the p25–p75 spread of {} rounds. Commit {}.</text>",
            ly + 18.0,
            self.meta.rounds,
            escape(&self.meta.commit_short)
        );
        s.push_str("</svg>\n");
        s
    }
}

fn hatch(id: &str, colour: &str) -> String {
    format!(
        "<pattern id=\"{id}\" patternUnits=\"userSpaceOnUse\" width=\"6\" height=\"6\" \
         patternTransform=\"rotate(45)\"><rect width=\"6\" height=\"6\" fill=\"{colour}\" \
         fill-opacity=\"0.18\"/><line x1=\"0\" y1=\"0\" x2=\"0\" y2=\"6\" stroke=\"{colour}\" \
         stroke-width=\"2.5\"/></pattern>"
    )
}

/// A tick step of 1, 2 or 5 times a power of ten, at least `raw`.
fn nice_step(raw: f64) -> f64 {
    if raw <= 0.0 {
        return 1.0;
    }
    let power = 10f64.powf(raw.log10().floor());
    for m in [1.0, 2.0, 5.0, 10.0] {
        if m * power >= raw {
            return m * power;
        }
    }
    10.0 * power
}

fn format_tick(value: f64, step: f64) -> String {
    if step >= 1.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

// --- Blocks ---

struct Table {
    head: Vec<String>,
    numeric: Vec<bool>,
    rows: Vec<Vec<String>>,
}

enum Block {
    Heading(u8, String),
    /// Text with `code`, **bold** and [links](url).
    Para(String),
    List(Vec<String>),
    Table(Table),
    /// An SVG chart of the run directory: its file name and its alternative text.
    Image(String, String),
    /// A collapsed section: its summary and its content.
    Details(String, Vec<Block>),
}

impl Block {
    fn markdown(&self, md: &mut String) {
        match self {
            Block::Heading(level, text) => {
                let _ = writeln!(md, "{} {text}\n", "#".repeat(usize::from(*level)));
            }
            Block::Para(text) => {
                let _ = writeln!(md, "{text}\n");
            }
            Block::List(items) => {
                for item in items {
                    let _ = writeln!(md, "- {item}");
                }
                md.push('\n');
            }
            Block::Table(t) => {
                let _ = writeln!(md, "| {} |", t.head.join(" | "));
                let align: Vec<&str> = t
                    .numeric
                    .iter()
                    .map(|&n| if n { "--:" } else { "---" })
                    .collect();
                let _ = writeln!(md, "|{}|", align.join("|"));
                for row in &t.rows {
                    let _ = writeln!(md, "| {} |", row.join(" | "));
                }
                md.push('\n');
            }
            Block::Image(file, alt) => {
                let _ = writeln!(md, "![{alt}]({file})\n");
            }
            Block::Details(summary, blocks) => {
                let _ = writeln!(md, "<details>\n<summary>{summary}</summary>\n");
                for block in blocks {
                    block.markdown(md);
                }
                let _ = writeln!(md, "</details>\n");
            }
        }
    }

    fn html(&self, out: &mut String, report: &Report<'_>) {
        match self {
            Block::Heading(level, text) => {
                let _ = writeln!(out, "<h{level}>{}</h{level}>", inline(text));
            }
            Block::Para(text) => {
                let _ = writeln!(out, "<p>{}</p>", inline(text));
            }
            Block::List(items) => {
                out.push_str("<ul>\n");
                for item in items {
                    let _ = writeln!(out, "<li>{}</li>", inline(item));
                }
                out.push_str("</ul>\n");
            }
            Block::Table(t) => {
                out.push_str("<div class=\"scroll\"><table>\n<thead><tr>");
                for (cell, &n) in t.head.iter().zip(&t.numeric) {
                    let _ = write!(
                        out,
                        "<th{}>{}</th>",
                        if n { " class=\"n\"" } else { "" },
                        inline(cell)
                    );
                }
                out.push_str("</tr></thead>\n<tbody>\n");
                for row in &t.rows {
                    out.push_str("<tr>");
                    for (cell, &n) in row.iter().zip(&t.numeric) {
                        let _ = write!(
                            out,
                            "<td{}>{}</td>",
                            if n { " class=\"n\"" } else { "" },
                            inline(cell)
                        );
                    }
                    out.push_str("</tr>\n");
                }
                out.push_str("</tbody></table></div>\n");
            }
            Block::Image(file, _) => {
                // Inline the chart, so the page is one file that works offline too.
                let view = if file.starts_with("full") {
                    View::FullCorpus
                } else {
                    View::HeadToHead
                };
                let _ = writeln!(
                    out,
                    "<figure class=\"chart\">{}</figure>",
                    report.chart(view)
                );
            }
            Block::Details(summary, blocks) => {
                let _ = writeln!(out, "<details><summary>{}</summary>", inline(summary));
                for block in blocks {
                    block.html(out, report);
                }
                out.push_str("</details>\n");
            }
        }
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The inline Markdown of the report as HTML: `code`, **bold** and [text](url).
fn inline(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            let _ = write!(out, "<code>{}</code>", escape(&after[..end]));
            rest = &after[end + 1..];
            continue;
        }
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
        {
            let _ = write!(out, "<strong>{}</strong>", inline(&after[..end]));
            rest = &after[end + 2..];
            continue;
        }
        if let Some(after) = rest.strip_prefix('[')
            && let Some(close) = after.find("](")
            && let Some(end) = after[close + 2..].find(')')
        {
            let url = &after[close + 2..close + 2 + end];
            let _ = write!(
                out,
                "<a href=\"{}\">{}</a>",
                escape(url),
                inline(&after[..close])
            );
            rest = &after[close + 3 + end..];
            continue;
        }
        let c = rest.chars().next().expect("non-empty");
        out.push_str(&escape(&c.to_string()));
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The colours and fonts of the website (site/style.css). The charts have a white background, so the
/// page has no dark theme.
const CSS: &str = "
@import url('https://fonts.googleapis.com/css2?family=Source+Sans+3:wght@400;600&family=Source+Serif+4:opsz,wght@8..60,600&display=swap');
:root { color-scheme: light; --ink: #1d1417; --muted: #5a4d51; --line: #d6cccf; --bg: #ffffff; --soft: #f3f0f1; --link: #9b1030; }
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--ink); font: 16px/1.55 'Source Sans 3', system-ui, sans-serif; }
nav { background: #f3f0f1; padding: 14px 16px; }
nav a { color: var(--ink); margin-right: 20px; }
nav a:first-child { font: 600 22px 'Source Serif 4', Georgia, serif; text-decoration: none; }
h1, h2 { font-family: 'Source Serif 4', Georgia, serif; font-weight: 600; }
main { max-width: 1040px; margin: 0 auto; padding: 24px 16px 64px; }
h1 { font-size: 26px; margin: 8px 0 16px; }
h2 { font-size: 20px; margin: 36px 0 10px; border-bottom: 1px solid var(--line); padding-bottom: 6px; }
a { color: var(--link); }
code { font: 13px/1.4 ui-monospace, SFMono-Regular, Menlo, monospace; background: var(--soft); padding: 1px 4px; border-radius: 4px; }
ul { padding-left: 20px; }
.scroll { overflow-x: auto; margin: 12px 0; }
table { border-collapse: collapse; font-size: 13px; min-width: 100%; }
th, td { border-bottom: 1px solid var(--line); padding: 6px 10px; text-align: left; white-space: nowrap; }
th { background: var(--soft); font-weight: 600; }
td.n, th.n { text-align: right; font-variant-numeric: tabular-nums; }
figure.chart { margin: 16px 0; overflow-x: auto; }
figure.chart svg { max-width: 100%; height: auto; border: 1px solid var(--line); border-radius: 6px; }
details { margin: 12px 0; }
summary { cursor: pointer; color: var(--muted); }
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_markdown() {
        assert_eq!(
            inline("a `x<y` **b** [c](https://e/f) &"),
            "a <code>x&lt;y</code> <strong>b</strong> <a href=\"https://e/f\">c</a> &amp;"
        );
    }

    #[test]
    fn thousands_separators() {
        assert_eq!(thousands(43490), "43,490");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }

    #[test]
    fn nice_steps() {
        assert_eq!(nice_step(7.0), 10.0);
        assert_eq!(nice_step(12.0), 20.0);
        assert_eq!(nice_step(0.3), 0.5);
    }
}
