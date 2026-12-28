//! The columns of a subquery in an expression that must hold no column, or
//! whose columns decide something, against the Oracle: each statement goes to a
//! server of each PostgreSQL version and through the Analyzer.
//!
//! The servers are the pinned releases (`pgtk-test-server`); the first run on a
//! machine builds them.

#[path = "support/answers.rs"]
mod answers;

use std::fmt::Write as _;

use answers::{pgtk_answer, server_answer};
use pgtk_analyze::{Analyzer, GRAMMAR_VERSION, Settings, TargetVersion};
use pgtk_test_server::Server;
use postgres::{Client, NoTls};

const VERSIONS: [TargetVersion; 6] = [
    TargetVersion::Pg14,
    TargetVersion::Pg15,
    TargetVersion::Pg16,
    TargetVersion::Pg17,
    TargetVersion::Pg18,
    TargetVersion::Pg19,
];

const SETUP: &str = "
CREATE TABLE t (id int, x int, d date, j jsonb);
CREATE TABLE u (id int, y int);
";

/// What an expression can be: a subquery alone, a subquery in a larger
/// expression, a subquery that reads a column of the query around it, and a
/// column beside a subquery.
const EXPRESSIONS: &str = r#"
1
id
(SELECT id FROM u)
(SELECT max(id) FROM u)
((SELECT max(id) FROM u))
(SELECT max(id) FROM u) + 1
1 + (SELECT max(u.id) FROM u WHERE u.y = 1)
(SELECT t.id)
(SELECT max(u.id) FROM u WHERE u.y = t.x)
(SELECT max(u.id) FROM u WHERE u.y = t.x) + 1
(SELECT (SELECT t.x) FROM u)
(SELECT (SELECT u.y) FROM u)
(SELECT max(id) FROM u) + x
x + (SELECT max(id) FROM u)
(SELECT id FROM u UNION SELECT y FROM u LIMIT 1)
(WITH w AS (SELECT id FROM u) SELECT id FROM w)
(SELECT count(*) FROM (SELECT id FROM u) s WHERE s.id = 1)
(EXISTS (SELECT id FROM u))::int
(EXISTS (SELECT id FROM u WHERE u.id = t.id))::int
(1 IN (SELECT id FROM u))::int
(x IN (SELECT id FROM u))::int
(x IN (SELECT 1))::int
((x, 1) IN (SELECT id, y FROM u))::int
(1 = ANY (SELECT id FROM u))::int
(x = ANY (SELECT id FROM u))::int
(x > ALL (SELECT id FROM u))::int
((x, id) < (SELECT id, y FROM u))::int
((1, 2) < (SELECT id, y FROM u))::int
(ARRAY(SELECT id FROM u))[1]
(ARRAY(SELECT id FROM u))[x]
(ARRAY(SELECT u.id FROM u WHERE u.id = t.id))[1]
CASE WHEN (SELECT true FROM u) THEN 1 ELSE 2 END
(CASE WHEN true THEN 1 ELSE 2 END)::int8::int
CASE x WHEN (SELECT id FROM u) THEN 1 ELSE 2 END
"#;

