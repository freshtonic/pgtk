#![doc = include_str!("../README.md")]

mod diagram;
mod docs;
mod names;
mod railroad;
mod version;

use std::path::PathBuf;
use std::process::ExitCode;

use version::Version;

const USAGE: &str = "\
usage: cargo xtask railroad --pg<N> --out <directory>

  --pg14 ... --pg19    The PostgreSQL version: the version feature of pgtk-sql. Give exactly one.
  --out <directory>    Where to write the pages.";

fn main() -> ExitCode {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    match run(&arguments) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[String]) -> Result<String, String> {
    let (version, out) = parse(arguments).map_err(|error| format!("{error}\n\n{USAGE}"))?;
    let pages = railroad::write(version, &out)?;
    Ok(format!(
        "wrote {pages} pages for {version}: {}",
        out.join("index.html").display()
    ))
}

/// Reads the version and the output directory of the `railroad` task.
fn parse(arguments: &[String]) -> Result<(Version, PathBuf), String> {
    let mut arguments = arguments.iter();
    match arguments.next().map(String::as_str) {
        Some("railroad") => {}
        Some(other) => return Err(format!("there is no task `{other}`")),
        None => return Err("name a task".to_owned()),
    }
    let mut version = None;
    let mut out = None;
    while let Some(argument) = arguments.next() {
        if argument == "--out" {
            let directory = arguments.next().ok_or("--out needs a directory")?;
            if out.replace(PathBuf::from(directory)).is_some() {
                return Err("give --out one time".to_owned());
            }
        } else if let Some(named) = argument.strip_prefix("--").and_then(Version::from_feature) {
            if version.replace(named).is_some() {
                return Err("give exactly one PostgreSQL version".to_owned());
            }
        } else {
            return Err(format!("unknown argument `{argument}`"));
        }
    }
    Ok((
        version.ok_or("give the PostgreSQL version, for example --pg18")?,
        out.ok_or("give the output directory with --out")?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> Result<(Version, PathBuf), String> {
        parse(&line.split(' ').map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn the_version_is_a_feature_name_of_pgtk_sql() {
        let (version, out) = parsed("railroad --pg17 --out pages").expect("complete arguments");
        assert_eq!(version.feature(), "pg17");
        assert_eq!(out, PathBuf::from("pages"));
    }

    #[test]
    fn exactly_one_version_and_one_directory_are_required() {
        for line in [
            "railroad --out pages",
            "railroad --pg17 --pg18 --out pages",
            "railroad --pg13 --out pages",
            "railroad --pg17",
            "railroad --pg17 --out",
            "other --pg17 --out pages",
        ] {
            assert!(parsed(line).is_err(), "{line}");
        }
    }
}
