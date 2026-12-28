#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_simple_with() {
        let lexed = crate::lex("WITH q1(x,y) AS (SELECT 1,2) SELECT * FROM q1");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<WithStatement>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(!stmt.with_clause.is_recursive());
        assert_eq!(stmt.with_clause.ctes.len(), 1);
        assert!(input.is_eof());
    }

    #[test]
    fn parse_with_recursive() {
        let lexed = crate::lex(
            "WITH RECURSIVE t(n) AS (VALUES (1) UNION ALL SELECT n+1 FROM t WHERE n < 100) SELECT sum(n) FROM t",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<WithStatement>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.with_clause.is_recursive());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_with_recursive_cte_named_recursive() {
        let lexed = crate::lex("WITH RECURSIVE recursive AS (SELECT 1) SELECT * FROM recursive");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<WithStatement>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.with_clause.is_recursive());
        assert_eq!(stmt.with_clause.ctes.len(), 1);
        assert!(input.is_eof());
    }

    #[test]
    fn parse_later_cte_named_recursive() {
        let lexed = crate::lex(
            "WITH x AS (SELECT 1), recursive AS (SELECT 2) SELECT * FROM recursive",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<WithStatement>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(!stmt.with_clause.is_recursive());
        assert_eq!(stmt.with_clause.ctes.len(), 2);
        assert!(input.is_eof());
    }

    #[test]
    fn recursive_before_as_is_the_name_of_the_query() {
        let lexed = crate::lex("WITH recursive AS (SELECT 1) SELECT 1");
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let parsed = crate::ast::test_support::parse_node::<WithStatement>(&mut input).unwrap();
        assert!(!parsed.ast().with_clause.is_recursive());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_with_materialized() {
        let lexed = crate::lex(
            "WITH x AS MATERIALIZED (SELECT unique1 FROM tenk1) SELECT count(*) FROM tenk1 a WHERE unique1 IN (SELECT * FROM x)",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<WithStatement>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(matches!(
            stmt.with_clause.ctes.first().materialized,
            Some(MaterializedOption::Materialized)
        ));
        assert!(input.is_eof());
    }

    #[test]
    fn parse_with_multiple_ctes() {
        let lexed = crate::lex(
            "WITH RECURSIVE y (id) AS (VALUES (1)), x (id) AS (SELECT * FROM y UNION ALL SELECT id+1 FROM x WHERE id < 5) SELECT * FROM x",
        );
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<WithStatement>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert_eq!(stmt.with_clause.ctes.len(), 2);
        assert!(input.is_eof());
    }

    #[test]
    fn parse_with_search_depth_first() {
        let sql = "WITH RECURSIVE search_graph(f, t, label) AS (SELECT * FROM graph0 g UNION ALL SELECT g.* FROM graph0 g, search_graph sg WHERE g.f = sg.t) SEARCH DEPTH FIRST BY f, t SET seq SELECT * FROM search_graph";
        let lexed = crate::lex(sql);
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<WithStatement>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.with_clause.ctes.first().search.is_some());
        assert!(input.is_eof());
    }

    #[test]
    fn parse_with_cycle() {
        let sql = "WITH RECURSIVE search_graph(f, t, label) AS (SELECT * FROM graph g UNION ALL SELECT g.* FROM graph g, search_graph sg WHERE g.f = sg.t) CYCLE f, t SET is_cycle USING path SELECT * FROM search_graph";
        let lexed = crate::lex(sql);
        assert_eq!(lexed.errors().count(), 0, "lex errors in input");
        let mut input = lexed.input();
        let stmt_parsed = crate::ast::test_support::parse_node::<WithStatement>(&mut input).unwrap();
        let stmt = stmt_parsed.ast();
        assert!(stmt.with_clause.ctes.first().cycle.is_some());
        assert!(input.is_eof());
    }

    #[test]
    fn cycle_mark_values_are_constants() {
        // gram.y `opt_cycle_clause: ... SET ColId TO AexprConst DEFAULT
        // AexprConst USING ColId` (REL_17_11 12944).
        let cycle = |values: &str| {
            format!(
                "WITH RECURSIVE t(a) AS (SELECT 1) CYCLE a SET m {values} USING p SELECT 1"
            )
        };
        for values in ["TO 'Y' DEFAULT 'N'", "TO TRUE DEFAULT FALSE", "TO 1 DEFAULT 0"] {
            let sql = cycle(values);
            let lexed = crate::lex(&sql);
            let mut input = lexed.input();
            crate::ast::test_support::parse_node::<WithStatement>(&mut input).unwrap_or_else(|error| panic!("{sql}: {error}"));
            assert!(input.is_eof(), "{sql}");
        }
        for values in ["TO XMLELEMENT(NAME x) DEFAULT 1", "TO 1 DEFAULT a + 1", "TO -1 DEFAULT 0"] {
            let sql = cycle(values);
            let lexed = crate::lex(&sql);
            let mut input = lexed.input();
            let parsed = crate::ast::test_support::parse_node::<WithStatement>(&mut input);
            assert!(parsed.is_err() || !input.is_eof(), "a non-constant mark parsed: {sql}");
        }
    }
}
