#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::test_support::*;

    #[test]
    fn parse_vacuum_full() {
        let lexed = crate::lex("VACUUM (FULL) tbl");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<VacuumStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.options().is_some());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_vacuum_full_freeze() {
        let lexed = crate::lex("VACUUM (FULL, FREEZE) tbl");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<VacuumStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_vacuum_parallel_value() {
        let lexed = crate::lex("VACUUM (PARALLEL 2) tbl");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<VacuumStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn vacuum_bare_is_modelled() {
        let stmt = parse_stmt::<VacuumStmt>("VACUUM");
        let stmt = stmt.ast();
        assert!(!stmt.full());
        assert!(!stmt.freeze());
        assert!(!stmt.verbose());
        assert!(!stmt.analyze());
        assert!(stmt.options().is_none());
        assert!(stmt.relations.is_none());
        reparse_stable::<VacuumStmt>("VACUUM");
    }

    #[test]
    fn vacuum_full_legacy_roundtrips() {
        let stmt = parse_stmt::<VacuumStmt>("VACUUM FULL vactst");
        let stmt = stmt.ast();
        assert!(stmt.full());
        reparse_stable::<VacuumStmt>("VACUUM FULL vactst");
    }

    #[test]
    fn vacuum_full_analyze_roundtrips() {
        let stmt = parse_stmt::<VacuumStmt>("VACUUM ANALYZE vacparted");
        let stmt = stmt.ast();
        assert!(stmt.analyze());
        reparse_stable::<VacuumStmt>("VACUUM ANALYZE vacparted");
    }

    #[test]
    fn vacuum_full_freeze_legacy_roundtrips() {
        reparse_stable::<VacuumStmt>("VACUUM FULL FREEZE vactst");
    }

    #[test]
    fn vacuum_verbose_analyze_roundtrips() {
        reparse_stable::<VacuumStmt>("VACUUM VERBOSE ANALYZE vactst");
    }

    #[test]
    fn vacuum_analyze_columns_roundtrips() {
        let stmt = parse_stmt::<VacuumStmt>("VACUUM ANALYZE vacparted(a, b, a)");
        let stmt = stmt.ast();
        assert_eq!(stmt.relations.as_ref().unwrap().len(), 1);
        reparse_stable::<VacuumStmt>("VACUUM ANALYZE vacparted(a, b, a)");
    }

    #[test]
    fn vacuum_multi_targets_roundtrips() {
        let stmt = parse_stmt::<VacuumStmt>("VACUUM ANALYZE vactst, vacparted (a)");
        let stmt = stmt.ast();
        assert_eq!(stmt.relations.as_ref().unwrap().len(), 2);
        reparse_stable::<VacuumStmt>("VACUUM ANALYZE vactst, vacparted (a)");
    }

    #[test]
    fn vacuum_options_with_target_roundtrips() {
        let stmt = parse_stmt::<VacuumStmt>("VACUUM (FULL, FREEZE) vactst");
        let stmt = stmt.ast();
        assert!(stmt.options().is_some());
        assert!(stmt.relations.is_some());
        reparse_stable::<VacuumStmt>("VACUUM (FULL, FREEZE) vactst");
    }

    #[test]
    fn vacuum_parallel_option_with_value_roundtrips() {
        reparse_stable::<VacuumStmt>("VACUUM (PARALLEL 2) pvactst");
    }

    // `VACUUM` and `ANALYZE` share gram.y `vacuum_relation`, whose relation is
    // a `qualified_name` before 18 and a `relation_expr` from 18. The relation
    // therefore holds its own node in every target version, and that node
    // carries the gates for the two shapes 18 adds; the shared `RelationExpr`
    // cannot, because `ONLY t` and `t *` are legal in 14 everywhere else it
    // appears (issue #93).
    #[test]
    fn vacuum_relation_holds_its_own_relation_name() {
        let stmt = parse_stmt::<VacuumStmt>("VACUUM s.t (a, b)");
        let stmt = stmt.ast();
        let relations = stmt.relations.as_ref().expect("one relation");
        assert_eq!(relations.len(), 1);
        let name: &VacuumRelationName = &relations.first().name;
        assert!(matches!(name, VacuumRelationName::Named(_)));
        assert!(!name.is_only());
        assert_eq!(relations.first().relation_name().object(), "t");
    }

    /// Whether `src` parses as one complete statement.
    fn statement_parses(src: &str) -> bool {
        let lexed = crate::lex(src);
        if lexed.errors().count() > 0 {
            return false;
        }
        let mut input = lexed.input();
        crate::ast::Statement::parse(&mut input).is_ok() && input.is_eof()
    }

    // Added in 18: `vacuum_relation: relation_expr opt_name_list`
    // (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18,
    // item 9).
    #[cfg(feature = "since-pg18")]
    #[test]
    fn vacuum_relation_expr_of_18() {
        let stmt = parse_stmt::<VacuumStmt>("VACUUM (ANALYZE) ONLY s.t (a, b), u *");
        let stmt = stmt.ast();
        let relations = stmt.relations.as_ref().unwrap();
        assert_eq!(relations.len(), 2);
        assert!(relations.first().name.is_only());
        assert_eq!(relations.first().relation_name().object(), "t");
        assert!(!relations.last().name.is_only());
        for src in ["VACUUM ONLY t", "VACUUM FULL ONLY (t)", "VACUUM t *"] {
            reparse_stable::<VacuumStmt>(src);
        }
        assert!(!statement_parses("VACUUM ONLY t *"));
    }

    #[cfg(not(feature = "since-pg18"))]
    #[test]
    fn vacuum_relation_expr_is_rejected_before_18() {
        for src in ["VACUUM ONLY t", "VACUUM t *", "VACUUM FULL ONLY (t)"] {
            assert!(!statement_parses(src), "{src:?} must not parse before 18");
        }
    }
}
