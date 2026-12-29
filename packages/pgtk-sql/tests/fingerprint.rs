//! What a fingerprint ignores, what it keeps, and that its values are stable.

use pgtk_sql::fingerprint::{FINGERPRINT_VERSION, Fingerprint, fingerprint};

fn of(sql: &str) -> Fingerprint {
    fingerprint(sql).unwrap_or_else(|rejection| panic!("{sql}: {rejection}"))
}

/// Each row holds spellings of one fingerprint.
#[track_caller]
fn assert_same(rows: &[&[&str]]) {
    for row in rows {
        for sql in &row[1..] {
            assert_eq!(of(row[0]), of(sql), "{}\n{sql}", row[0]);
        }
    }
}

/// The statements of a row all have different fingerprints.
#[track_caller]
fn assert_different(rows: &[&[&str]]) {
    for row in rows {
        for (index, sql) in row.iter().enumerate() {
            for other in &row[..index] {
                assert_ne!(of(other), of(sql), "{other}\n{sql}");
            }
        }
    }
}

/// Programs store fingerprints. A change here needs a new `FINGERPRINT_VERSION`.
#[test]
fn the_values_are_stable() {
    assert_eq!(FINGERPRINT_VERSION, 1);
    let values = [
        "SELECT 1",
        "SELECT * FROM users WHERE id = $1",
        "INSERT INTO t (a, b) VALUES (1, 'x'), (2, 'y')",
        "UPDATE t SET a = a + 1 WHERE b IN (1, 2, 3) RETURNING *",
        "CREATE TABLE t (a int PRIMARY KEY, b varchar(10) DEFAULT 'x')",
        "BEGIN",
    ]
    .map(|sql| of(sql).to_string());
    assert_eq!(
        values,
        [
            "d1998415ee44e8e1",
            "412be2034a53f677",
            "e3e63014e81497a1",
            "6c59338c04063b47",
            "a31a28e99f97d4d8",
            "ae0576854e27981d"
        ]
    );
}

#[test]
fn constants_and_parameters_are_one_constant() {
    assert_same(&[
        &[
            "SELECT 1",
            "SELECT 2.5",
            "SELECT -1",
            "SELECT - (1)",
            "SELECT 'a'",
            "SELECT E'\\n'",
            "SELECT $$a$$",
            "SELECT U&'\\0061'",
            "SELECT B'1'",
            "SELECT X'1F'",
            "SELECT TRUE",
            "SELECT NULL",
            "SELECT $1",
            "SELECT (1)",
        ],
        &["SELECT a FROM t LIMIT 10", "SELECT a FROM t LIMIT $1"],
        &["SELECT date '2026-01-01'", "SELECT '2020-02-02'::date"],
        &["SELECT interval '1' day", "SELECT interval '7' day"],
    ]);
    assert_different(&[
        &["SELECT a", "SELECT 1", "SELECT -a", "SELECT 1 + 1"],
        // A row of a parameter is not a parameter.
        &["SELECT $1", "SELECT ($1).a", "SELECT $1[1]"],
        &["SELECT interval '1' day", "SELECT interval '1' year"],
    ]);
}

/// A keyword as the name of a function in FROM is a name, quoted or not.
#[test]
fn a_keyword_that_names_a_function_in_from_is_a_name() {
    assert_same(&[&[
        "SELECT * FROM left(a, 1)",
        "SELECT * FROM LEFT(a, 2)",
        "SELECT * FROM \"left\"(a, 1)",
    ]]);
}

/// The words of an option list are names, reserved or not.
#[test]
fn the_options_of_vacuum_and_analyze_are_names() {
    assert_same(&[
        &[
            "VACUUM (FULL, ANALYZE) t",
            "VACUUM (\"full\", \"analyze\") t",
        ],
        &[
            "ANALYZE (VERBOSE TRUE) t",
            "ANALYZE (\"verbose\" \"true\") t",
        ],
        &["ANALYZE (VERBOSE ON) t", "ANALYZE (verbose \"on\") t"],
    ]);
}

