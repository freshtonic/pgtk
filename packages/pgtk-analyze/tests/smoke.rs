//! Smoke checks against the bundled PostgreSQL 17 Catalog: no server needed.

use pgtk_analyze::{
    AnalyzeError, Analyzer, GRAMMAR_VERSION, Session, Settings, TargetVersion, TargetVersionError,
};
use pgtk_catalog::Catalog;

fn catalog() -> Catalog {
    pgtk_catalog::fixture::pg17()
}

fn describe(catalog: &Catalog, sql: &str) -> String {
    describe_for(catalog, GRAMMAR_VERSION, sql)
}

fn describe_for(catalog: &Catalog, target: TargetVersion, sql: &str) -> String {
    let settings = Settings::new(catalog, target, ["public"]).unwrap();
    let analyzer = Analyzer::new(catalog, settings);
    match analyzer.analyze_sql(sql, &[], &Session::new()) {
        Ok(analysis) => analysis
            .result
            .columns
            .iter()
            .map(|c| {
                let ty = &catalog[c.ty];
                format!("{}:{}({})", c.name, ty.name, c.typmod)
            })
            .collect::<Vec<_>>()
            .join(", "),
        Err(AnalyzeError::Diagnostic(d)) => {
            format!("ERROR {} {} @{:?}", d.sqlstate, d.message, d.position)
        }
        Err(AnalyzeError::Rejected(r)) => {
            format!("ERROR {} {} @{:?}", r.sqlstate(), r.message(), r.position())
        }
        Err(AnalyzeError::Unsupported(u)) => format!("UNSUPPORTED {}", u.what),
    }
}

#[test]
fn constants_and_operators() {
    let catalog = catalog();
    assert_eq!(describe(&catalog, "SELECT 1"), "?column?:int4(-1)");
    assert_eq!(describe(&catalog, "SELECT 1 + 1"), "?column?:int4(-1)");
    assert_eq!(describe(&catalog, "SELECT 1 + 1.5"), "?column?:numeric(-1)");
    assert_eq!(describe(&catalog, "SELECT 'a' || 'b'"), "?column?:text(-1)");
    assert_eq!(describe(&catalog, "SELECT 'abc'"), "?column?:text(-1)");
    assert_eq!(describe(&catalog, "SELECT NULL"), "?column?:text(-1)");
    assert_eq!(describe(&catalog, "SELECT -1"), "?column?:int4(-1)");
    assert_eq!(describe(&catalog, "SELECT 3000000000"), "?column?:int8(-1)");
    assert_eq!(
        describe(&catalog, "SELECT true AND false"),
        "?column?:bool(-1)"
    );
    assert_eq!(describe(&catalog, "SELECT 1 = '1'"), "?column?:bool(-1)");
}

#[test]
fn an_unknown_parameter_in_the_target_list_is_text() {
    // resolveTargetListUnknowns coerces the parameter to text, and
    // variable_coerce_param_hook gives $1 that type.
    let catalog = catalog();
    assert_eq!(describe(&catalog, "SELECT $1"), "?column?:text(-1)");
    assert_eq!(
        describe(&catalog, "SELECT $1 AS four, sin($2) AS five"),
        "four:text(-1), five:float8(-1)"
    );
}

#[test]
fn casts_and_functions() {
    let catalog = catalog();
    assert_eq!(describe(&catalog, "SELECT 1::int8"), "int8:int8(-1)");
    assert_eq!(
        describe(&catalog, "SELECT CAST('x' AS varchar(10))"),
        "varchar:varchar(14)"
    );
    assert_eq!(describe(&catalog, "SELECT int4 '1'"), "int4:int4(-1)");
    assert_eq!(describe(&catalog, "SELECT abs(-1)"), "abs:int4(-1)");
    assert_eq!(
        describe(&catalog, "SELECT length('abc')"),
        "length:int4(-1)"
    );
    assert_eq!(describe(&catalog, "SELECT now()"), "now:timestamptz(-1)");
    assert_eq!(
        describe(&catalog, "SELECT coalesce(1, 2.5)"),
        "coalesce:numeric(-1)"
    );
    assert_eq!(describe(&catalog, "SELECT nullif(1, 2)"), "nullif:int4(-1)");
}

