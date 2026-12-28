#[cfg(test)]
mod tests {
    use recursa::Parse;

    use super::*;
    use crate::ast::test_support::*;

    #[test]
    fn parse_create_extension_plain() {
        let lexed = crate::lex("CREATE EXTENSION hstore");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateExtensionStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.name.text(), "hstore");
        assert!(stmt.if_not_exists.is_none());
        assert!(stmt.options.is_empty());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_create_extension_if_not_exists_with_options() {
        let lexed = crate::lex("CREATE EXTENSION IF NOT EXISTS hstore WITH SCHEMA public VERSION '1.6' CASCADE");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<CreateExtensionStmt>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.if_not_exists.is_some());
        assert_eq!(stmt.options.len(), 3);
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_extension_update() {
        let lexed = crate::lex("ALTER EXTENSION my_ext UPDATE TO '1.1'");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterExtensionStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_extension_update_no_to() {
        let lexed = crate::lex("ALTER EXTENSION my_ext UPDATE");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterExtensionStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_extension_set_schema() {
        let lexed = crate::lex("ALTER EXTENSION my_ext SET SCHEMA new_schema");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterExtensionStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn parse_alter_extension_add_table() {
        let lexed = crate::lex("ALTER EXTENSION my_ext ADD TABLE my_table");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let _stmt_parsed = crate::ast::test_support::parse_node::<AlterExtensionStmt>(&mut input).unwrap();
        let _stmt = _stmt_parsed.ast();
        assert!(input.is_eof());
    }

    #[test]
    fn alter_extension_add_and_drop_take_every_object_kind() {
        macro_rules! check {
            ($($object:literal => $variant:ident),* $(,)?) => {
                $(
                    let sql = concat!("ALTER EXTENSION e ADD ", $object);
                    let stmt = parse_stmt::<AlterExtensionStmt>(sql);
                    let AlterExtensionAction::Add(add) = &stmt.ast().action else {
                        panic!("an ADD action: {sql}");
                    };
                    assert!(matches!(add.member, AlterExtensionMember::$variant(_)), "{sql}");
                    reparse_stable::<AlterExtensionStmt>(sql);

                    let sql = concat!("ALTER EXTENSION e DROP ", $object);
                    let stmt = parse_stmt::<AlterExtensionStmt>(sql);
                    let AlterExtensionAction::Drop(drop) = &stmt.ast().action else {
                        panic!("a DROP action: {sql}");
                    };
                    assert!(matches!(drop.member, AlterExtensionMember::$variant(_)), "{sql}");
                    reparse_stable::<AlterExtensionStmt>(sql);
                )*
            };
        }
        check! {
            "PROCEDURAL LANGUAGE l" => Language,
            "MATERIALIZED VIEW s.v" => AnyName,
            "SCHEMA s" => Name,
            "TYPE s.t" => Type,
            "DOMAIN s.d" => Domain,
            "AGGREGATE a(int4)" => Aggregate,
            "AGGREGATE a(*)" => Aggregate,
            "FUNCTION s.f(int4, text)" => Function,
            "FUNCTION f" => Function,
            "PROCEDURE p(int4)" => Procedure,
            "ROUTINE r(int4)" => Routine,
            "OPERATOR s.+ (int4, int4)" => Operator,
            "OPERATOR class.+ (int4, int4)" => Operator,
            "OPERATOR family.+ (int4, int4)" => Operator,
            "OPERATOR CLASS s.o USING btree" => OperatorClass,
            "OPERATOR FAMILY s.o USING btree" => OperatorFamily,
            "CAST (int4 AS s.t)" => Cast,
            "TRANSFORM FOR s.t LANGUAGE l" => Transform,
        }
    }
}