#[test]
fn the_length_of_a_list_of_constants_does_not_count() {
    assert_same(&[
        &[
            "SELECT 1 FROM t WHERE a IN (1)",
            "SELECT 1 FROM t WHERE a IN (1, 2, 3)",
            "SELECT 1 FROM t WHERE a IN ($1, $2)",
        ],
        &["SELECT a IN ('1'::int)", "SELECT a IN ('1'::int, '2'::int)"],
        &[
            "SELECT (a, b) IN ((1, 2))",
            "SELECT (a, b) IN ((1, 2), (3, 4))",
        ],
        &["SELECT ARRAY[1]", "SELECT ARRAY[1, 2]"],
        &["SELECT ARRAY[[1, 2], [3, 4]]", "SELECT ARRAY[[1]]"],
        &["VALUES (1, 'a')", "VALUES (1, 'a'), (2, 'b')"],
        &[
            "INSERT INTO t VALUES (1, now())",
            "INSERT INTO t VALUES (1, now()), (2, now())",
        ],
    ]);
    assert_different(&[
        &["VALUES (1)", "VALUES (1, 2)"],
        &[
            "SELECT a IN (b)",
            "SELECT a IN (b, b)",
            "SELECT a IN (1)",
            "SELECT a IN (1, b)",
        ],
        // The arguments of a function are not a list of values.
        &["SELECT f(1)", "SELECT f(1, 2)"],
    ]);
}

#[test]
fn the_spelling_does_not_count() {
    assert_same(&[
        &[
            "SELECT a FROM t",
            "select A from T",
            "SELECT \"a\"\nFROM /* the table */ t -- end",
            "SELECT a FROM t;",
            "SELECT a FROM t ; ;",
            "SELECT ALL a FROM t",
            "SELECT (a) FROM t",
            "(SELECT a FROM t)",
            "SELECT U&\"\\0061\" FROM t",
        ],
        &["SELECT a AS b FROM t AS u", "SELECT a b FROM t u"],
        &[
            "SELECT * FROM a JOIN b USING (c)",
            "SELECT * FROM a INNER JOIN b USING (c)",
        ],
        &[
            "SELECT * FROM a LEFT JOIN b ON true",
            "SELECT * FROM a LEFT OUTER JOIN b ON true",
        ],
        &["SELECT a::int", "SELECT CAST(a AS integer)"],
        &["SELECT a <> b", "SELECT a != b"],
        &["SELECT a ISNULL", "SELECT a IS NULL"],
        &["SELECT a + b * c", "SELECT a + (b * c)"],
        &[
            "SELECT a FROM t LIMIT 5 OFFSET 2",
            "SELECT a FROM t OFFSET 2 LIMIT 5",
            "SELECT a FROM t OFFSET 2 ROWS FETCH FIRST 5 ROWS ONLY",
        ],
        &[
            "SELECT a FROM t FOR UPDATE LIMIT 1",
            "SELECT a FROM t LIMIT 1 FOR UPDATE",
        ],
        &["COMMIT", "END", "commit work", "COMMIT TRANSACTION"],
    ]);
}

#[test]
fn the_structure_counts() {
    assert_different(&[
        &["SELECT (a + b) * c", "SELECT a + b * c"],
        &["SELECT a - (b - c)", "SELECT a - b - c"],
        &[
            "SELECT 1 UNION SELECT 2 UNION ALL SELECT 3",
            "SELECT 1 UNION (SELECT 2 UNION ALL SELECT 3)",
        ],
        &[
            "(SELECT a FROM t LIMIT 1) UNION SELECT 1",
            "SELECT a FROM t UNION SELECT 1 LIMIT 1",
        ],
        &["SELECT a FROM t LIMIT 1", "SELECT a FROM t OFFSET 1"],
        &["SELECT a FROM t", "SELECT DISTINCT a FROM t"],
        &["SELECT a, b FROM t", "SELECT b, a FROM t"],
    ]);
}

#[test]
fn names_count() {
    assert_different(&[
        &[
            "SELECT a FROM t",
            "SELECT a FROM u",
            "SELECT b FROM t",
            "SELECT a FROM public.t",
        ],
        &[
            "SELECT a FROM t",
            "SELECT \"A\" FROM t",
            "SELECT a FROM t AS u",
            "SELECT a AS a FROM t",
        ],
        // A quoted name is not the keyword.
        &["SELECT current_user", "SELECT \"current_user\""],
    ]);
}

#[test]
fn a_definition_keeps_its_literals() {
    assert_different(&[
        &[
            "SELECT a::varchar(10)",
            "SELECT a::varchar(20)",
            "SELECT a::varchar",
        ],
        &["COMMENT ON TABLE t IS 'a'", "COMMENT ON TABLE t IS 'b'"],
        &[
            "CREATE INDEX i ON t (a) WITH (fillfactor = 70)",
            "CREATE INDEX i ON t (a) WITH (fillfactor = 80)",
        ],
        &["VACUUM (FULL true) t", "VACUUM (FULL false) t"],
        &[
            "SELECT extract(year FROM a)",
            "SELECT extract(month FROM a)",
        ],
        &[
            "BEGIN ISOLATION LEVEL SERIALIZABLE",
            "BEGIN ISOLATION LEVEL READ COMMITTED",
            "BEGIN",
        ],
    ]);
}