#[test]
fn columns_and_errors() {
    let catalog = catalog();
    assert_eq!(
        describe(
            &catalog,
            "SELECT relname, relkind FROM pg_class WHERE relname = 'x'"
        ),
        "relname:name(-1), relkind:char(-1)"
    );
    assert_eq!(
        describe(&catalog, "SELECT c.oid FROM pg_class c"),
        "oid:oid(-1)"
    );
    assert_eq!(
        describe(&catalog, "SELECT nosuch FROM pg_class"),
        "ERROR 42703 column \"nosuch\" does not exist @Some(8)"
    );
    assert_eq!(
        describe(&catalog, "SELECT 1 FROM nosuch"),
        "ERROR 42P01 relation \"nosuch\" does not exist @Some(15)"
    );
    assert_eq!(
        describe(&catalog, "SELECT 1 + 'a'::text"),
        "ERROR 42883 operator does not exist: integer + text @Some(10)"
    );
    assert_eq!(
        describe(&catalog, "SELECT nosuchfunc(1)"),
        "ERROR 42883 function nosuchfunc(integer) does not exist @Some(8)"
    );
    assert_eq!(
        describe(&catalog, "SELECT 1 FROM pg_class WHERE 1"),
        "ERROR 42804 argument of WHERE must be type boolean, not type integer @Some(30)"
    );
    assert_eq!(
        describe(&catalog, "SELECT *"),
        "ERROR 42601 SELECT * with no tables specified is not valid @Some(8)"
    );
}

#[test]
fn target_newer_than_grammar_is_refused() {
    let catalog = catalog();
    let all = [
        TargetVersion::Pg14,
        TargetVersion::Pg15,
        TargetVersion::Pg16,
        TargetVersion::Pg17,
        TargetVersion::Pg18,
        TargetVersion::Pg19,
    ];
    for target in all {
        match Settings::new(&catalog, target, ["public"]) {
            Ok(settings) => {
                assert!(target.major() <= GRAMMAR_VERSION.major());
                assert_eq!(settings.target_version(), target);
            }
            Err(e) => {
                assert!(target.major() > GRAMMAR_VERSION.major());
                assert_eq!(
                    e,
                    TargetVersionError {
                        target,
                        grammar: GRAMMAR_VERSION,
                    }
                );
            }
        }
    }
}

/// A Grammar Version from 16 parses a subquery in FROM with no alias. A
/// Target Version before 16 still rejects it, as that server does.
#[cfg(feature = "since-pg16")]
#[test]
fn target_older_than_grammar_applies_its_rules() {
    let catalog = catalog();
    let sql = "SELECT * FROM (SELECT 1 AS a)";
    assert_eq!(
        describe_for(&catalog, TargetVersion::Pg16, sql),
        "a:int4(-1)"
    );
    assert_eq!(
        describe_for(&catalog, TargetVersion::Pg15, sql),
        "ERROR 42601 subquery in FROM must have an alias @Some(15)"
    );
}

/// `json '...'` reads the same on every version, and the errors that the
/// grammar of 18 gives a position have none before it (issue #213).
#[cfg(feature = "since-pg18")]
#[test]
fn older_targets_read_json_and_report_no_position() {
    let catalog = catalog();
    let sql = "SELECT json '{}'";
    let encoding = "SELECT JSON_OBJECT(RETURNING text FORMAT JSON ENCODING nosuch)";
    let error = "ERROR 22023 unrecognized JSON encoding: nosuch";
    for (target, position) in [
        (TargetVersion::Pg16, "None"),
        (TargetVersion::Pg18, "Some(56)"),
    ] {
        assert_eq!(describe_for(&catalog, target, sql), "json:json(-1)");
        assert_eq!(
            describe_for(&catalog, target, encoding),
            format!("{error} @{position}")
        );
    }
}