/// The clauses to put each expression in, as `$`.
const CLAUSES: &str = r#"
SELECT x FROM t LIMIT $
SELECT x FROM t OFFSET $
SELECT 1 LIMIT $
SELECT (SELECT u.id FROM u LIMIT $) FROM t
SELECT x FROM t FETCH FIRST ($) ROWS ONLY
SELECT sum(x) OVER (ORDER BY id ROWS $ PRECEDING) FROM t
SELECT sum(x) OVER (ORDER BY id ROWS BETWEEN CURRENT ROW AND $ FOLLOWING) FROM t
SELECT sum(x) OVER (ORDER BY id RANGE $ PRECEDING) FROM t
SELECT sum(x) OVER (ORDER BY id GROUPS $ PRECEDING) FROM t
SELECT x IN (1, $) FROM t
SELECT 1 IN ($, $) FROM t
SELECT 1 IN ('1', $, 2.5) FROM t
SELECT d IN ('2025-12-28', $) FROM t
SELECT max($) FROM t
SELECT x, max($) FROM t
SELECT u.id, (SELECT max($) FROM t) FROM u
SELECT (SELECT max(o.y + ($)) FROM t) FROM u o
SELECT o.id, (SELECT max(o.y + ($)) FROM t) FROM u o
SELECT max(max($)) FROM t
SELECT percentile_disc(($)::float8) WITHIN GROUP (ORDER BY x) FROM t
SELECT (SELECT percentile_disc(($)::float8) WITHIN GROUP (ORDER BY o.y) FROM t) FROM u o
SELECT $ FROM t GROUP BY id
SELECT id FROM t GROUP BY id HAVING $ > 0
SELECT $ FROM t GROUP BY id, x
SELECT $ FROM t GROUP BY $
SELECT id FROM t GROUP BY id, $
SELECT id FROM t GROUP BY id, $ ORDER BY $
SELECT $ FROM t GROUP BY $ ORDER BY $
SELECT DISTINCT ON ($) $ FROM t GROUP BY $
SELECT $ AS s FROM t GROUP BY s HAVING $ > 0
SELECT $ FROM t GROUP BY GROUPING SETS (($), (id))
SELECT sum(x) OVER (PARTITION BY $) FROM t GROUP BY x, $
SELECT $, count(*) FROM t
SELECT count(*) FROM t ORDER BY $
SELECT (SELECT $ FROM t GROUP BY o.y) FROM u o
SELECT (SELECT percentile_disc((o.y + ($))::float8) WITHIN GROUP (ORDER BY o.id) FROM t) FROM u o
"#;

/// The clauses that a version added.
const LATER_CLAUSES: &[(TargetVersion, &str)] = &[(
    TargetVersion::Pg17,
    "
SELECT json_value(j, '$x' RETURNING int DEFAULT $ ON EMPTY) FROM t
SELECT json_value(j, '$x' RETURNING int DEFAULT $ ON ERROR) FROM t
",
)];

#[test]
fn the_columns_of_a_subquery_are_its_own() {
    for version in VERSIONS {
        if version > GRAMMAR_VERSION {
            continue;
        }
        let server = Server::start_of(version.feature());
        let mut client =
            Client::connect(&server.create_database("sublinks"), NoTls).expect("connect");
        client.batch_execute(SETUP).expect("set up");
        let catalog = pgtk_catalog::load(&mut client)
            .expect("load the catalog")
            .catalog;
        let settings = Settings::new(&catalog, version, ["public"]).expect("settings");
        let analyzer = Analyzer::new(&catalog, settings);
        let later = LATER_CLAUSES
            .iter()
            .filter(|(since, _)| *since <= version)
            .flat_map(|(_, clauses)| clauses.lines());

        let mut differences = String::new();
        let (mut accepted, mut rejected) = (0, 0);
        for clause in CLAUSES.lines().chain(later).filter(|c| !c.is_empty()) {
            for expression in EXPRESSIONS.lines().filter(|e| !e.is_empty()) {
                let sql = clause.replace("'$x'", "'\u{1}'").replace('$', expression);
                let sql = sql.replace('\u{1}', "$.x");
                let expected = server_answer(&mut client, &sql);
                let answer = pgtk_answer(&analyzer, &sql);
                if expected == "ok" {
                    accepted += 1;
                } else {
                    rejected += 1;
                }
                if answer != expected {
                    writeln!(
                        differences,
                        "{sql}\n  server: {expected}\n  pgtk:   {answer}"
                    )
                    .expect("write to a string");
                }
            }
        }
        assert!(
            differences.is_empty(),
            "PostgreSQL {}:\n{differences}",
            version.major()
        );
        assert!(
            accepted > 250 && rejected > 150,
            "{accepted} accepted, {rejected} rejected"
        );
    }
}
