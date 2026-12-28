//! The errors of row-level security against the Oracle: each statement goes to
//! a server of each PostgreSQL version and through the Analyzer, for each of a
//! few roles, with `row_security` on and off. The two must agree on the
//! SQLSTATE, the message, the position, the detail and the hint, and on each
//! statement that PostgreSQL accepts.
//!
//! The servers are the pinned releases (`pgtk-test-server`); the first run on a
//! machine builds them.

use std::fmt::Write as _;

use pgtk_analyze::{
    AnalyzeError, Analyzer, Diagnostic, GRAMMAR_VERSION, Session, Settings, TargetVersion,
};
use pgtk_catalog::Catalog;
use pgtk_test_server::{SUPERUSER, Server};
use postgres::{Client, NoTls};

const VERSIONS: [TargetVersion; 6] = [
    TargetVersion::Pg14,
    TargetVersion::Pg15,
    TargetVersion::Pg16,
    TargetVersion::Pg17,
    TargetVersion::Pg18,
    TargetVersion::Pg19,
];

/// The roles that run the statements. `owner1` owns the tables, `own_member`
/// is a member of it, and `auditor` has BYPASSRLS.
const ROLES: [&str; 6] = [SUPERUSER, "auditor", "alice", "bob", "owner1", "own_member"];