/// Text that an older grammar reads with other rules keeps its meaning on the
/// older Target Version (issue #213).
#[cfg(feature = "since-pg16")]
#[test]
fn older_targets_read_the_text_as_the_older_grammar_does() {
    let catalog = catalog();
    for (sql, expected) in [
        ("SELECT json_object('{a,b}')", "json_object:json(-1)"),
        ("EXPLAIN (FORMAT json) SELECT 1", "QUERY PLAN:json(-1)"),
        (
            "SELECT 1_2_3",
            "ERROR 42601 trailing junk after numeric literal at or near \"1_2_3\" @Some(8)",
        ),
        (
            "SELECT 1_0.5",
            "ERROR 42601 trailing junk after numeric literal at or near \"1_0\" @Some(8)",
        ),
        (
            "SELECT 0x1F",
            "ERROR 42601 trailing junk after numeric literal at or near \"0x1F\" @Some(8)",
        ),
    ] {
        assert_eq!(describe_for(&catalog, TargetVersion::Pg15, sql), expected);
    }
}

/// MERGE arrived in 15, so a Target Version of 14 gives the syntax error
/// that server gives, before any name is resolved.
#[cfg(feature = "since-pg15")]
#[test]
fn syntax_newer_than_target_is_rejected() {
    let catalog = catalog();
    let sql = "MERGE INTO missing USING other ON true WHEN MATCHED THEN DELETE";
    assert_eq!(
        describe_for(&catalog, TargetVersion::Pg14, sql),
        "ERROR 42601 syntax error at or near \"MERGE\" @Some(1)"
    );
    assert_eq!(
        describe_for(&catalog, TargetVersion::Pg15, sql),
        "ERROR 42P01 relation \"missing\" does not exist @Some(12)"
    );
}

/// Before 17, PostgreSQL takes no MERGE in WITH, and `merge_action()` is a
/// function that does not exist (issue #214).
#[cfg(feature = "since-pg15")]
#[test]
fn merge_in_with_and_merge_action_need_17() {
    let catalog = catalog();
    let with =
        "WITH m AS (MERGE INTO pg_am a USING pg_am b ON true WHEN MATCHED THEN DELETE) SELECT 1";
    let action = "SELECT merge_action()";
    assert_eq!(
        describe_for(&catalog, TargetVersion::Pg15, with),
        "ERROR 0A000 MERGE not supported in WITH query @Some(6)"
    );
    assert_eq!(
        describe_for(&catalog, TargetVersion::Pg15, action),
        "ERROR 42883 function merge_action() does not exist @Some(8)"
    );
    if GRAMMAR_VERSION >= TargetVersion::Pg17 {
        assert_eq!(
            describe_for(&catalog, TargetVersion::Pg17, with),
            "?column?:int4(-1)"
        );
        assert_eq!(
            describe_for(&catalog, TargetVersion::Pg17, action),
            "ERROR 42601 MERGE_ACTION() can only be used in the RETURNING list of a MERGE command @Some(8)"
        );
    }
}

/// Every constant is a valid DEFAULT of a SQL/JSON query function (issue #214).
#[cfg(feature = "since-pg17")]
#[test]
fn a_json_default_is_any_constant() {
    let catalog = catalog();
    for (ty, value, column) in [
        ("bit(3)", "b'10101'", "json_value:bit(3)"),
        ("bit(8)", "x'1F'", "json_value:bit(8)"),
        ("text", "e'a\\n'", "json_value:text(-1)"),
        ("text", "$$a$$", "json_value:text(-1)"),
        ("text", "U&'a'", "json_value:text(-1)"),
    ] {
        let sql = format!(
            "SELECT JSON_VALUE(jsonb '{{}}', '$.a' RETURNING {ty} DEFAULT {value} ON EMPTY)"
        );
        assert_eq!(describe(&catalog, &sql), column, "{sql}");
    }
}
