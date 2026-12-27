//! Runs each sample of the website, and compares what it prints with the text on the website.

use std::path::Path;
use std::process::Command;

fn check(name: &str, program: &str) {
    let output = Command::new(program).output().expect("the sample starts");
    assert!(
        output.status.success(),
        "{name} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let printed = String::from_utf8(output.stdout).expect("the sample prints UTF-8");
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../site/output")
        .join(format!("{name}.txt"));
    if std::env::var_os("UPDATE_SITE_OUTPUT").is_some() {
        std::fs::write(&path, &printed).expect("write the output file");
    }
    let shown = std::fs::read_to_string(&path).expect("the website has an output file");
    assert_eq!(printed, shown, "{} is out of date", path.display());
}

macro_rules! samples {
    ($($name:ident),+ $(,)?) => {
        $(
            #[test]
            fn $name() {
                check(stringify!($name), env!(concat!("CARGO_BIN_EXE_", stringify!($name))));
            }
        )+
    };
}

samples!(
    analyze_error,
    analyze_parameters,
    analyze_versions,
    catalog_overloads,
    catalog_table,
    find_delete,
    home_answers,
    oldest_version,
    parse_error,
    proto_connect,
    psql_error,
    psql_render,
    query_types,
    tutorial,
);
