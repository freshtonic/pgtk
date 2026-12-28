//! Smoke checks against the bundled PostgreSQL 17 Catalog: no server needed.

use pgtk_analyze::{
    AnalyzeError, Analyzer, GRAMMAR_VERSION, Literal, LiteralError, LiteralValidator,
    LiteralVerdict, Session, Settings, TargetVersion, TargetVersionError,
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

/// A Literal Validator sees each literal that gets a type, and its error is
/// the error of the Statement (issue #218).
#[test]
fn a_literal_validator_can_reject_a_literal() {
    struct Record(std::sync::Mutex<Vec<String>>);
    impl LiteralValidator for Record {
        fn check(&self, literal: &Literal<'_>) -> LiteralVerdict {
            self.0.lock().unwrap().push(format!(
                "{}:{}({}) @{:?}",
                literal.text, literal.catalog[literal.ty].name, literal.typmod, literal.offset
            ));
            if literal.text == "wrong" {
                return LiteralVerdict::Rejected(LiteralError::new("22P02", "no"));
            }
            LiteralVerdict::NotChecked
        }
    }

    let catalog = catalog();
    for (sql, checked, expected) in [
        ("SELECT 'a''b'::name", "a'b:name(-1) @Some(7)", "ok"),
        ("SELECT E'\\x41'::text", "A:text(-1) @Some(7)", "ok"),
        // Only `interval` gets the typmod with the text.
        ("SELECT 'a'::varchar(3)", "a:varchar(-1) @Some(7)", "ok"),
        (
            "SELECT 'a'::interval day",
            "a:interval(589823) @Some(7)",
            "ok",
        ),
        // A domain reads the text as its base type.
        (
            "SELECT 'a'::information_schema.cardinal_number",
            "a:int4(-1) @Some(7)",
            "ok",
        ),
        (
            "SELECT 1 + 'wrong'",
            "wrong:int4(-1) @Some(11)",
            "22P02 no @Some(12)",
        ),
        // The elements of an IN list get their common type, not the one of
        // the operator.
        (
            "SELECT 1::regclass IN ('a', 'a')",
            "a:regclass(-1) @Some(23)|a:regclass(-1) @Some(28)",
            "ok",
        ),
        ("SELECT 1 UNION SELECT 'a'", "a:int4(-1) @Some(22)", "ok"),
        (
            "INSERT INTO pg_am (oid) SELECT 'a'",
            "a:oid(-1) @Some(31)",
            "ok",
        ),
        // The answer of 19 for a query without rows.
        #[cfg(feature = "since-pg19")]
        (
            "SELECT JSON_ARRAY(SELECT 1 RETURNING varchar(1))",
            "[]:varchar(5) @None",
            "ok",
        ),
        // The analysis stops at the first error.
        (
            "SELECT 'wrong'::int, 'b'::int",
            "wrong:int4(-1) @Some(7)",
            "22P02 no @Some(8)",
        ),
    ] {
        let seen = Record(std::sync::Mutex::new(Vec::new()));
        let settings = Settings::new(&catalog, GRAMMAR_VERSION, ["public"]).unwrap();
        let analyzer = Analyzer::new(&catalog, settings).with_literal_validator(&seen);
        let answer = match analyzer.analyze_sql(sql, &[], &Session::new()) {
            Ok(_) => "ok".to_owned(),
            Err(AnalyzeError::Diagnostic(d)) => {
                format!("{} {} @{:?}", d.sqlstate, d.message, d.position)
            }
            Err(other) => panic!("{sql}: {other}"),
        };
        assert_eq!(answer, expected, "{sql}");
        let mut seen = seen.0.into_inner().unwrap();
        seen.dedup();
        assert_eq!(seen.join("|"), checked, "{sql}");
    }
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

/// The errors of constraint attributes have another text and no position in an
/// older version.
#[cfg(feature = "since-pg18")]
#[test]
fn older_targets_report_a_constraint_attribute_as_the_older_grammar_does() {
    let catalog = catalog();
    let messages = [
        (
            "ALTER TABLE t ALTER CONSTRAINT c NOT VALID",
            "FOREIGN KEY constraints cannot be marked NOT VALID",
        ),
        (
            "ALTER TABLE t ALTER CONSTRAINT c NO INHERIT",
            "FOREIGN KEY constraints cannot be marked NO INHERIT",
        ),
        (
            "CREATE CONSTRAINT TRIGGER g AFTER INSERT ON t NOT VALID FOR EACH ROW EXECUTE FUNCTION f()",
            "TRIGGER constraints cannot be marked NOT VALID",
        ),
    ];
    for (sql, message) in messages {
        assert_eq!(
            describe_for(&catalog, TargetVersion::Pg17, sql),
            format!("ERROR 0A000 {message} @None")
        );
    }
}

/// ON CONFLICT parses the index element of CREATE INDEX, and
/// `resolve_unique_index_expr` refuses its order.
#[test]
fn on_conflict_refuses_the_order_of_an_index_element() {
    let catalog = catalog();
    for (element, message) in [
        ("lanname ASC", "ASC/DESC"),
        ("lanname NULLS LAST", "NULLS FIRST/LAST"),
    ] {
        let sql = format!(
            "INSERT INTO information_schema.sql_parts SELECT ON CONFLICT ({element}) DO NOTHING"
        );
        let found = describe_for(&catalog, TargetVersion::Pg14, &sql);
        assert!(
            found.contains(&format!("{message} is not allowed in ON CONFLICT clause")),
            "{found}"
        );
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

/// The scanner takes any character in a bit string, and PostgreSQL checks the
/// digits when it reads the constant (issue #215).
#[test]
fn a_bit_string_has_digits_only() {
    let catalog = catalog();
    for (sql, answer) in [
        ("SELECT b'01'", "?column?:bit(-1)"),
        ("SELECT X'1fA'", "?column?:bit(-1)"),
        ("SELECT b''", "?column?:bit(-1)"),
        ("SELECT b'0' -- it's 2\n'1'", "?column?:bit(-1)"),
        (
            "SELECT b' 0'",
            "ERROR 22P02 \" \" is not a valid binary digit @Some(8)",
        ),
        (
            "SELECT b'0'\n'2'",
            "ERROR 22P02 \"2\" is not a valid binary digit @Some(8)",
        ),
        (
            "SELECT x'0é'",
            "ERROR 22P02 \"é\" is not a valid hexadecimal digit @Some(8)",
        ),
    ] {
        assert_eq!(describe(&catalog, sql), answer, "{sql}");
    }
}

/// `CASE` and `COALESCE` take no set-returning function among their
/// arguments (issue #215).
#[test]
fn set_returning_functions_in_case_and_coalesce() {
    let catalog = catalog();
    for (sql, answer) in [
        (
            "SELECT CASE WHEN true THEN generate_series(1, 3) END",
            "ERROR 0A000 set-returning functions are not allowed in CASE @Some(28)",
        ),
        (
            "SELECT COALESCE(1, generate_series(1, 3))",
            "ERROR 0A000 set-returning functions are not allowed in COALESCE @Some(20)",
        ),
        (
            "SELECT GREATEST(1, generate_series(1, 3))",
            "greatest:int4(-1)",
        ),
        (
            "SELECT generate_series(1, 3), CASE WHEN true THEN 1 END",
            "generate_series:int4(-1), case:int4(-1)",
        ),
        (
            "SELECT COALESCE((SELECT generate_series(1, 1)), 2)",
            "coalesce:int4(-1)",
        ),
    ] {
        assert_eq!(describe(&catalog, sql), answer, "{sql}");
    }
}

/// `SEARCH` and `CYCLE` need the recursive reference in the `FROM` clause of
/// the recursive term's own `SELECT` (issue #215).
#[test]
fn search_needs_a_top_level_reference() {
    let catalog = catalog();
    let query = |term: &str| {
        format!(
            "WITH RECURSIVE x(col) AS (SELECT 1 UNION {term}) SEARCH DEPTH FIRST BY col SET seq SELECT col FROM x"
        )
    };
    assert_eq!(
        describe(&catalog, &query("SELECT col + 1 FROM x WHERE col < 3")),
        "col:int4(-1)"
    );
    assert_eq!(
        describe(&catalog, &query("SELECT x.col FROM pg_am JOIN x ON true")),
        "col:int4(-1)"
    );
    let refused = "ERROR 0A000 with a SEARCH or CYCLE clause, the recursive reference to WITH query \"x\" must be at the top level of its right-hand SELECT @None";
    assert_eq!(
        describe(&catalog, &query("SELECT * FROM (SELECT * FROM x) AS y")),
        refused
    );
    assert_eq!(
        describe(
            &catalog,
            &query("(WITH x AS (SELECT * FROM x) SELECT * FROM x)")
        ),
        refused
    );
}

/// With `standard_conforming_strings` off, PostgreSQL refuses a string
/// constant with Unicode escapes (issue #215).
#[test]
fn unicode_escapes_need_standard_conforming_strings() {
    let catalog = catalog();
    let mut settings = Settings::new(&catalog, GRAMMAR_VERSION, ["public"]).unwrap();
    settings.standard_conforming_strings = false;
    let analyzer = Analyzer::new(&catalog, settings);
    let refusal = |sql: &str| match analyzer.analyze_sql(sql, &[], &Session::new()) {
        Ok(_) => "accepted".to_owned(),
        Err(AnalyzeError::Diagnostic(d)) => format!("{} @{:?}", d.message, d.position),
        Err(AnalyzeError::Rejected(r)) => format!("{} @{:?}", r.message(), r.position()),
        Err(AnalyzeError::Unsupported(u)) => format!("unsupported: {}", u.what),
    };
    let unsafe_use = "unsafe use of string constant with Unicode escapes @Some(8)";
    assert_eq!(refusal("SELECT U&'a'"), unsafe_use);
    assert_eq!(refusal("SELECT u&'wrong: \\061'"), unsafe_use);
    assert_eq!(
        refusal("SELECT , U&'a'"),
        "syntax error at or near \",\" @Some(8)"
    );
    assert_eq!(refusal("SELECT 1 AS U&\"a\""), "accepted");
    assert_eq!(refusal("SELECT 'a\\\\b'"), "accepted");
    assert_eq!(
        refusal("SELECT 'a\\'"),
        "unsupported: backslash before a quote with standard_conforming_strings off"
    );
}

/// PostgreSQL compares two rows only with an operator of a btree operator
/// family, or with the `<>` of one (issue #215).
#[test]
fn a_row_comparison_needs_a_btree_operator() {
    let catalog = catalog();
    let refused = |operator: &str, at: u32| {
        format!(
            "ERROR 0A000 could not determine interpretation of row comparison operator {operator} @Some({at})"
        )
    };
    for operator in ["<", "<=", "=", ">=", ">", "<>", "~<~"] {
        let sql = format!("SELECT ROW('a'::text, 'b'::text) {operator} ROW('c'::text, 'd'::text)");
        assert_eq!(describe(&catalog, &sql), "?column?:bool(-1)", "{sql}");
    }
    assert_eq!(
        describe(&catalog, "SELECT ROW('a', 'b') ~~ ROW('c', 'd')"),
        refused("~~", 22)
    );
    // One column is an ordinary comparison.
    assert_eq!(
        describe(&catalog, "SELECT ROW('a') ~~ ROW('c')"),
        "?column?:bool(-1)"
    );
    // `xid` has an `=` but no btree operator class.
    assert_eq!(
        describe(
            &catalog,
            "SELECT 1 FROM pg_class WHERE (xmin, 1) IN (SELECT xmin, 1 FROM pg_am)"
        ),
        refused("=", 40)
    );
}

/// `OLD` and `NEW` in `RETURNING`, from 18 on (issue #216).
#[cfg(feature = "since-pg18")]
#[test]
fn returning_old_and_new() {
    let catalog = pgtk_catalog::fixture::pg18();
    let target = TargetVersion::Pg18;
    let delete = |returning: &str| {
        describe_for(
            &catalog,
            target,
            &format!("DELETE FROM pg_am AS a RETURNING {returning}"),
        )
    };
    let columns = "oid:oid(-1), amname:name(-1), amhandler:regproc(-1), amtype:char(-1)";
    assert_eq!(delete("*"), columns);
    assert_eq!(delete("old.*"), columns);
    assert_eq!(
        delete("WITH (OLD AS o, NEW AS n) o.oid, n.ctid, o"),
        "oid:oid(-1), ctid:tid(-1), o:pg_am(-1)"
    );
    assert_eq!(
        delete("(SELECT max(old.amname || typname) FROM pg_type)"),
        "max:text(-1)"
    );
    // The names are the target's only where nothing else has them.
    assert_eq!(
        describe_for(
            &catalog,
            target,
            "DELETE FROM pg_am USING pg_type old WHERE true RETURNING old.typname, new.amname"
        ),
        "typname:name(-1), amname:name(-1)"
    );
    for (returning, error) in [
        (
            "old.nosuch",
            "42703 column old.nosuch does not exist @Some(34)",
        ),
        (
            "WITH (OLD AS o) old.oid",
            "42P01 missing FROM-clause entry for table \"old\" @Some(50)",
        ),
        (
            "WITH (OLD AS o, OLD AS p) 1",
            "42601 OLD cannot be specified multiple times @Some(50)",
        ),
        (
            "WITH (NEW AS a) 1",
            "42712 table name \"a\" specified more than once @Some(40)",
        ),
    ] {
        assert_eq!(delete(returning), format!("ERROR {error}"), "{returning}");
    }
    assert_eq!(
        describe_for(
            &catalog,
            TargetVersion::Pg17,
            "DELETE FROM pg_am RETURNING old.oid"
        ),
        "ERROR 42P01 missing FROM-clause entry for table \"old\" @Some(29)"
    );
}

/// PostgreSQL 18 refuses `WHERE CURRENT OF` on a view when it analyses the
/// statement. Before, it does so when the statement runs (issue #216).
#[cfg(feature = "since-pg18")]
#[test]
fn where_current_of_a_view() {
    let catalog = catalog();
    let sql = "DELETE FROM pg_roles WHERE CURRENT OF c";
    assert_eq!(
        describe_for(&catalog, TargetVersion::Pg18, sql),
        "ERROR 0A000 WHERE CURRENT OF on a view is not implemented @None"
    );
}

/// An expression that equals a grouping expression can hold a subquery with
/// a reference to an ungrouped column (issue #216).
#[test]
fn a_grouped_subquery_refers_to_an_ungrouped_column() {
    let catalog = catalog();
    let subquery = "(SELECT a.amname FROM pg_am b WHERE b.oid = a.oid)";
    assert_eq!(
        describe(
            &catalog,
            &format!(
                "SELECT grouping({subquery}), {subquery} AS s FROM pg_am a GROUP BY GROUPING SETS (s)"
            )
        ),
        "grouping:int4(-1), s:name(-1)"
    );
    assert_eq!(
        describe(
            &catalog,
            &format!("SELECT {subquery} AS s, a.amtype FROM pg_am a GROUP BY a.oid::text || 'x'")
        ),
        "ERROR 42803 subquery uses ungrouped column \"a.amname\" from outer query @Some(16)"
    );
}

/// The names that the `ORDER BY ... USING` clause takes: the `<` and `>`
/// members of every btree operator family (issue #217).
#[test]
fn ordering_operators() {
    let catalog = catalog();
    for (using, expected) in [
        (
            "SELECT 1 FROM pg_am a ORDER BY a USING *<",
            "?column?:int4(-1)",
        ),
        (
            "SELECT 1 FROM pg_am a ORDER BY a.amname::text USING ~>~",
            "?column?:int4(-1)",
        ),
        (
            "SELECT 1 FROM pg_am a ORDER BY a.amname USING =",
            "ERROR 42809 operator = is not a valid ordering operator @Some(47)",
        ),
        (
            "SELECT 1 FROM pg_am a ORDER BY a.amname USING ~<~",
            "ERROR 42883 operator requires run-time type coercion: name ~<~ name @Some(47)",
        ),
        (
            "SELECT 1 FROM pg_am a ORDER BY a.amname USING @@##",
            "ERROR 42883 operator does not exist: name @@## name @Some(47)",
        ),
    ] {
        assert_eq!(describe(&catalog, using), expected, "{using}");
    }
}

/// `(value).type` is a cast, as `type(value)` is (issue #217).
#[test]
fn a_cast_written_as_a_field() {
    let catalog = catalog();
    assert_eq!(
        describe(&catalog, "SELECT (oid).text, ('{}'::jsonb).text FROM pg_am"),
        "text:text(-1), text:text(-1)"
    );
}

/// The subquery of a FROM function's argument sees the items before the
/// function (issue #217).
#[test]
fn a_subquery_in_a_from_function() {
    let catalog = catalog();
    assert_eq!(
        describe(
            &catalog,
            "SELECT y FROM generate_series(1, 3) x, generate_series(1, (SELECT x)) y"
        ),
        "y:int4(-1)"
    );
}

/// `ON CONFLICT DO SELECT` (issue #217).
#[cfg(feature = "since-pg19")]
#[test]
fn on_conflict_do_select() {
    let catalog = pgtk_catalog::fixture::pg19();
    for (conflict, expected) in [
        (
            "(feature_id) DO SELECT RETURNING feature_id AS f",
            "f:character_data(-1)",
        ),
        (
            "(feature_id) DO SELECT FOR UPDATE WHERE excluded.comments = sql_features.comments RETURNING 1",
            "?column?:int4(-1)",
        ),
        (
            "(feature_id) DO SELECT",
            "ERROR 42601 ON CONFLICT DO SELECT requires a RETURNING clause @Some(60)",
        ),
        (
            "DO SELECT RETURNING 1",
            "ERROR 42601 ON CONFLICT DO SELECT requires inference specification or constraint name @Some(60)",
        ),
        (
            "(feature_id) DO SELECT WHERE nosuch RETURNING 1",
            "ERROR 42703 column \"nosuch\" does not exist @Some(101)",
        ),
        (
            "(feature_id) DO SELECT RETURNING excluded.comments",
            "ERROR 42P01 invalid reference to FROM-clause entry for table \"excluded\" @Some(105)",
        ),
        (
            "(feature_id COLLATE nosuch) DO NOTHING",
            "ERROR 42704 collation \"nosuch\" for encoding \"UTF8\" does not exist @Some(73)",
        ),
    ] {
        let sql = format!(
            "INSERT INTO information_schema.sql_features DEFAULT VALUES ON CONFLICT {conflict}"
        );
        assert_eq!(describe(&catalog, &sql), expected, "{conflict}");
    }
}

/// The checks of `IGNORE NULLS` and `RESPECT NULLS` (issue #217).
#[cfg(feature = "since-pg19")]
#[test]
fn null_treatment() {
    let catalog = pgtk_catalog::fixture::pg19();
    for (call, expected) in [
        (
            "first_value(oid) IGNORE NULLS OVER ()",
            "first_value:oid(-1)",
        ),
        (
            "sum(1) IGNORE NULLS OVER ()",
            "ERROR 42809 aggregate functions do not accept RESPECT/IGNORE NULLS @Some(8)",
        ),
        (
            "sum(1) RESPECT NULLS",
            "ERROR 42809 aggregate functions do not accept RESPECT/IGNORE NULLS @Some(8)",
        ),
        (
            "abs(1) IGNORE NULLS",
            "ERROR 42809 RESPECT/IGNORE NULLS specified, but abs is not a window function @Some(8)",
        ),
        (
            "abs(1) IGNORE NULLS OVER ()",
            "ERROR 42809 OVER specified, but abs is not a window function nor an aggregate function @Some(8)",
        ),
    ] {
        let sql = format!("SELECT {call} FROM pg_am");
        assert_eq!(describe(&catalog, &sql), expected, "{call}");
    }
}

/// PostgreSQL 19 finds a grouping expression inside a subquery, says where the
/// value of a wrong `IS JSON` is, and refuses set-returning functions in every part
/// of a window definition (issue #217).
#[cfg(feature = "since-pg19")]
#[test]
fn rules_that_19_changed() {
    let catalog = pgtk_catalog::fixture::pg19();
    for (sql, on_18, on_19) in [
        (
            "SELECT a.oid::int + 1 AS g, (SELECT b.amname FROM pg_am b WHERE b.oid::int = a.oid::int + 1) AS n FROM pg_am a GROUP BY a.oid::int + 1",
            "ERROR 42803 subquery uses ungrouped column \"a.oid\" from outer query @Some(78)",
            "g:int4(-1), n:name(-1)",
        ),
        (
            "SELECT (SELECT b.amname FROM pg_am b WHERE b.oid::int = a.oid::int + 2) AS n FROM pg_am a GROUP BY a.oid::int + 1",
            "ERROR 42803 subquery uses ungrouped column \"a.oid\" from outer query @Some(57)",
            "ERROR 42803 subquery uses ungrouped column \"a.oid\" from outer query @Some(57)",
        ),
        (
            "SELECT (SELECT grouping(a.oid::int + 1)) AS g FROM pg_am a GROUP BY a.oid::int + 1",
            "ERROR 42803 arguments to GROUPING must be grouping expressions of the associated query level @Some(25)",
            "g:int4(-1)",
        ),
        (
            "SELECT 1 IS JSON",
            "ERROR 42804 cannot use type integer in IS JSON predicate @None",
            "ERROR 42804 cannot use type integer in IS JSON predicate @Some(8)",
        ),
        (
            "SELECT NULL::information_schema.cardinal_number IS JSON",
            "ERROR 42804 cannot use type information_schema.cardinal_number in IS JSON predicate @None",
            "ERROR 42804 cannot use type information_schema.cardinal_number in IS JSON predicate @Some(8)",
        ),
        (
            "SELECT count(*) OVER (ORDER BY generate_series(1, 3)) FROM pg_am",
            "count:int8(-1)",
            "ERROR 0A000 set-returning functions are not allowed in window definitions @Some(32)",
        ),
    ] {
        assert_eq!(
            describe_for(&catalog, TargetVersion::Pg18, sql),
            on_18,
            "{sql}"
        );
        assert_eq!(
            describe_for(&catalog, TargetVersion::Pg19, sql),
            on_19,
            "{sql}"
        );
    }
}

/// PostgreSQL 19 says in the detail why it did not find a function or an
/// operator (issue #217).
#[cfg(feature = "since-pg19")]
#[test]
fn why_a_function_or_an_operator_is_missing() {
    let catalog = pgtk_catalog::fixture::pg19();
    let casts = Some("You might need to add explicit type casts.");
    for (expression, detail, hint) in [
        (
            "nosuch(1)",
            Some("There is no function of that name."),
            None,
        ),
        ("information_schema.nosuch(1)", None, None),
        (
            "_pg_truetypid(1)",
            Some("A function of that name exists, but it is not in the search_path."),
            None,
        ),
        (
            "length(1, 2, 3, 4)",
            Some("No function of that name accepts the given number of arguments."),
            None,
        ),
        (
            "length(true)",
            Some("No function of that name accepts the given argument types."),
            casts,
        ),
        (
            "make_interval(nosuch => 1)",
            Some("No function of that name accepts the given argument names."),
            None,
        ),
        (
            "make_interval(1, years => 2)",
            Some(
                "In the closest available match, an argument was specified both positionally and by name.",
            ),
            None,
        ),
        (
            "1 + true",
            Some("No operator of that name accepts the given argument types."),
            casts,
        ),
        (
            "- true",
            Some("No operator of that name accepts the given argument type."),
            Some("You might need to add an explicit type cast."),
        ),
        (
            "@@##@@ 24",
            Some("There is no operator of that name."),
            None,
        ),
        ("1 OPERATOR(pg_catalog.@@@@@) 2", None, None),
        (
            "'1' + '1'",
            Some("Could not choose a best candidate operator."),
            casts,
        ),
    ] {
        let settings = Settings::new(&catalog, TargetVersion::Pg19, ["public"]).unwrap();
        let sql = format!("SELECT {expression}");
        let analyzer = Analyzer::new(&catalog, settings);
        match analyzer.analyze_sql(&sql, &[], &Session::new()) {
            Err(AnalyzeError::Diagnostic(d)) => assert_eq!(
                (d.detail.as_deref(), d.hint.as_deref()),
                (detail, hint),
                "{expression}"
            ),
            other => panic!("{expression}: {other:?}"),
        }
    }
}

/// An error about a prefix operator points at the operator.
#[test]
fn the_position_of_a_prefix_operator() {
    let catalog = catalog();
    assert_eq!(
        describe(&catalog, "SELECT @@##@@ 24"),
        "ERROR 42883 operator does not exist: @@##@@ integer @Some(8)"
    );
}

/// Forms that the regression suite does not use. The answers are those of a
/// PostgreSQL 17 server.
#[test]
fn forms_outside_the_regression_suite() {
    let catalog = catalog();
    for (sql, expected) in [
        ("SELECT 1 LIMIT ALL", "?column?:int4(-1)"),
        ("SELECT 1::numeric(5, '2')", "numeric:numeric(327686)"),
        ("SELECT CAST(1 AS setof int)", "int4:int4(-1)"),
        ("SELECT SUBSTRING('abc', 2)", "substring:text(-1)"),
        ("SELECT SUBSTRING('abc' FOR 1 FROM 2)", "substring:text(-1)"),
        ("SELECT OVERLAY('abc', 'x', 1)", "overlay:text(-1)"),
        ("SELECT OVERLAY('abc'::bytea, 'x', 1)", "overlay:bytea(-1)"),
        ("SELECT 'a'::text || 'b' and", "and:text(-1)"),
        ("SELECT * FROM LATERAL coalesce(1, 2) x", "x:int4(-1)"),
        (
            "SELECT * FROM LATERAL ROWS FROM (generate_series(1, 2), abs(1)) AS x (a, b)",
            "a:int4(-1), b:int4(-1)",
        ),
        (
            "SELECT * FROM LATERAL current_schema()",
            "current_schema:name(-1)",
        ),
        (
            "WITH recursive AS (SELECT 1 AS a) SELECT * FROM recursive",
            "a:int4(-1)",
        ),
        (
            "WITH RECURSIVE recursive AS (SELECT 1 AS a UNION ALL SELECT a + 1 FROM recursive) \
             SELECT * FROM recursive",
            "a:int4(-1)",
        ),
        #[cfg(feature = "since-pg17")]
        (
            "SELECT JSON_EXISTS('{}'::jsonb, '$' PASSING '1' FORMAT JSON AS d)",
            "json_exists:bool(-1)",
        ),
        ("EXPLAIN ANALYZE SELECT 1", "QUERY PLAN:text(-1)"),
        (
            "SELECT 1::numeric(a, 2)",
            "ERROR 22P02 invalid input syntax for type integer: \"a\" @Some(11)",
        ),
        (
            "SELECT 1::numeric(1 + 2)",
            "ERROR 42601 type modifiers must be simple constants or identifiers @Some(11)",
        ),
        (
            "SELECT SUBSTRING()",
            "ERROR 42883 function substring() does not exist @Some(8)",
        ),
        (
            "SELECT && 1",
            "ERROR 42883 operator does not exist: && integer @Some(8)",
        ),
        (
            "SELECT 1 |/ 2",
            "ERROR 42883 operator does not exist: integer |/ integer @Some(10)",
        ),
        (
            "SELECT 'a'::text.a",
            "ERROR 3F000 schema \"text\" does not exist @Some(13)",
        ),
        (
            "SELECT * FROM collation(1)",
            "ERROR 42883 function collation(integer) does not exist @Some(15)",
        ),
        #[cfg(feature = "since-pg16")]
        (
            "SELECT * FROM JSON_ARRAYAGG(1)",
            "ERROR 42803 aggregate functions are not allowed in functions in FROM @Some(15)",
        ),
    ] {
        assert_eq!(describe(&catalog, sql), expected, "{sql}");
    }
}