const SETUP: &str = r#"
CREATE ROLE staff;
CREATE ROLE alice IN ROLE staff;
CREATE ROLE bob;
CREATE ROLE auditor BYPASSRLS;
CREATE ROLE owner1;
CREATE ROLE own_member IN ROLE owner1;
GRANT ALL ON SCHEMA public TO PUBLIC;
SET ROLE owner1;
CREATE TABLE plain (id int, who name);
CREATE TABLE simple (id int primary key, who name);
ALTER TABLE simple ENABLE ROW LEVEL SECURITY;
CREATE POLICY p ON simple USING (who = current_user);
CREATE TABLE denied (id int);
ALTER TABLE denied ENABLE ROW LEVEL SECURITY;
CREATE TABLE forced (id int);
ALTER TABLE forced ENABLE ROW LEVEL SECURITY;
ALTER TABLE forced FORCE ROW LEVEL SECURITY;
-- A policy that reads its own table.
CREATE TABLE rec (id int primary key, x int);
ALTER TABLE rec ENABLE ROW LEVEL SECURITY;
CREATE POLICY p ON rec USING (id = (SELECT max(r.id) FROM rec r));
-- Two policies that read the table of each other.
CREATE TABLE m1 (id int);
CREATE TABLE m2 (id int);
ALTER TABLE m1 ENABLE ROW LEVEL SECURITY;
ALTER TABLE m2 ENABLE ROW LEVEL SECURITY;
CREATE POLICY p ON m1 USING (id IN (SELECT id FROM m2));
CREATE POLICY p ON m2 USING (EXISTS (SELECT 1 FROM m1 WHERE m1.id = m2.id));
-- Policies for one command.
CREATE TABLE sel (id int primary key, x int);
ALTER TABLE sel ENABLE ROW LEVEL SECURITY;
CREATE POLICY p ON sel FOR SELECT USING (id IN (SELECT id FROM sel));
CREATE POLICY u ON sel FOR UPDATE USING (true);
CREATE POLICY i ON sel FOR INSERT WITH CHECK (true);
CREATE POLICY d ON sel FOR DELETE USING (true);
CREATE TABLE upd (id int primary key, x int);
ALTER TABLE upd ENABLE ROW LEVEL SECURITY;
CREATE POLICY s ON upd FOR SELECT USING (true);
CREATE POLICY i ON upd FOR INSERT WITH CHECK (true);
CREATE POLICY p ON upd FOR UPDATE USING (id IN (SELECT u.id FROM upd u FOR UPDATE)) WITH CHECK (true);
CREATE TABLE ins (id int primary key, x int);
ALTER TABLE ins ENABLE ROW LEVEL SECURITY;
CREATE POLICY i ON ins FOR INSERT WITH CHECK (id IN (SELECT id FROM m1));
CREATE POLICY s ON ins FOR SELECT USING (true);
CREATE TABLE del (id int primary key, x int);
ALTER TABLE del ENABLE ROW LEVEL SECURITY;
CREATE POLICY i ON del FOR DELETE USING (id IN (SELECT id FROM m2));
CREATE POLICY s ON del FOR SELECT USING (true);
-- Only one of the two expressions has a subquery.
CREATE TABLE flg (id int primary key, x int);
ALTER TABLE flg ENABLE ROW LEVEL SECURITY;
CREATE POLICY a ON flg USING (true) WITH CHECK (id IN (SELECT id FROM flg));
CREATE TABLE flg2 (id int);
ALTER TABLE flg2 ENABLE ROW LEVEL SECURITY;
CREATE POLICY a ON flg2 USING (id IN (SELECT id FROM flg2)) WITH CHECK (true);
-- Policies for some roles.
CREATE TABLE rol (id int);
ALTER TABLE rol ENABLE ROW LEVEL SECURITY;
CREATE POLICY a ON rol TO staff USING (id IN (SELECT id FROM rol));
CREATE POLICY b ON rol TO bob USING (true);
-- A restrictive policy counts only with a permissive one.
CREATE TABLE rst (id int);
ALTER TABLE rst ENABLE ROW LEVEL SECURITY;
CREATE POLICY a ON rst AS RESTRICTIVE USING (id IN (SELECT id FROM rst));
CREATE TABLE rst2 (id int);
ALTER TABLE rst2 ENABLE ROW LEVEL SECURITY;
CREATE POLICY a ON rst2 AS RESTRICTIVE USING (id IN (SELECT id FROM rst2));
CREATE POLICY b ON rst2 USING (true);
-- Each policy gives a different error, so the order shows.
CREATE TABLE ord (id int);
ALTER TABLE ord ENABLE ROW LEVEL SECURITY;
CREATE POLICY a ON ord USING (id IN (SELECT id FROM m1));
CREATE POLICY b ON ord USING (id IN (SELECT id FROM rec));
-- Views.
CREATE VIEW v_rec AS SELECT * FROM rec;
CREATE VIEW v_simple AS SELECT * FROM simple;
CREATE VIEW v_denied AS SELECT * FROM denied;
CREATE VIEW v_where AS SELECT * FROM plain WHERE id IN (SELECT id FROM rec);
CREATE VIEW v_set AS SELECT id FROM rec UNION SELECT id FROM m1;
CREATE VIEW v_upd AS SELECT * FROM upd;
CREATE VIEW v_two AS SELECT * FROM v_rec;
-- A policy that reads its own table through a view.
CREATE TABLE thr (id int);
CREATE VIEW v_thr AS SELECT * FROM thr;
ALTER TABLE thr ENABLE ROW LEVEL SECURITY;
CREATE POLICY p ON thr USING (id IN (SELECT id FROM v_thr));
CREATE TABLE thf (id int);
CREATE VIEW v_thf AS SELECT * FROM thf;
ALTER TABLE thf ENABLE ROW LEVEL SECURITY;
ALTER TABLE thf FORCE ROW LEVEL SECURITY;
CREATE POLICY p ON thf USING (id IN (SELECT id FROM v_thf));
CREATE TABLE "Odd ""t" (id int);
ALTER TABLE "Odd ""t" ENABLE ROW LEVEL SECURITY;
CREATE POLICY p ON "Odd ""t" USING (id IN (SELECT o.id FROM "Odd ""t" o));
CREATE TABLE prt (id int) PARTITION BY RANGE (id);
CREATE TABLE prt1 PARTITION OF prt FOR VALUES FROM (0) TO (9);
ALTER TABLE prt ENABLE ROW LEVEL SECURITY;
CREATE POLICY p ON prt USING (id IN (SELECT id FROM prt));
CREATE MATERIALIZED VIEW mv AS SELECT 1 AS id;
-- INSTEAD OF triggers and rules.
CREATE VIEW v_trg AS SELECT * FROM rec;
RESET ROLE;
CREATE FUNCTION noop() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END';
CREATE TRIGGER t INSTEAD OF INSERT OR UPDATE OR DELETE ON v_trg FOR EACH ROW EXECUTE FUNCTION noop();
CREATE TABLE ruled (id int);
ALTER TABLE ruled ENABLE ROW LEVEL SECURITY;
CREATE POLICY p ON ruled USING (id IN (SELECT id FROM ruled));
CREATE RULE r AS ON INSERT TO ruled DO INSTEAD NOTHING;
CREATE RULE r2 AS ON UPDATE TO ruled DO ALSO NOTHING;
CREATE VIEW super_v AS SELECT * FROM rec;
-- Two views that read each other.
CREATE VIEW vr1 AS SELECT 1 AS id;
CREATE VIEW vr2 AS SELECT id FROM vr1;
CREATE OR REPLACE VIEW vr1 AS SELECT id FROM vr2;
GRANT ALL ON ALL TABLES IN SCHEMA public TO PUBLIC;
"#;

