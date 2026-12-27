//! Structural checks of the pgtk GitHub Actions workflows that run the pgtk-proto checks.

use std::{fs, path::PathBuf};

/// A workflow of the repository root: GitHub Actions runs only `.github/workflows/` there.
fn workflow(name: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(".github/workflows").join(name)).unwrap()
}

/// The text of a job, from its key to the next job.
fn job<'a>(workflow: &'a str, key: &str) -> &'a str {
    let rest = workflow
        .split_once(&format!("\n  {key}:\n"))
        .unwrap_or_else(|| panic!("the workflow defines the {key} job"))
        .1;
    // The next job is the next line with a two-space indent and no more.
    let mut end = rest.len();
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.starts_with("  ") && !line.starts_with("   ") && !line.trim().starts_with('#') {
            end = offset;
            break;
        }
        offset += line.len();
    }
    &rest[..end]
}

#[test]
fn ci_fuzzes_every_target() {
    let ci = workflow("ci.yml");
    let fuzz = job(&ci, "fuzz");
    assert!(fuzz.contains("fuzz run --fuzz-dir fuzz ${{ matrix.target }}"));

    let targets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fuzz/fuzz_targets");
    for entry in fs::read_dir(targets).unwrap() {
        let path = entry.unwrap().path();
        let target = path.file_stem().unwrap().to_str().unwrap();
        assert!(
            fuzz.contains(&format!("          - {target}\n")),
            "the fuzz job does not run the fuzz target {target}"
        );
    }
}

#[test]
fn ci_tests_every_supported_postgres_version() {
    let ci = workflow("ci.yml");
    // The cargo job runs the compatibility tests against PostgreSQL 19, the default version.
    let compatibility = job(&ci, "proto-postgres");
    assert!(compatibility.contains("version: [14, 15, 16, 17, 18]"));
    assert!(compatibility.contains("PGTK_PROTO_POSTGRES_VERSION: ${{ matrix.version }}"));
    assert!(compatibility.contains("internal_tests::postgres_container"));

    // The burn-in job runs the ignored burn-in tests, which run the conformance smoke against
    // each version, the scripted conformance and the catalogue audit.
    let burn_in = job(&ci, "burn-in");
    assert!(burn_in.contains("cargo test --locked -p pgtk-proto-burn-in -- --ignored"));
}

#[test]
fn burn_in_workflow_separates_portable_evidence_from_stable_runner_enforcement() {
    let burn_in = workflow("burn-in.yml");
    assert!(burn_in.contains("schedule:"));
    assert!(burn_in.contains("workflow_dispatch:"));

    let hosted = job(&burn_in, "hosted-soak");
    assert!(hosted.contains("runs-on: ubuntu-latest"));
    assert!(hosted.contains("continue-on-error: true"));
    assert!(hosted.contains("soak --seed \"$BURN_IN_SEED\""));
    assert!(!hosted.contains("performance --profile"));

    let stable = job(&burn_in, "stable-performance");
    assert!(stable.contains("runs-on: [self-hosted, linux, pgtk-proto-stable]"));
    assert!(stable.contains("soak --seed \"$BURN_IN_SEED\""));
    assert!(stable.contains("performance --profile"));
    assert!(stable.contains("cargo run --locked -p pgtk-proto-burn-in --"));
    assert!(!stable.contains("cargo run --profile burn-in"));
    assert!(stable.contains("--stable-runner"));
    assert!(!stable.contains("continue-on-error: true"));
}