#[test]
fn the_names_of_session_objects_do_not_count() {
    assert_same(&[
        &["SAVEPOINT a", "SAVEPOINT b"],
        &["RELEASE a", "RELEASE SAVEPOINT b"],
        &["ROLLBACK TO a", "ROLLBACK TO SAVEPOINT b"],
        &[
            "DECLARE a CURSOR FOR SELECT 1",
            "DECLARE b CURSOR FOR SELECT 2",
        ],
        &["FETCH NEXT FROM a", "FETCH NEXT IN b"],
        &["CLOSE a", "CLOSE b"],
        &["PREPARE a AS SELECT 1", "PREPARE b AS SELECT 2"],
        &["EXECUTE a(1)", "EXECUTE b(2)"],
        &["DEALLOCATE a", "DEALLOCATE PREPARE b"],
        &["PREPARE TRANSACTION 'a'", "PREPARE TRANSACTION 'b'"],
    ]);
    assert_different(&[
        &["CLOSE a", "CLOSE ALL"],
        &["DEALLOCATE a", "DEALLOCATE ALL"],
    ]);
}

#[test]
fn the_values_of_set_do_not_count() {
    assert_same(&[
        &[
            "SET work_mem = '1MB'",
            "SET work_mem TO 64",
            "set work_mem = on",
        ],
        &["SET TIME ZONE 'UTC'", "SET TIME ZONE 'Europe/Paris'"],
    ]);
    assert_different(&[&[
        "SET work_mem = 1",
        "SET work_mem = DEFAULT",
        "SET LOCAL work_mem = 1",
        "SET jit = 1",
    ]]);
}

#[test]
fn one_statement_is_necessary() {
    for sql in ["", ";", "SELECT 1; SELECT 2", "SELEC 1", "SELECT 1; 'a"] {
        assert!(fingerprint(sql).is_err(), "{sql}");
    }
}

#[test]
fn a_fingerprint_goes_to_a_number_and_back() {
    let value = of("SELECT 1");
    assert_eq!(Fingerprint::from_u64(value.as_u64()), value);
    assert_eq!(value.to_string().len(), 16);
    assert_eq!(format!("{value:?}"), format!("Fingerprint({value})"));
}

#[test]
fn a_deep_statement_has_a_fingerprint() {
    let sql = format!("SELECT {}a{}", "(".repeat(500), ")".repeat(500));
    assert_eq!(of(&sql), of("SELECT a"));
    of(&format!("SELECT a{}", " + a".repeat(1000)));
}

/// The items of a document have the fingerprints of their texts.
#[test]
fn a_document_gives_the_same_fingerprints() {
    use pgtk_sql::fingerprint::fingerprint_parsed;

    let statements = [
        "SELECT a FROM t WHERE b IN (1, 2)",
        "BEGIN",
        "UPDATE t SET a = 'é', b = 2",
    ];
    let source = format!("-- é\n{};\n", statements.join(";\n/* é */ "));
    let document = pgtk_sql::document::parse_sql(&source).expect("a document");
    let fingerprints = document
        .items()
        .filter_map(fingerprint_parsed)
        .collect::<Vec<_>>();
    assert_eq!(fingerprints, statements.map(of));
}

#[test]
fn a_parse_without_spans_has_no_fingerprint() {
    use pgtk_sql::ast::Statement;
    use pgtk_sql::fingerprint::fingerprint_parsed;

    let lexed = pgtk_sql::lex("SELECT 1");
    let parsed = Statement::parse_without_spans(&mut lexed.input()).expect("a statement");
    assert_eq!(fingerprint_parsed(&parsed), None);
    let parsed = Statement::parse(&mut lexed.input()).expect("a statement");
    assert_eq!(fingerprint_parsed(&parsed), Some(of("SELECT 1")));
}

#[test]
fn text_after_a_statement_is_a_syntax_error() {
    for (sql, token) in [
        ("BEGIN )", ")"),
        ("SELECT , a", ","),
        ("VACUUM; )", ";"),
        ("SET TRANSACTION READ ONLY; COMMIT", ";"),
    ] {
        let rejection = fingerprint(sql).expect_err(sql);
        assert_eq!(
            rejection.message(),
            format!("syntax error at or near \"{token}\""),
            "{sql}"
        );
    }
}