/// `security_invoker` is from PostgreSQL 15.
const SETUP_15: &str = r#"
SET ROLE owner1;
CREATE VIEW inv_rec WITH (security_invoker) AS SELECT * FROM rec;
CREATE VIEW inv_two AS SELECT * FROM inv_rec;
CREATE VIEW inv_upd WITH (security_invoker) AS SELECT * FROM upd;
CREATE VIEW inv_where WITH (security_invoker) AS SELECT * FROM plain WHERE id IN (SELECT id FROM rec);
CREATE TABLE thi (id int);
CREATE VIEW v_thi WITH (security_invoker) AS SELECT * FROM thi;
ALTER TABLE thi ENABLE ROW LEVEL SECURITY;
CREATE POLICY p ON thi USING (id IN (SELECT id FROM v_thi));
RESET ROLE;
GRANT ALL ON ALL TABLES IN SCHEMA public TO PUBLIC;
"#;

/// The statements, one on a line.
const STATEMENTS: &str = r#"
SELECT * FROM plain
SELECT * FROM simple
SELECT * FROM simple, denied
SELECT * FROM denied
SELECT * FROM forced
SELECT * FROM rec
SELECT count(*) FROM rec
SELECT * FROM ONLY rec AS q WHERE q.id = 1
TABLE rec
SELECT * FROM plain, m1
SELECT * FROM m2
SELECT * FROM m1 JOIN m2 USING (id)
SELECT * FROM rec, m1
SELECT * FROM m1, rec
SELECT (SELECT max(id) FROM rec)
SELECT 1 WHERE EXISTS (SELECT 1 FROM rec)
SELECT * FROM (SELECT * FROM rec) s
SELECT * FROM (SELECT * FROM simple) s, LATERAL (SELECT * FROM m1 WHERE m1.id = s.id) q
WITH c AS (SELECT * FROM rec) SELECT 1
WITH c AS (SELECT * FROM rec) SELECT * FROM m1, c
WITH RECURSIVE c AS (SELECT id FROM m1 UNION ALL SELECT id FROM c) SELECT * FROM c
SELECT id FROM rec UNION SELECT id FROM m1
SELECT id FROM m1 UNION SELECT id FROM rec ORDER BY 1
SELECT 1 FROM m1 WHERE EXISTS (SELECT 1 FROM rec)
SELECT (SELECT max(id) FROM m1) FROM plain WHERE id IN (SELECT id FROM rec)
SELECT 1 FROM plain WHERE id IN (SELECT id FROM rec) GROUP BY (SELECT max(id) FROM m1)
SELECT count(*) FROM plain HAVING (SELECT max(id) FROM rec) > 1 LIMIT (SELECT count(*) FROM m1)
SELECT count(*) FROM plain LIMIT (SELECT count(*) FROM m1) OFFSET (SELECT count(*) FROM rec)
SELECT * FROM plain p JOIN plain q ON p.id = (SELECT max(id) FROM rec) WHERE q.id = (SELECT max(id) FROM m1)
SELECT * FROM generate_series(1, (SELECT max(id) FROM rec)) g WHERE g = (SELECT max(id) FROM m1)
SELECT * FROM (VALUES ((SELECT max(id) FROM rec))) v(a) WHERE a = (SELECT max(id) FROM m1)
VALUES ((SELECT max(id) FROM rec))
VALUES ((SELECT max(id) FROM rec)), (1)
SELECT ARRAY(SELECT id FROM rec)
SELECT count(*) FILTER (WHERE id IN (SELECT id FROM rec)) FROM plain
SELECT sum(id) OVER (ORDER BY (SELECT max(id) FROM rec)) FROM plain
SELECT * FROM sel
SELECT * FROM upd
SELECT * FROM upd FOR UPDATE
SELECT * FROM upd FOR SHARE
SELECT * FROM upd u, plain p FOR UPDATE OF p
SELECT * FROM upd u, plain p FOR UPDATE OF u
SELECT * FROM (SELECT * FROM upd) s FOR UPDATE
SELECT * FROM (SELECT * FROM (SELECT * FROM upd) t) s FOR UPDATE OF s
SELECT * FROM (SELECT * FROM upd) s
SELECT * FROM v_upd
SELECT * FROM v_upd FOR UPDATE
WITH c AS (SELECT * FROM upd) SELECT * FROM c FOR UPDATE
SELECT * FROM ins
SELECT * FROM del
SELECT * FROM flg
SELECT * FROM flg2
SELECT * FROM rol
SELECT * FROM rst
SELECT * FROM rst2
SELECT * FROM ord
SELECT * FROM v_rec
SELECT * FROM v_two
SELECT * FROM v_simple
SELECT * FROM v_denied
SELECT * FROM v_where
SELECT * FROM v_set
SELECT * FROM thr
SELECT * FROM v_thr
SELECT * FROM thf
SELECT * FROM v_thf
SELECT * FROM "Odd ""t"
SELECT * FROM prt
SELECT * FROM prt1
SELECT * FROM mv
SELECT * FROM super_v
SELECT * FROM vr1
SELECT * FROM simple WHERE id IN (SELECT id FROM vr1)
INSERT INTO rec VALUES (1)
INSERT INTO rec VALUES (1) RETURNING id
INSERT INTO rec SELECT * FROM plain CROSS JOIN m1
INSERT INTO plain SELECT id FROM rec
INSERT INTO plain VALUES ((SELECT max(id) FROM rec))
INSERT INTO sel VALUES (1)
INSERT INTO sel VALUES (1) RETURNING 1
INSERT INTO sel VALUES (1) RETURNING id
INSERT INTO sel VALUES (1) RETURNING *
INSERT INTO sel VALUES (1) RETURNING sel
INSERT INTO sel VALUES (1) RETURNING (SELECT sel.id)
INSERT INTO sel VALUES (1) ON CONFLICT DO NOTHING
INSERT INTO sel VALUES (1) ON CONFLICT (id) DO NOTHING
INSERT INTO sel VALUES (1) ON CONFLICT ON CONSTRAINT sel_pkey DO NOTHING
INSERT INTO sel VALUES (1) ON CONFLICT (id) DO UPDATE SET x = 1
INSERT INTO upd VALUES (1)
INSERT INTO upd VALUES (1) RETURNING *
INSERT INTO upd VALUES (1) ON CONFLICT DO NOTHING
INSERT INTO upd VALUES (1) ON CONFLICT (id) DO UPDATE SET x = excluded.x
INSERT INTO ins VALUES (1)
INSERT INTO flg VALUES (1)
INSERT INTO flg2 VALUES (1)
INSERT INTO del VALUES (1)
INSERT INTO rst2 VALUES (1)
INSERT INTO v_rec VALUES (1)
INSERT INTO v_upd VALUES (1)
INSERT INTO v_upd VALUES (1) ON CONFLICT (id) DO UPDATE SET x = 1
INSERT INTO v_where VALUES (1)
INSERT INTO v_trg VALUES (1)
INSERT INTO v_trg SELECT * FROM rec
INSERT INTO ruled VALUES (1)
INSERT INTO prt VALUES (1)
UPDATE rec SET x = 1
UPDATE sel SET x = 1
UPDATE sel SET x = 1 WHERE true
UPDATE sel SET x = 1 WHERE id = 1
UPDATE sel SET x = x + 1
UPDATE sel SET x = 1 RETURNING id
UPDATE sel AS s SET x = 1 FROM plain WHERE plain.id = 1
UPDATE sel AS s SET x = 1 FROM plain WHERE plain.id = s.id
UPDATE sel SET x = (SELECT sel.id)
UPDATE upd SET x = 1
UPDATE ins SET x = 1
UPDATE del SET x = 1
UPDATE flg SET x = 1
UPDATE plain SET id = 1 FROM rec
UPDATE plain SET id = (SELECT max(id) FROM rec)
UPDATE plain SET id = 1 WHERE id IN (SELECT id FROM m1) RETURNING (SELECT max(id) FROM rec)
UPDATE v_rec SET x = 1
UPDATE v_two SET x = 1
UPDATE v_upd SET x = 1
UPDATE v_where SET id = 1
UPDATE v_trg SET x = 1
UPDATE ruled SET id = 1
DELETE FROM rec
DELETE FROM sel
DELETE FROM sel WHERE id = 1
DELETE FROM sel RETURNING 1
DELETE FROM sel RETURNING *
DELETE FROM del
DELETE FROM upd
DELETE FROM plain USING rec
DELETE FROM v_rec
DELETE FROM v_where
DELETE FROM v_trg
DELETE FROM super_v
WITH c AS (DELETE FROM rec RETURNING *) SELECT 1
WITH c AS (INSERT INTO sel VALUES (1) RETURNING id) SELECT * FROM c
WITH c AS (INSERT INTO sel VALUES (1)) SELECT 1
WITH c AS (SELECT * FROM m1) INSERT INTO rec SELECT id FROM c
WITH c AS (SELECT * FROM m1) DELETE FROM rec
EXPLAIN SELECT * FROM rec
CREATE TABLE zz AS SELECT * FROM rec
SELECT * INTO zz FROM rec
DECLARE c CURSOR FOR SELECT * FROM rec
SELECT * FROM pg_class, pg_roles
SELECT * FROM information_schema.tables
SELECT * FROM plain WHERE EXISTS (SELECT 1 FROM m1) FOR UPDATE
SELECT id FROM plain GROUP BY id, (SELECT max(id) FROM rec) HAVING (SELECT max(id) FROM m1) > 1
SELECT count(*) FROM plain, generate_series(1, (SELECT max(id) FROM rec)) GROUP BY (SELECT max(id) FROM m1)
INSERT INTO plain VALUES ((SELECT max(id) FROM rec)), ((SELECT max(id) FROM m1))
INSERT INTO sel (id) SELECT max(id) FROM plain ON CONFLICT (id) DO UPDATE SET x = (SELECT max(id) FROM rec) RETURNING (SELECT max(id) FROM m1)
SELECT * FROM (SELECT * FROM rec UNION SELECT * FROM rec) s
SELECT * FROM upd WHERE id IN (SELECT id FROM upd FOR UPDATE)
SELECT * FROM v_set, m2
SELECT * FROM plain TABLESAMPLE system ((SELECT max(id) FROM rec))
WITH RECURSIVE a AS (SELECT * FROM b), b AS (SELECT * FROM rec), c AS (SELECT * FROM m1) SELECT 1
WITH a AS (WITH b AS (SELECT * FROM m1) SELECT * FROM b) SELECT * FROM a, rec
SELECT id = ANY (SELECT id FROM rec), row(1, 2) = (SELECT 1, max(id) FROM m1) FROM plain
UPDATE v_two SET x = 1 WHERE id IN (SELECT id FROM m1)
INSERT INTO v_two VALUES (1) RETURNING *
UPDATE sel s SET x = 1 WHERE EXISTS (SELECT 1 FROM plain WHERE s.id = plain.id)
UPDATE sel s SET x = 1 WHERE EXISTS (SELECT 1 FROM plain s WHERE s.id = 1)
UPDATE sel SET (id, x) = (SELECT 1, 2)
DELETE FROM sel WHERE CURRENT OF nocursor
"#;

