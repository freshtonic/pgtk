//! Finds the PostgreSQL release that the locked pg_query bundles (`PG_VERSION` in its
//! `pg_query.h`), so that the report can name it. pg_query exposes no version at run time.

use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let lock = dir.join("../Cargo.lock");
    println!("cargo:rerun-if-changed={}", lock.display());
    let text = std::fs::read_to_string(&lock).unwrap_or_default();
    let version = text
        .split("[[package]]")
        .find(|block| block.contains("name = \"pg_query\""))
        .and_then(|block| {
            block
                .lines()
                .find_map(|l| l.trim().strip_prefix("version = \""))
        })
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or("unknown")
        .to_owned();

    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo")));
    let postgres = cargo_home
        .and_then(|home| std::fs::read_dir(home.join("registry/src")).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|index| {
            index
                .path()
                .join(format!("pg_query-{version}/libpg_query/pg_query.h"))
        })
        .find_map(|header| std::fs::read_to_string(header).ok())
        .and_then(|header| {
            header.lines().find_map(|line| {
                line.strip_prefix("#define PG_VERSION \"")
                    .and_then(|rest| rest.strip_suffix('"'))
                    .map(str::to_owned)
            })
        })
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=PG_QUERY_VERSION={version}");
    println!("cargo:rustc-env=PG_QUERY_POSTGRES_VERSION={postgres}");
}
