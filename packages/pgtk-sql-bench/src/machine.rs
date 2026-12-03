//! What a report records about its run: when, which commit, which machine and which versions.
//! Shared runners are noisy, so a report compares the engines of one run with each other only.

use std::path::Path;
use std::process::Command;

pub struct RunMeta {
    /// ISO 8601, UTC.
    pub timestamp: String,
    /// The timestamp with `:` replaced, for a directory name.
    pub timestamp_slug: String,
    pub commit: String,
    pub commit_short: String,
    /// The release tag that the run is for, such as `pgtk-sql-v0.4.0`.
    pub release: Option<String>,
    pub rounds: usize,
    pub cpu: String,
    pub cores: usize,
    pub os: String,
    /// The GitHub Actions runner, when the run is on one.
    pub runner: Option<String>,
    /// The URL of the GitHub Actions run, when the run is on one.
    pub run_url: Option<String>,
    pub rustc: String,
    pub pgtk_sql_version: String,
    pub sqlparser_version: String,
    /// The PostgreSQL release that pgtk-oracle links, such as `18.6`.
    pub postgres_release: String,
}

fn stdout(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.is_empty())
}

/// The release that `pgtk-oracle/pins.tsv` pins for pg18, as `18.6` from `REL_18_6`.
fn postgres_release() -> String {
    let pins = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pgtk-oracle/pins.tsv");
    std::fs::read_to_string(pins)
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let mut fields = line.split('\t');
                (fields.next() == Some("pg18"))
                    .then(|| fields.next())
                    .flatten()
                    .map(|reference| reference.trim_start_matches("REL_").replace('_', "."))
            })
        })
        .unwrap_or_else(|| "18".to_owned())
}

impl RunMeta {
    pub fn collect(release: Option<String>, rounds: usize) -> Self {
        let timestamp =
            stdout("date", &["-u", "+%Y-%m-%dT%H:%M:%SZ"]).unwrap_or_else(|| "unknown".to_owned());
        let commit = env("GITHUB_SHA")
            .or_else(|| stdout("git", &["rev-parse", "HEAD"]))
            .unwrap_or_else(|| "unknown".to_owned());
        let cpu = std::fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|text| {
                text.lines()
                    .find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split_once(':'))
                    .map(|(_, model)| model.trim().to_owned())
            })
            .or_else(|| stdout("sysctl", &["-n", "machdep.cpu.brand_string"]))
            .unwrap_or_else(|| "unknown".to_owned());
        let os = std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|text| {
                text.lines().find_map(|l| {
                    l.strip_prefix("PRETTY_NAME=")
                        .map(|v| v.trim_matches('"').to_owned())
                })
            })
            .unwrap_or_else(|| std::env::consts::OS.to_owned());
        let runner = env("RUNNER_NAME").map(|name| {
            let image = match (env("ImageOS"), env("ImageVersion")) {
                (Some(os), Some(version)) => format!(", image {os} {version}"),
                _ => String::new(),
            };
            format!(
                "GitHub Actions runner {name} ({}/{}{image})",
                env("RUNNER_OS").unwrap_or_default(),
                env("RUNNER_ARCH").unwrap_or_default()
            )
        });
        let run_url = match (
            env("GITHUB_SERVER_URL"),
            env("GITHUB_REPOSITORY"),
            env("GITHUB_RUN_ID"),
        ) {
            (Some(server), Some(repo), Some(id)) => {
                Some(format!("{server}/{repo}/actions/runs/{id}"))
            }
            _ => None,
        };
        RunMeta {
            timestamp_slug: timestamp.replace(':', "-"),
            timestamp,
            commit_short: commit.chars().take(8).collect(),
            commit,
            release,
            rounds,
            cpu,
            cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
            os,
            runner,
            run_url,
            rustc: env!("BENCH_RUSTC_VERSION").to_owned(),
            pgtk_sql_version: env!("BENCH_PGTK_SQL_VERSION").to_owned(),
            sqlparser_version: env!("BENCH_SQLPARSER_VERSION").to_owned(),
            postgres_release: postgres_release(),
        }
    }
}