/// The statements that a later version added, or that read what
/// [`SETUP_15`] makes.
const LATER_STATEMENTS: [(TargetVersion, &str); 4] = [
    (
        TargetVersion::Pg15,
        r#"
SELECT * FROM inv_rec
SELECT * FROM inv_two
SELECT * FROM inv_upd
SELECT * FROM inv_upd FOR UPDATE
UPDATE inv_upd SET x = 1
UPDATE inv_where SET id = 1
DELETE FROM inv_where
SELECT * FROM thi
SELECT * FROM v_thi
MERGE INTO rec USING plain p ON true WHEN MATCHED THEN DELETE
MERGE INTO sel USING plain p ON true WHEN MATCHED THEN DELETE
MERGE INTO sel USING plain p ON sel.id = p.id WHEN MATCHED THEN DELETE
MERGE INTO sel USING plain p ON true WHEN MATCHED THEN DO NOTHING
MERGE INTO upd USING plain p ON true WHEN MATCHED THEN DELETE
MERGE INTO ins USING plain p ON true WHEN MATCHED THEN DELETE
MERGE INTO del USING plain p ON true WHEN NOT MATCHED THEN INSERT VALUES (1)
MERGE INTO flg USING plain p ON true WHEN NOT MATCHED THEN INSERT VALUES (1)
MERGE INTO plain p USING rec r ON p.id = r.id WHEN MATCHED THEN DELETE
MERGE INTO plain p USING plain q ON p.id = q.id WHEN MATCHED THEN UPDATE SET id = (SELECT max(id) FROM rec)
"#,
    ),
    (
        TargetVersion::Pg17,
        r#"
MERGE INTO sel USING plain p ON true WHEN NOT MATCHED THEN INSERT VALUES (1) RETURNING 1
MERGE INTO sel USING plain p ON true WHEN NOT MATCHED THEN INSERT VALUES (1) RETURNING sel.id
MERGE INTO v_rec USING plain p ON true WHEN MATCHED THEN DELETE
MERGE INTO v_where USING plain p ON true WHEN MATCHED THEN DELETE
MERGE INTO v_trg USING plain p ON true WHEN MATCHED THEN DELETE
"#,
    ),
    (
        TargetVersion::Pg18,
        r#"
INSERT INTO sel VALUES (1) RETURNING old.id
UPDATE sel SET x = 1 RETURNING new.x
DELETE FROM sel RETURNING WITH (OLD AS o) o.*
"#,
    ),
    (
        TargetVersion::Pg19,
        r#"
INSERT INTO upd VALUES (1) ON CONFLICT (id) DO SELECT RETURNING id
INSERT INTO upd VALUES (1) ON CONFLICT (id) DO SELECT FOR UPDATE RETURNING id
INSERT INTO sel VALUES (1) ON CONFLICT (id) DO SELECT RETURNING id
"#,
    ),
];

