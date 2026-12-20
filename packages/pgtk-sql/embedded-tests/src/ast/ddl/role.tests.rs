#[cfg(test)]
mod tests {
    use recursa::Parse;

    use super::*;
    use crate::ast::test_support::*;

    #[test]
    fn parse_create_group() {
        let lexed = crate::lex("CREATE GROUP g1");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<CreateGroupStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_group_with_users() {
        let lexed = crate::lex("CREATE GROUP g1 WITH USER u1, u2");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<CreateGroupStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_group_add_user() {
        let lexed = crate::lex("ALTER GROUP g1 ADD USER u1");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterGroupStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_group_drop_user() {
        let lexed = crate::lex("ALTER GROUP g1 DROP USER u1");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterGroupStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_role_plain() {
        let lexed = crate::lex("CREATE ROLE alice");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.name.text(), "alice");
        assert!(stmt.options.is_empty());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_role_with_attributes() {
        let lexed = crate::lex(
            "CREATE ROLE alice WITH SUPERUSER CREATEDB CREATEROLE NOINHERIT \
             REPLICATION BYPASSRLS LOGIN",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.options.len(), 7);
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_role_negated_attributes() {
        let lexed = crate::lex(
            "CREATE ROLE alice NOSUPERUSER NOCREATEDB NOCREATEROLE NOLOGIN \
             NOREPLICATION NOBYPASSRLS",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.options.len(), 6);
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_role_password() {
        let lexed = crate::lex("CREATE ROLE alice PASSWORD 'secret'");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.options.len(), 1);
        assert!(matches!(
            stmt.options.first().unwrap(),
            CreateRoleOption::Password(_),
        ));
        assert!(input.is_eof());
    }

    #[test]
    fn encrypted_password_takes_no_null() {
        // gram.y `AlterOptRoleElem` takes `NULL` only after a plain
        // `PASSWORD` (issue #53).
        let lexed = crate::lex("CREATE ROLE alice PASSWORD NULL");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.options.len(), 1);
        assert!(input.is_eof());

        let lexed = crate::lex("CREATE ROLE alice ENCRYPTED PASSWORD NULL");
        let mut input = lexed.input();
        assert!(
            crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).is_err(),
            "ENCRYPTED PASSWORD NULL must be rejected"
        );
    }

    #[test]
    fn parse_create_role_connection_limit() {
        let lexed = crate::lex("CREATE ROLE alice CONNECTION LIMIT 5");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.options.len(), 1);
        assert!(matches!(
            stmt.options.first().unwrap(),
            CreateRoleOption::ConnectionLimit(_),
        ));
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_role_valid_until() {
        let lexed = crate::lex("CREATE ROLE alice VALID UNTIL '2030-01-01'");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(matches!(
            stmt.options.first().unwrap(),
            CreateRoleOption::ValidUntil(_),
        ));
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_role_in_role() {
        let lexed = crate::lex("CREATE ROLE bob IN ROLE alice, charlie");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(matches!(
            stmt.options.first().unwrap(),
            CreateRoleOption::InRole(_),
        ));
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_role_admin() {
        let lexed = crate::lex("CREATE ROLE bob ADMIN alice, charlie");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(matches!(
            stmt.options.first().unwrap(),
            CreateRoleOption::Admin(_),
        ));
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_role_sysid() {
        let lexed = crate::lex("CREATE ROLE bob SYSID 12345");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(matches!(
            stmt.options.first().unwrap(),
            CreateRoleOption::SysId(_),
        ));
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_user_with_login() {
        let lexed = crate::lex("CREATE USER alice WITH NOLOGIN");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateUserStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.name.text(), "alice");
        assert_eq!(stmt.options.len(), 1);
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_group_role_members() {
        let lexed = crate::lex("CREATE GROUP g1 ROLE alice, bob");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateGroupStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(matches!(
            stmt.options.first().unwrap(),
            CreateRoleOption::Role(_),
        ));
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_group_user_members() {
        let lexed = crate::lex("CREATE GROUP g1 WITH USER u1, u2");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateGroupStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(matches!(
            stmt.options.first().unwrap(),
            CreateRoleOption::User(_),
        ));
        assert!(input.is_eof());
    }

    #[test]
    fn parse_drop_group() {
        let lexed = crate::lex("DROP GROUP g1");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<DropGroupStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.roles.len(), 1);
        assert!(input.is_eof());
    }

    #[test]
    fn parse_drop_role_if_exists_multi() {
        let lexed = crate::lex("DROP ROLE IF EXISTS a, b, c");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<DropRoleStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.if_exists.is_some());
        assert_eq!(stmt.roles.len(), 3);
    }

    /// Parses `arg` as the `def_arg` of a `CREATE OPERATOR` definition list.
    fn def_arg(
        arg: &str,
    ) -> crate::ast::test_support::Found<'static, DefArg<'static>> {
        let src: &'static str =
            Box::leak(format!("CREATE OPERATOR === (commutator = {arg})").into_boxed_str());
        crate::ast::test_support::parse_stmt::<DefArg>(src)
    }

    #[test]
    fn parse_def_arg_custom_op() {
        // The smallest reproducer: a `def_arg` value that is a 3-char custom
        // operator. Used as the RHS of `COMMUTATOR =` etc.
        // A `def_arg` is the value of a definition list item.
        let _arg_parsed = def_arg("===");
        let _arg = _arg_parsed.ast();
    }

    #[test]
    fn parse_def_arg_at_eq() {
        // A `def_arg` is the value of a definition list item.
        let _arg_parsed = def_arg("@=");
        let _arg = _arg_parsed.ast();
    }

    #[test]
    fn parse_def_arg_bang_eq_eq() {
        // A `def_arg` is the value of a definition list item.
        let _arg_parsed = def_arg("!==");
        let _arg = _arg_parsed.ast();
    }

    #[test]
    fn parse_def_arg_signed_numeric_still_parses_as_numeric() {
        // Regression: `Numeric` and `QualOp` share `+`/`-` as a leading
        // token. `Numeric` is declared first so a signed integer must still
        // win — `+1` and `-2` are common `def_arg` values (`default = -1`,
        // `internallength = +24`) and must not silently demote to QualOp.
        // A `def_arg` is the value of a definition list item.
        let arg_parsed = def_arg("+1");
        let arg = arg_parsed.ast();
        assert!(
            matches!(arg, DefArg::Numeric(_)),
            "expected Numeric for `+1`, got {arg:?}"
        );

        let arg_parsed = def_arg("-2");
        let arg = arg_parsed.ast();
        assert!(
            matches!(arg, DefArg::Numeric(_)),
            "expected Numeric for `-2`, got {arg:?}"
        );
    }

    /// gram.y takes `Iconst` and `SignedIconst` only from an `ICONST` token,
    /// and the scanner makes an `FCONST` from an integer that does not fit in
    /// `int32` (REL_17_11 scan.l 1370). So these positions reject such a
    /// value, and the positions that take `NumericOnly`, `AexprConst` or an
    /// expression accept it. Issue #88.
    #[test]
    fn iconst_rejects_an_integer_above_int32() {
        crate::ast::test_support::check_statement_forms(
            &[
                "CREATE ROLE r SYSID 2147483647",
                "CREATE ROLE r CONNECTION LIMIT -1",
                "SELECT 3000000000",
                "SET x = -3000000000",
                "CREATE SEQUENCE s START 3000000000",
                "SELECT 1 LIMIT 3000000000",
                "SELECT 1 OFFSET 3000000000 ROWS",
                "SELECT 1::numeric(3000000000)",
                "SELECT 1::int[2147483647]",
                "FETCH 2147483647 FROM c",
            ],
            &[
                "CREATE ROLE r SYSID 3000000000",
                "CREATE ROLE r CONNECTION LIMIT 3000000000",
                "ALTER TABLE t ALTER c SET STATISTICS 3000000000",
                "SELECT 1::int[3000000000]",
                "SELECT current_time(3000000000)",
                "CREATE OPERATOR CLASS c FOR TYPE int USING btree AS OPERATOR 3000000000 <",
                "FETCH 3000000000 FROM c",
                "MOVE -3000000000 FROM c",
                "SET TIME ZONE INTERVAL(3000000000) '1'",
            ],
        );
    }
}
