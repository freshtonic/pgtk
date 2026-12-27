#[cfg(test)]
mod tests {
    use recursa::Parse;

    use super::*;
    use crate::ast::test_support::*;

    #[test]
    fn parse_create_operator_custom_op() {
        let lexed = crate::lex(
            "CREATE OPERATOR @-@ ( leftarg = int4, rightarg = int4, procedure = int4mi )",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<CreateOperatorStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_drop_operator_custom_op() {
        let lexed = crate::lex("DROP OPERATOR ===(bigint, bigint)");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<DropOperatorStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_operator_custom_op() {
        let lexed = crate::lex(
            "ALTER OPERATOR @+@(int4, int4) OWNER TO regress_alter_generic_user2",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterOperatorStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_operator_commutator_custom_op() {
        // From `create_operator.sql`: `COMMUTATOR = ===` on a CREATE OPERATOR
        // body. The RHS of the `=` is itself a custom operator.
        let lexed = crate::lex(
            "CREATE OPERATOR === (\
                 LEFTARG = boolean,\
                 RIGHTARG = boolean,\
                 PROCEDURE = fn_op2,\
                 COMMUTATOR = ===,\
                 NEGATOR = !==\
             )",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<CreateOperatorStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_operator_set_commutator_custom_op() {
        // From `alter_operator.sql`: `SET (COMMUTATOR = ====)` — the RHS is
        // a 4-char custom op (`====`) which lexes as `CustomOp`.
        let lexed = crate::lex("ALTER OPERATOR === (boolean, real) SET (COMMUTATOR = ====)");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterOperatorStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_operator_set_negator_at_eq() {
        // `SET (COMMUTATOR = @=)` — `@=` is a 2-char custom op starting with `@`.
        let lexed = crate::lex("ALTER OPERATOR === (boolean, real) SET (COMMUTATOR = @=)");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterOperatorStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_operator_single_char() {
        let lexed = crate::lex(
            "CREATE OPERATOR = (procedure = int8alias1eq, leftarg = int8alias1, rightarg = int8alias1)",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<CreateOperatorStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_drop_operator_single_char() {
        let lexed = crate::lex("DROP OPERATOR <|(bigint, bigint)");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<DropOperatorStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_operator_family_basic() {
        let lexed = crate::lex("CREATE OPERATOR FAMILY my_family USING hash");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateOperatorFamilyStmt>(&mut input)
            .unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.name.object(), "my_family");
        assert_eq!(stmt.access_method.text(), "hash");
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_operator_class_storage_only() {
        let lexed = crate::lex(
            "CREATE OPERATOR CLASS alt_opc1 FOR TYPE uuid USING hash AS STORAGE uuid",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateOperatorClassStmt>(&mut input)
            .unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.name.object(), "alt_opc1");
        assert!(!stmt.default);
        assert!(stmt.family.is_none());
        assert_eq!(stmt.items.iter().count(), 1);
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_operator_class_default_with_family() {
        let lexed = crate::lex(
            "CREATE OPERATOR CLASS my_ops DEFAULT FOR TYPE int4 USING btree \
             FAMILY my_fam AS OPERATOR 1 < , OPERATOR 3 = , FUNCTION 1 my_cmp(int4, int4)",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateOperatorClassStmt>(&mut input)
            .unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.default);
        assert!(stmt.family.is_some());
        assert_eq!(stmt.items.iter().count(), 3);
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_operator_family_add() {
        let lexed = crate::lex(
            "ALTER OPERATOR FAMILY alt_opf17 USING btree ADD \
             OPERATOR 1 < (int4, int4), FUNCTION 1 btint4cmp(int4, int4)",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterOperatorFamilyStmt>(&mut input)
            .unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_operator_family_drop() {
        let lexed = crate::lex(
            "ALTER OPERATOR FAMILY alt_opf11 USING gist DROP OPERATOR 1 (int4, int4)",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterOperatorFamilyStmt>(&mut input)
            .unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_operator_family_rename() {
        let lexed = crate::lex("ALTER OPERATOR FAMILY alt_opf1 USING hash RENAME TO alt_opf3");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterOperatorFamilyStmt>(&mut input)
            .unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_operator_family_owner() {
        let lexed = crate::lex(
            "ALTER OPERATOR FAMILY alt_opf1 USING hash OWNER TO regress_alter_generic_user1",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterOperatorFamilyStmt>(&mut input)
            .unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_operator_family_set_schema() {
        let lexed = crate::lex("ALTER OPERATOR FAMILY alt_opf2 USING hash SET SCHEMA alt_nsp2");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterOperatorFamilyStmt>(&mut input)
            .unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_operator_family_add_order_by() {
        // `OPERATOR n any_op FOR ORDER BY family_name` — the ordering-operator
        // arm of opclass_purpose.
        let lexed = crate::lex(
            "ALTER OPERATOR FAMILY alt_opf10 USING btree ADD \
             OPERATOR 1 < (int4, int4) FOR ORDER BY some_family",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterOperatorFamilyStmt>(&mut input)
            .unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_drop_operator_class_basic() {
        let lexed = crate::lex("DROP OPERATOR CLASS my_ops USING btree CASCADE");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<DropOperatorClassStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.name.object(), "my_ops");
        assert_eq!(stmt.access_method.text(), "btree");
        assert!(stmt.if_exists.is_none());
        assert!(stmt.behavior.is_some());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_drop_operator_family_if_exists() {
        let lexed = crate::lex("DROP OPERATOR FAMILY IF EXISTS my_family USING hash RESTRICT");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<DropOperatorFamilyStmt>(&mut input)
            .unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.if_exists.is_some());
        assert!(stmt.behavior.is_some());
        assert!(input.is_eof());
    }

    // Removed in 18: `opt_recheck` is gone from `opclass_item`
    // (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18,
    // "Removed or changed syntax"; commit 7da1bdc2c2f).
    #[cfg(not(feature = "since-pg18"))]
    #[test]
    fn parse_create_operator_class_recheck_modifier() {
        // Legacy `RECHECK` modifier on opclass operator items — PostgreSQL 14
        // to 17 accept it for old-dump portability (no-op since 8.4) and we
        // round-trip it.
        let lexed = crate::lex(
            "CREATE OPERATOR CLASS legacy_ops FOR TYPE int4 USING gist AS \
             OPERATOR 1 < RECHECK, STORAGE int4",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateOperatorClassStmt>(&mut input)
            .unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.items.iter().count(), 2);
        assert!(input.is_eof());
    }

    // `ALTER OPERATOR ... SET` holds gram.y's own `operator_def_list`, not the
    // shared `def_list`, in every target version. The value that 17 makes
    // optional is therefore a shape of `OperatorDefElem` and carries the
    // version gate (issue #93; REL_17_11 gram.y 10244, 10248).
    #[test]
    fn alter_operator_set_holds_an_operator_def_list() {
        let stmt = parse_stmt::<AlterOperatorStmt>("ALTER OPERATOR === (int, int) SET (RESTRICT = x)");
        let stmt = stmt.ast();
        let AlterOperatorAction::SetOptions(action) = &stmt.action else {
            panic!("expected SET (...), got {:?}", stmt.action);
        };
        let options: &OperatorDefList = &action.options;
        assert_eq!(options.items.iter().count(), 1);
        assert_eq!(options.items.first().name.text(), "RESTRICT");
    }

    // The 17 shape: one `operator_def_elem` with no value at all (issue #93;
    // REL_17_11 gram.y 10252 `operator_def_elem: ColLabel`).
    #[cfg(feature = "since-pg17")]
    #[test]
    fn operator_def_elem_holds_no_value_from_17() {
        let stmt = parse_stmt::<AlterOperatorStmt>("ALTER OPERATOR === (int, int) SET (MERGES)");
        let stmt = stmt.ast();
        let AlterOperatorAction::SetOptions(action) = &stmt.action else {
            panic!("expected SET (...), got {:?}", stmt.action);
        };
        assert_eq!(action.options.items.first().name.text(), "MERGES");
        assert!(action.options.items.first().value.is_none());
        reparse_stable::<AlterOperatorStmt>("ALTER OPERATOR === (int, int) SET (MERGES)");
    }

    // An `ALTER OPERATOR ... SET` option with no value is added in 17: research,
    // PostgreSQL 17, "Changes to existing statements" (REL_17_11 gram.y 10252).
    #[cfg(feature = "since-pg17")]
    #[test]
    fn alter_operator_set_option_without_a_value() {
        assert_statements_parse(&[
            "ALTER OPERATOR === (int, int) SET (HASHES, MERGES)",
            "ALTER OPERATOR === (int, int) SET (HASHES)",
        ]);
    }

    // Added in 17, so rejected before 17: see
    // `alter_operator_set_option_without_a_value`.
    #[cfg(not(feature = "since-pg17"))]
    #[test]
    fn alter_operator_set_option_without_a_value_is_rejected_before_17() {
        assert_statements_rejected(&[
            "ALTER OPERATOR === (int, int) SET (HASHES, MERGES)",
            "ALTER OPERATOR === (int, int) SET (RESTRICT = x, HASHES)",
        ]);
        assert_statements_parse(&["ALTER OPERATOR === (int, int) SET (RESTRICT = x, JOIN = NONE)"]);
    }

    /// Whether `src` parses as one complete statement.
    #[cfg(feature = "since-pg18")]
    fn statement_parses(src: &str) -> bool {
        let lexed = crate::lex(src);
        if lexed.errors().count() > 0 {
            return false;
        }
        let mut input = lexed.input();
        crate::ast::Statement::parse(&mut input).is_ok() && input.is_eof()
    }

    // Removed in 18: `RECHECK` is a syntax error, and `recheck` is an ordinary
    // name (docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 18,
    // "Removed or changed syntax" and "Keywords"; commit 7da1bdc2c2f).
    #[cfg(feature = "since-pg18")]
    #[test]
    fn opclass_recheck_is_rejected_from_18() {
        for src in [
            "CREATE OPERATOR CLASS c FOR TYPE int4 USING gist AS OPERATOR 1 < RECHECK",
            "CREATE OPERATOR CLASS c FOR TYPE int4 USING btree AS OPERATOR 1 < (int4, int4) RECHECK",
            "CREATE OPERATOR CLASS c FOR TYPE int4 USING gist AS OPERATOR 1 < FOR SEARCH RECHECK",
            "ALTER OPERATOR FAMILY f USING btree ADD OPERATOR 1 < RECHECK",
        ] {
            assert!(!statement_parses(src), "{src:?} must not parse from 18");
        }
        assert!(statement_parses(
            "CREATE OPERATOR CLASS c FOR TYPE int4 USING gist AS OPERATOR 1 <, STORAGE int4"
        ));
        assert!(statement_parses("CREATE TABLE recheck (recheck int)"));
    }

    // Each type here is a gram.y `Typename`, which takes type modifiers, a
    // time zone and array bounds: issue #226.
    #[test]
    fn ddl_takes_a_full_type_name() {
        for src in [
            "CREATE OPERATOR CLASS c FOR TYPE int4[] USING btree AS OPERATOR 1 <, STORAGE text[]",
            "ALTER OPERATOR FAMILY f USING btree ADD OPERATOR 1 < (int4[], timestamp with time zone)",
            "DROP OPERATOR === (int4[], numeric(10, 2))",
            "DROP OPERATOR === (NONE, int4[])",
            "DROP AGGREGATE a (int4[], timestamp with time zone)",
            "CREATE CAST (int4[] AS timestamp with time zone) WITHOUT FUNCTION",
            "DROP CAST (int4[] AS varchar(4)[])",
            "COMMENT ON CAST (int4[] AS text ARRAY[4]) IS 'c'",
            "COMMENT ON TRANSFORM FOR int4[] LANGUAGE l IS 'c'",
            "CREATE TRANSFORM FOR int4[] LANGUAGE l (FROM SQL WITH FUNCTION f(internal))",
            "DROP TRANSFORM FOR int4[] LANGUAGE l",
        ] {
            assert!(statement_parses(src), "{src:?} must parse");
        }
    }
}