/// An answer in one line, to compare.
fn line(
    sqlstate: &str,
    message: &str,
    position: Option<u32>,
    detail: Option<&str>,
    hint: Option<&str>,
) -> String {
    format!("{sqlstate} {message} / {position:?} / {detail:?} / {hint:?}")
}

fn server_answer(client: &mut Client, sql: &str) -> String {
    let Err(error) = client.prepare(sql) else {
        return "ok".to_owned();
    };
    let error = error
        .as_db_error()
        .unwrap_or_else(|| panic!("{sql}: {error}"));
    let position = match error.position() {
        Some(postgres::error::ErrorPosition::Original(at)) => Some(*at),
        _ => None,
    };
    line(
        error.code().code(),
        error.message(),
        position,
        error.detail(),
        error.hint(),
    )
}

fn pgtk_answer(analyzer: &Analyzer<'_>, sql: &str) -> String {
    match analyzer.analyze_sql(sql, &[], &Session::new()) {
        Ok(_) => "ok".to_owned(),
        Err(AnalyzeError::Diagnostic(d)) => line(
            &d.sqlstate,
            &d.message,
            d.position,
            d.detail.as_deref(),
            d.hint.as_deref(),
        ),
        Err(other) => panic!("{sql}: {other}"),
    }
}

fn catalog_of(client: &mut Client, version: TargetVersion) -> Catalog {
    client.batch_execute(SETUP).expect("set up");
    if version >= TargetVersion::Pg15 {
        client.batch_execute(SETUP_15).expect("set up for 15");
    }
    pgtk_catalog::load(client)
        .expect("load the catalog")
        .catalog
}

