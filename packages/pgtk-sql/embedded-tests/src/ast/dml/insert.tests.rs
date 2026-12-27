#[cfg(test)]
mod tests {
    use crate::ast::dml::insert::InsertStmt;

    #[test]
    fn parse_insert_qualified_table() {
        let lexed = crate::lex("INSERT INTO pg_catalog.foo VALUES (1)");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<InsertStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.table_name.object(), "foo");
        assert!(input.is_eof());
    }

    #[test]
    fn parse_insert_with_columns() {
        let lexed = crate::lex("INSERT INTO BOOLTBL1 (f1) VALUES (bool 't')");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<InsertStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.table_name.object(), "BOOLTBL1");
        assert!(stmt.rest.columns().is_some());
        assert_eq!(stmt.rest.columns().unwrap().len(), 1);
        assert!(input.is_eof());
    }

    /// An INSERT column-list target may carry an indirection chain —
    /// `f2[1]`, `f3.if1`, `a[1:5]` (Postgres `insert_column_item`).
    #[test]
    fn parse_insert_column_indirection() {
        for src in [
            "INSERT INTO t (f2[1], f2[2]) VALUES (1, 2)",
            "INSERT INTO t (f3.if1, f3.if2) VALUES (1, '{foo}')",
            "INSERT INTO t (a[1:5], b[1:1][1:2]) VALUES ('{1}', '{2}')",
        ] {
            let lexed = crate::lex(src);
            assert_eq!(lexed.errors().count(), 0, "lex errors in input");
            let mut input = lexed.input();
            crate::ast::test_support::parse_node::<InsertStmt>(&mut input)
                .unwrap_or_else(|e| panic!("parse {src:?}: {e}"));
            assert!(
                input.is_eof(),
                "parser cursor for {src:?}: {}",
                input.cursor()
            );
        }
    }

    #[test]
    fn parse_insert_multiple_columns() {
        let lexed = crate::lex("INSERT INTO BOOLTBL3 (d, b, o) VALUES ('true', true, 1)");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<InsertStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.rest.columns().unwrap().len(), 3);
    }

    #[test]
    fn parse_insert_without_columns() {
        let lexed = crate::lex("INSERT INTO booltbl4 VALUES (false, true, null)");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<InsertStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.rest.columns().is_none());
        assert!(stmt.rest.source().is_some());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_insert_default_values_returning() {
        let lexed = crate::lex("INSERT INTO t DEFAULT VALUES RETURNING *");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<InsertStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(matches!(stmt.rest, super::InsertRest::Default));
        assert!(stmt.returning.is_some());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_insert_select() {
        let lexed = crate::lex("INSERT INTO y SELECT generate_series(1, 10)");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<InsertStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.rest.source().is_some());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_insert_on_conflict_do_nothing() {
        let lexed = crate::lex("INSERT INTO t VALUES (1) ON CONFLICT (k) DO NOTHING");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<InsertStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.on_conflict.is_some());
        assert!(input.is_eof());
    }

    /// gram.y has the `index_elem` of CREATE INDEX in ON CONFLICT, and parse
    /// analysis refuses the order and the options.
    #[test]
    fn parse_insert_on_conflict_index_element() {
        for source in [
            "INSERT INTO t VALUES (1) ON CONFLICT (k ASC) DO NOTHING",
            "INSERT INTO t VALUES (1) ON CONFLICT (k NULLS LAST, l DESC NULLS FIRST) DO NOTHING",
            "INSERT INTO t VALUES (1) ON CONFLICT (k COLLATE \"C\" s.text_ops (a = 1)) DO NOTHING",
        ] {
            let lexed = crate::lex(source);
            let mut input = lexed.input();
            crate::ast::test_support::parse_node::<InsertStmt>(&mut input)
                .unwrap_or_else(|error| panic!("{source}: {error}"));
            assert!(input.is_eof(), "{source}");
        }
    }

    #[test]
    fn parse_insert_on_conflict_do_update() {
        let lexed = crate::lex(
            "INSERT INTO t VALUES (1) ON CONFLICT (k) DO UPDATE SET v = 'updated'",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<InsertStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.on_conflict.is_some());
        assert!(input.is_eof());
    }

    /// `ON CONFLICT ON CONSTRAINT name DO …` — the arbiter-by-constraint form
    /// of `opt_conf_expr` (gram.y `ON CONSTRAINT name`). Distinct from the
    /// `( index_params )` form.
    #[test]
    fn parse_insert_on_conflict_on_constraint_do_nothing() {
        let lexed = crate::lex(
            "INSERT INTO t VALUES (1) ON CONFLICT ON CONSTRAINT t_pkey DO NOTHING",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<InsertStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.on_conflict.is_some());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_insert_on_conflict_on_constraint_do_update() {
        let lexed = crate::lex(
            "INSERT INTO t VALUES (1) ON CONFLICT ON CONSTRAINT t_pkey DO UPDATE SET v = 'x'",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<InsertStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.on_conflict.is_some());
        assert!(input.is_eof());
    }

    /// Added in 19: `ON CONFLICT opt_conf_expr DO SELECT
    /// opt_for_locking_strength where_clause` (gram.y b73d13c:12580,
    /// `opt_for_locking_strength` 13826; research PostgreSQL 19, "Changes to
    /// existing statements", commit 88327092f).
    #[cfg(feature = "since-pg19")]
    #[test]
    fn on_conflict_do_select_from_19() {
        crate::ast::test_support::check_statement_forms(
            &[
                "INSERT INTO t VALUES (1) ON CONFLICT (id) DO SELECT RETURNING *",
                "INSERT INTO t VALUES (1) ON CONFLICT (id) DO SELECT FOR UPDATE RETURNING *",
                "INSERT INTO t VALUES (1) ON CONFLICT (id) DO SELECT FOR NO KEY UPDATE WHERE t.a > 0 RETURNING *",
                "INSERT INTO t VALUES (1) ON CONFLICT DO SELECT FOR KEY SHARE",
                "INSERT INTO t VALUES (1) ON CONFLICT ON CONSTRAINT c DO SELECT FOR SHARE WHERE true",
                "WITH x AS (INSERT INTO t VALUES (1) ON CONFLICT DO SELECT RETURNING *) SELECT * FROM x",
            ],
            &[
                "INSERT INTO t VALUES (1) ON CONFLICT (id) DO SELECT FOR UPDATE OF t",
                "INSERT INTO t VALUES (1) ON CONFLICT (id) DO SELECT FOR UPDATE NOWAIT",
                "INSERT INTO t VALUES (1) ON CONFLICT (id) DO SELECT *",
                "INSERT INTO t VALUES (1) ON CONFLICT (id) DO SELECT FOR READ ONLY",
                "INSERT INTO t VALUES (1) ON CONFLICT (id) DO SELECT WHERE a FOR UPDATE",
            ],
        );
    }

    /// Before 19 there is no `DO SELECT` (the same research entry).
    #[cfg(not(feature = "since-pg19"))]
    #[test]
    fn reject_on_conflict_do_select_before_19() {
        crate::ast::test_support::check_statement_forms(
            &["INSERT INTO t VALUES (1) ON CONFLICT (id) DO NOTHING"],
            &[
                "INSERT INTO t VALUES (1) ON CONFLICT (id) DO SELECT RETURNING *",
                "INSERT INTO t VALUES (1) ON CONFLICT DO SELECT FOR UPDATE",
            ],
        );
    }
}