fn diagnostic(catalog: &Catalog, settings: Settings, sql: &str) -> Diagnostic {
    match Analyzer::new(catalog, settings).analyze_sql(sql, &[], &Session::new()) {
        Err(AnalyzeError::Diagnostic(d)) => *d,
        Err(other) => panic!("{sql}: {other}"),
        Ok(_) => panic!("PostgreSQL rejects {sql:?}"),
    }
}

#[test]
fn the_errors_agree_with_the_server() {
    for version in VERSIONS {
        if version > GRAMMAR_VERSION {
            continue;
        }
        let server = Server::start_of(version.feature());
        let mut client =
            Client::connect(&server.create_database("policies"), NoTls).expect("connect");
        let catalog = catalog_of(&mut client, version);
        let later = LATER_STATEMENTS
            .iter()
            .filter(|(since, _)| *since <= version)
            .flat_map(|(_, statements)| statements.lines());
        let statements: Vec<&str> = STATEMENTS
            .lines()
            .chain(later)
            .filter(|sql| !sql.is_empty())
            .collect();

        let mut differences = String::new();
        let mut rejected = 0;
        for role in ROLES {
            for row_security in [true, false] {
                client
                    .batch_execute(&format!(
                        "RESET ROLE; SET ROLE {role}; SET row_security = {row_security}"
                    ))
                    .expect("set the role");
                let mut settings = Settings::new(&catalog, version, ["public"]).expect("settings");
                settings.role = catalog.role_named(role);
                assert!(settings.role.is_some(), "{role} is in the catalog");
                settings.row_security = row_security;
                let analyzer = Analyzer::new(&catalog, settings);
                for sql in &statements {
                    let expected = server_answer(&mut client, sql);
                    let answer = pgtk_answer(&analyzer, sql);
                    rejected += usize::from(expected != "ok");
                    if answer != expected {
                        writeln!(
                            differences,
                            "{role}, row_security {row_security}: {sql}\n  server: {expected}\n  pgtk:   {answer}"
                        )
                        .expect("write to a string");
                    }
                }
            }
        }
        assert!(
            differences.is_empty(),
            "PostgreSQL {}:\n{differences}",
            version.major()
        );
        assert!(rejected > 400, "only {rejected} statements were rejected");

        what_the_caller_leaves_out_gives_no_error(&catalog, version);
        an_error_says_which_relation_leads_to_the_table(&catalog, version);
    }
}

/// Without a role there is no check, whatever `row_security` is.
fn what_the_caller_leaves_out_gives_no_error(catalog: &Catalog, version: TargetVersion) {
    let mut settings = Settings::new(catalog, version, ["public"]).expect("settings");
    settings.row_security = false;
    let analyzer = Analyzer::new(catalog, settings);
    for sql in STATEMENTS.lines().filter(|sql| sql.contains("rec")) {
        let answer = pgtk_answer(&analyzer, sql);
        assert!(
            !answer.contains("infinite recursion detected in policy")
                && !answer.contains("row-level security"),
            "{sql}: {answer}"
        );
    }
}

/// The Explanation, which PostgreSQL does not give.
fn an_error_says_which_relation_leads_to_the_table(catalog: &Catalog, version: TargetVersion) {
    let mut settings = Settings::new(catalog, version, ["public"]).expect("settings");
    settings.role = catalog.role_named("alice");

    let sql = "SELECT * FROM plain, public.m1";
    let error = diagnostic(catalog, settings.clone(), sql);
    assert_eq!(error.sqlstate, "42P17");
    let label = error.explanation.primary_label().expect("a label");
    assert_eq!(&sql[label.span.clone()], "public.m1");
    assert_eq!(
        label.text,
        "a row-level security policy leads back to this table"
    );
    assert_eq!(
        error.explanation.notes,
        ["PostgreSQL reads these relations in turn: `m1`, then `m2`, then `m1`"]
    );

    settings.row_security = false;
    let sql = "SELECT * FROM plain, simple";
    let error = diagnostic(catalog, settings, sql);
    assert_eq!(error.sqlstate, "42501");
    let label = error.explanation.primary_label().expect("a label");
    assert_eq!(&sql[label.span.clone()], "simple");
    assert_eq!(label.text, "row-level security applies to this table");
    assert_eq!(
        error.explanation.notes,
        ["`row_security` is off, and the role `alice` does not bypass row-level security"]
    );
}
