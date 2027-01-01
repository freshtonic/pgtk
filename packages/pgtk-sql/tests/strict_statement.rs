//! Public strict PostgreSQL-statement seam.
//!
//! Issue #9 restores this one-statement entry point before document framing,
//! psql behavior, formatting provenance, or recovery are introduced.

use pgtk_sql::{
    LexErrorCode,
    ast::{Statement, dml::values::SelectClause, shared::with_clause::WithBody},
    lex,
};
use recursa::{ParseErrorKind, Span};

#[test]
fn parses_one_complete_semantically_typed_statement() {
    let lexed = lex("SELECT 1");
    assert!(lexed.errors().next().is_none());

    let mut input = lexed.input();
    let parsed = Statement::parse(&mut input).expect("strict statement");

    assert!(input.is_eof(), "strict parsing must consume the statement");
    assert!(matches!(
        parsed.ast(),
        Statement::Query(query)
            if matches!(
                &query.clause,
                SelectClause::Select(_)
            )
    ));
}

/// pgtk-sql retains its comments as classified trivia (issue #11), and a
/// parse that retains trivia keeps its source, whatever the `spans` feature
/// and the entry point: the comments belong to that source.
#[test]
fn every_parse_retains_its_source_for_its_comments() {
    let lexed = lex("SELECT 1");
    let mut input = lexed.input();
    let parsed = Statement::parse(&mut input).expect("strict statement");
    assert_eq!(parsed.source(), Some("SELECT 1"));

    let mut input = lexed.input();
    let parsed =
        Statement::parse_without_spans(&mut input).expect("strict statement without provenance");
    assert_eq!(parsed.source(), Some("SELECT 1"));

    let mut input = lexed.input();
    let parsed = Statement::parse_spanned(&mut input).expect("strict spanned statement");
    assert_eq!(parsed.source(), Some("SELECT 1"));
}

/// PostgreSQL's `VariableSetStmt` owns the literal scope prefixes before the
/// shared `set_rest`. In particular, `SET SESSION CHARACTERISTICS` must not
/// reduce `SESSION` as a generic scope before its special rest is known.
#[test]
fn variable_set_stmt_keeps_scope_prefixes_and_special_rests() {
    for source in [
        "SET work_mem TO '64MB'",
        "SET LOCAL work_mem = '64MB'",
        "SET SESSION work_mem = '64MB'",
        "SET TRANSACTION ISOLATION LEVEL SERIALIZABLE",
        "SET SESSION CHARACTERISTICS AS TRANSACTION READ ONLY",
        "SET SESSION SESSION AUTHORIZATION DEFAULT",
        "SET LOCAL TIME ZONE 'UTC'",
        "SET XML OPTION DOCUMENT",
        "SET ROLE TO DEFAULT",
    ] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );

        let mut input = lexed.input();
        Statement::parse(&mut input)
            .unwrap_or_else(|error| panic!("strict statement {source:?}: {error}"));
        assert!(input.is_eof(), "strict parse left input for {source:?}");
    }
}

/// parser.c (`base_yylex`) reads a `UESCAPE` after a Unicode string as its
/// escape clause, and asks for a simple string after it ("UESCAPE must be
/// followed by a simple string literal", REL_17_11 parser.c 253-274). In
/// every other position `UESCAPE` is an unreserved keyword: a label, a type
/// name before a string (a typed literal), an option name. The `UESCAPE`
/// precedence level of `crate::tokens` gives this; there is no lookahead
/// filter.
#[test]
fn unicode_escape_clause_and_bare_uescape_label_remain_distinct() {
    assert_accepts(&[
        "SELECT U&'d!0061t' UESCAPE '!'",
        "SELECT U&'d\\0061t' UESCAPE '!'",
        "SELECT U&'d\\0061t' /* intervening trivia */ UESCAPE '!'",
        "SELECT U&'x' uescape 'y'",
        "SELECT U&'x' AS uescape",
        "SELECT 1 UESCAPE",
        "SELECT 'a' uescape",
        "SELECT uescape FROM t",
        // A typed literal whose type is named `uescape`.
        "SELECT uescape 'x'",
        "SELECT uescape E'x'",
        "SELECT uescape $$x$$",
        "SELECT s.uescape 'x'",
        "SELECT f(uescape 'x')",
        "CREATE TABLE t (a int DEFAULT uescape 'x')",
        // An option named `uescape`, with a string value.
        "EXPLAIN (uescape 'x') SELECT 1",
        "VACUUM (uescape 'x')",
        "COPY t FROM STDIN (uescape 'x')",
        "CREATE SERVER s FOREIGN DATA WRAPPER w OPTIONS (uescape 'x')",
        "ALTER SERVER s OPTIONS (ADD uescape 'x')",
        "ALTER SERVER s OPTIONS (SET uescape 'x')",
    ]);
    assert_rejects(
        &[
            "SELECT U&'d\\0061t' UESCAPE",
            "SELECT U&'x' uescape, 1",
            "SELECT 1 FROM t WHERE a = U&'x' uescape",
            "SELECT U&'d!0061t' UESCAPE 1",
        ],
        "a UESCAPE after a Unicode string must have a simple string after it",
    );
}

#[test]
fn query_statement_owns_every_postgresql_query_prefix() {
    for source in [
        "SELECT 1",
        "VALUES (1)",
        "TABLE example",
        "WITH example AS (SELECT 1) SELECT * FROM example",
        "WITH RECURSIVE recursive AS (SELECT 1) SELECT * FROM recursive",
        "WITH example AS (SELECT 1), recursive AS (SELECT 2) SELECT * FROM recursive",
    ] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );

        let mut input = lexed.input();
        let parsed = Statement::parse(&mut input)
            .unwrap_or_else(|error| panic!("strict query {source:?}: {error}"));

        assert!(input.is_eof(), "strict query left input for {source:?}");
        // gram.y `SelectStmt` covers both shapes; pgtk-sql factors the
        // `with_clause` prefix once for every statement that admits it.
        let is_query = match parsed.ast() {
            Statement::Query(_) => true,
            Statement::With(with) => matches!(with.body, WithBody::Query(_)),
            _ => false,
        };
        assert!(
            is_query,
            "query prefix selected a non-query statement for {source:?}"
        );
    }
}

#[test]
fn parses_explain_without_optional_settings_as_a_guarded_statement() {
    let lexed = lex("EXPLAIN SELECT 1");
    assert!(lexed.errors().next().is_none());

    let mut input = lexed.input();
    let parsed = Statement::parse(&mut input).expect("strict EXPLAIN statement");

    assert!(input.is_eof(), "strict parsing must consume EXPLAIN's body");
    let Statement::Explain(explain) = parsed.ast() else {
        panic!("EXPLAIN must select the semantically typed statement variant");
    };
    assert!(explain.options().is_none());
    assert!(matches!(
        explain.statement(),
        pgtk_sql::ast::utility::explain::ExplainableStmt::Query(query)
            if matches!(
                &query.clause,
                SelectClause::Select(_)
            )
    ));
}

#[test]
fn lexical_failure_has_a_stable_code_region_and_anchor() {
    let lexed = lex("SELECT /* unterminated");
    let errors = lexed.errors().collect::<Vec<_>>();

    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].diagnostic_code(),
        LexErrorCode::UnterminatedNested
    );
    assert_eq!(
        errors[0].span(),
        Span::new(7, 22).expect("valid error span")
    );
    assert_eq!(errors[0].anchor(), Span::new(7, 9).expect("valid anchor"));
}

#[test]
fn strict_parse_failure_does_not_construct_a_statement() {
    let lexed = lex("SELECT FROM");
    assert!(lexed.errors().next().is_none());

    let mut input = lexed.input();
    let original_cursor = input.cursor();
    let original_source = input.source();
    let error = Statement::parse(&mut input).expect_err("invalid strict statement");

    // PostgreSQL permits an empty SELECT target list, so FROM is committed
    // before the missing relation is diagnosed at end of input.
    assert_eq!(error.kind(), ParseErrorKind::UnexpectedEof);
    assert_eq!(error.code(), "RCA4101");
    assert_eq!(error.span(), Span::new(11, 11).expect("valid EOF span"));
    assert_eq!(error.anchor(), Span::new(11, 11).expect("valid EOF anchor"));
    assert_eq!(error.found(), None);
    assert_eq!(
        input.cursor(),
        original_cursor,
        "strict failure must restore the exact public input cursor"
    );
    assert_eq!(
        input.source(),
        original_source,
        "strict failure must preserve the public input source"
    );
}

#[test]
fn strict_parse_rejects_a_terminated_empty_from_list() {
    let lexed = lex("SELECT FROM;");
    assert!(lexed.errors().next().is_none());

    let mut input = lexed.input();
    assert!(
        Statement::parse(&mut input).is_err(),
        "PostgreSQL requires a from-list item before the terminator"
    );
}

#[test]
fn strict_parse_rejects_a_trailing_comma_from_list() {
    let lexed = lex("SELECT FROM emp,");
    assert!(lexed.errors().next().is_none());

    let mut input = lexed.input();
    let parsed = Statement::parse(&mut input);
    assert!(
        parsed.is_err() || !input.is_eof(),
        "PostgreSQL requires a from-list item after the comma"
    );
}

/// A Pratt extender that PostgreSQL's shift preference makes unreachable as a
/// bare output alias must extend the target expression, not end it.
///
/// `target_el: a_expr BareColLabel` lists AND, OR, NOT, IN, COLLATE and the
/// rest of the extender keywords in `bare_label_keyword`, but bison always
/// shifts them into `a_expr`, so no PostgreSQL statement can reach them as a
/// bare alias. `SelectBareAliasName` therefore excludes them, which removes
/// the caller-FOLLOW overlap that made the Pratt loop report `RCA4102`.
#[test]
fn select_targets_extend_on_every_operator_keyword() {
    for source in [
        "SELECT a OR b",
        "SELECT a AND b",
        "SELECT a COLLATE \"C\"",
        "SELECT a NOT LIKE 'b'",
        "SELECT a IN (1, 2)",
        "SELECT 'abc' LIKE 'a%'",
        "SELECT 'abc' ILIKE 'A%'",
        "SELECT 'abc' SIMILAR TO 'a%'",
        "SELECT 1 BETWEEN 0 AND 2",
        "SELECT t AT TIME ZONE 'GMT'",
        "SELECT a ISNULL",
        "SELECT a NOTNULL",
        "SELECT bool 't' or bool 'f' AS true",
    ] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        Statement::parse(&mut input)
            .unwrap_or_else(|error| panic!("strict statement {source:?}: {error}"));
        assert!(input.is_eof(), "strict parse left input for {source:?}");
    }
}

/// A bare output alias still accepts every keyword PostgreSQL can reach there.
#[test]
fn select_targets_keep_every_reachable_bare_alias() {
    for source in [
        "SELECT a alias",
        "SELECT a value",
        "SELECT a true",
        "SELECT a AS between",
        "SELECT a AS collate",
    ] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        Statement::parse(&mut input)
            .unwrap_or_else(|error| panic!("strict statement {source:?}: {error}"));
        assert!(input.is_eof(), "strict parse left input for {source:?}");
    }
}

/// `index_elem` and `part_elem` take a column, a windowless function call, or a
/// parenthesized expression — never a bare `a_expr` — so `COLLATE` belongs to
/// the element rather than to an expression that would swallow it.
#[test]
fn index_shaped_elements_take_a_restricted_target() {
    for source in [
        "CREATE TABLE t (a text) PARTITION BY RANGE (a COLLATE \"POSIX\")",
        "INSERT INTO t VALUES (0) ON CONFLICT (fruit COLLATE \"C\" text_pattern_ops) DO NOTHING",
    ] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        Statement::parse(&mut input)
            .unwrap_or_else(|error| panic!("strict statement {source:?}: {error}"));
        assert!(input.is_eof(), "strict parse left input for {source:?}");
    }
}

/// Delimiters and keyword prefixes authored around a list or an optional
/// belong to the whole clause, not to each repeated element.
///
/// A field-level `#[prefix(...)]` or `#[suffix(...)]` attachment binds to the
/// innermost repeated or optional element, so `#[prefix(LPAREN)]` with
/// `#[suffix(RPAREN)]` on a separated `Vec` declares `(a), (b)` rather than
/// `(a, b)`, and the same attachment on an `Option` disappears with the option instead of surrounding it. Every
/// clause below must therefore carry its fixed syntax on a node of its own.
#[test]
fn declared_lists_and_optionals_span_their_delimiters() {
    #[cfg_attr(
        not(feature = "since-pg15"),
        allow(unused_mut, reason = "the 15 forms extend the list")
    )]
    let mut sources = vec![
        // PARTITION BY key lists (#34).
        "CREATE TABLE t (a int, b int) PARTITION BY RANGE (a, b)",
        "CREATE TABLE t (a int, b int) PARTITION BY HASH (a part_test_int4_ops, b part_test_text_ops)",
        // ON CONFLICT arbiters and DO UPDATE assignment lists (#35).
        "INSERT INTO t VALUES (0) ON CONFLICT (key, fruit) DO NOTHING",
        "INSERT INTO t VALUES (0) ON CONFLICT (name) DO UPDATE SET population = 1, altitude = 2",
        // REFERENCES column lists (#38).
        "CREATE TABLE t (a int, b int, FOREIGN KEY (a, b) REFERENCES p (x, y))",
        // EXECUTE parameter lists (#43).
        "EXECUTE q3('AAAAxx', 5, 10.5)",
        // SELECT ... INTO [TABLE] target (#46).
        "SELECT * INTO TABLE sitmp1 FROM onek",
        "SELECT * INTO sitmp1 FROM onek",
        "SELECT * INTO TEMP TABLE sitmp1 FROM onek",
        // WITH CHECK OPTION without LOCAL or CASCADED (#49).
        "CREATE VIEW v AS SELECT 1 WITH CHECK OPTION",
        "CREATE VIEW v AS SELECT 1 WITH LOCAL CHECK OPTION",
        "CREATE VIEW v AS SELECT 1 WITH CASCADED CHECK OPTION",
    ];
    // MERGE and the column list of ON DELETE SET are added in 15:
    // docs/research/postgres-14-19-sql-syntax-changes.md, PostgreSQL 15,
    // "New statements" and "Changes to existing statements".
    #[cfg(feature = "since-pg15")]
    sources.extend([
        // MERGE insert column lists and UPDATE SET assignment lists (#36).
        "MERGE INTO target t USING source s ON t.tid = s.sid WHEN NOT MATCHED THEN INSERT (tid, balance) VALUES (s.sid, s.delta)",
        "MERGE INTO target t USING source s ON t.tid = s.sid WHEN MATCHED THEN UPDATE SET balance = 1, tid = 2",
        // ON DELETE SET column lists (#38).
        "CREATE TABLE t (a int REFERENCES p (x) ON DELETE SET NULL (a))",
        "CREATE TABLE t (a int REFERENCES p (x) ON DELETE SET DEFAULT (a))",
    ]);
    for source in sources {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        Statement::parse(&mut input)
            .unwrap_or_else(|error| panic!("strict statement {source:?}: {error}"));
        assert!(input.is_eof(), "strict parse left input for {source:?}");
    }
}

/// `NONE` is PostgreSQL's missing-operand marker in an `oper_argtypes` pair
/// (#52).
///
/// `NONE` is a `COL_NAME` keyword, and `Typename`'s `type_function_name` path
/// admits neither `COL_NAME` nor therefore `NONE`. gram.y consequently spells
/// `'(' NONE ',' Typename ')'` as its own `oper_argtypes` alternative, and so
/// does `OperatorArgType`.
#[test]
fn operator_argtypes_accept_none_in_either_position() {
    for source in [
        "DROP OPERATOR # (NONE, int4)",
        "DROP OPERATOR # (int4, NONE)",
        "DROP OPERATOR IF EXISTS !!! (NONE, bigint)",
        "ALTER OPERATOR @#@ (NONE, bigint) OWNER TO regress_user",
        "COMMENT ON OPERATOR ! (bigint, NONE) IS 'test'",
        "COMMENT ON OPERATOR @#@ (NONE, bigint) IS NULL",
    ] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        Statement::parse(&mut input)
            .unwrap_or_else(|error| panic!("strict statement {source:?}: {error}"));
        assert!(input.is_eof(), "strict parse left input for {source:?}");
    }
}

/// `NONE` stays out of the general type-name language: it is a `COL_NAME`
/// keyword, and PostgreSQL's `GenericType: type_function_name` excludes those
/// (#52).
#[test]
fn none_is_not_a_general_type_name() {
    for source in ["CREATE TABLE t (a NONE)", "CREATE DOMAIN d AS NONE"] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        let parsed = Statement::parse(&mut input);
        assert!(
            parsed.is_err() || !input.is_eof(),
            "NONE must not be a general type name, but {source:?} parsed"
        );
    }
}

/// The remaining section-A clauses of #59, each of which carried its
/// delimiter or lead-in keyword on every element rather than on the clause.
#[test]
fn repaired_clauses_accept_the_ordinary_multi_element_spelling() {
    for source in [
        // FunctionWithArgs.args in CREATE CAST.
        "CREATE CAST (int AS text) WITH FUNCTION f(int, text)",
        // CreateAggregateOrderByInner.args.
        "CREATE AGGREGATE ag (ORDER BY int, text) (SFUNC = f, STYPE = internal)",
        // CreateAggregateOrderedTail.ordered.
        "CREATE AGGREGATE ag (int ORDER BY int, text) (SFUNC = f, STYPE = internal)",
        // TextSearchTokenList.tokens.
        "ALTER TEXT SEARCH CONFIGURATION c ALTER MAPPING FOR a, b WITH d",
        "ALTER TEXT SEARCH CONFIGURATION c DROP MAPPING FOR a, b",
        // TSConfigAddMapping.tokens.
        "ALTER TEXT SEARCH CONFIGURATION c ADD MAPPING FOR a, b WITH d",
        // GeneratedIdentityConstraint.seq_options.
        "CREATE TABLE t (a int GENERATED ALWAYS AS IDENTITY (START WITH 44 INCREMENT BY 2))",
        // DeleteUsingClause.tables.
        "DELETE FROM t USING a, b",
        // CreateAggregateArgLists::Plain.
        "DROP AGGREGATE ag(int, text)",
    ] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        Statement::parse(&mut input)
            .unwrap_or_else(|error| panic!("strict statement {source:?}: {error}"));
        assert!(input.is_eof(), "strict parse left input for {source:?}");
    }
}

/// The per-element spellings that the same clauses used to accept are not
/// PostgreSQL and must now be rejected (#59).
#[test]
fn repaired_clauses_reject_the_per_element_spelling() {
    for source in [
        "CREATE CAST (int AS text) WITH FUNCTION f(int), (text)",
        "CREATE AGGREGATE ag (ORDER BY int, ORDER BY text) (SFUNC = f, STYPE = internal)",
        "CREATE AGGREGATE ag (int ORDER BY int, ORDER BY text) (SFUNC = f, STYPE = internal)",
        "ALTER TEXT SEARCH CONFIGURATION c ALTER MAPPING FOR a, FOR b WITH d",
        "ALTER TEXT SEARCH CONFIGURATION c DROP MAPPING FOR a, FOR b",
        "ALTER TEXT SEARCH CONFIGURATION c ADD MAPPING FOR a, FOR b WITH d",
        "CREATE TABLE t (a int GENERATED ALWAYS AS IDENTITY (START WITH 44) (INCREMENT BY 2))",
        "DELETE FROM t USING a, USING b",
        "DROP AGGREGATE ag(int), (text)",
    ] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        let parsed = Statement::parse(&mut input);
        assert!(
            parsed.is_err() || !input.is_eof(),
            "the per-element spelling {source:?} must be rejected"
        );
    }
}

/// `AexprConst: func_name '(' func_arg_list opt_sort_clause ')' Sconst`
/// includes the sort-clause production solely to make PostgreSQL's LALR
/// grammar conflict-free, then its rule action rejects it. pgtk-sql has no
/// rule-action escape hatch, so typed literals keep only the accepted
/// structural `func_arg_list` shape; named arguments remain a pre-existing
/// semantic-action gap. The surrounding function application remains free to
/// carry each legal argument form.
#[test]
fn function_calls_keep_variadic_and_typed_literal_boundaries() {
    for source in [
        "SELECT f(1, 2)",
        "SELECT f(VARIADIC values)",
        "SELECT f(1, VARIADIC values)",
        "SELECT f(DISTINCT value ORDER BY value)",
        "SELECT made_up_type(12) 'value'",
    ] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        Statement::parse(&mut input)
            .unwrap_or_else(|error| panic!("strict statement {source:?}: {error}"));
        assert!(input.is_eof(), "strict parse left input for {source:?}");
    }

    for source in [
        "SELECT made_up_type(* ) 'value'",
        "SELECT made_up_type(ALL value) 'value'",
        "SELECT made_up_type(DISTINCT value) 'value'",
        "SELECT made_up_type(VARIADIC values) 'value'",
        "SELECT made_up_type(1, VARIADIC values) 'value'",
        "SELECT made_up_type(12 ORDER BY 1) 'value'",
    ] {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        let parsed = Statement::parse(&mut input);
        assert!(
            parsed.is_err() || !input.is_eof(),
            "typed literal form {source:?} must be rejected"
        );
    }
}

/// Asserts that each of `sources` lexes and that the strict parse rejects it.
fn assert_rejects(sources: &[&str], why: &str) {
    for source in sources {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        let parsed = Statement::parse(&mut input);
        assert!(
            parsed.is_err() || !input.is_eof(),
            "{why}, but {source:?} parsed"
        );
        // The raw parser of the target version must agree.
        #[cfg(feature = "postgres-oracle")]
        assert!(
            pgtk_oracle::parse_error(source).is_some(),
            "PostgreSQL accepts {source:?}"
        );
    }
}

/// Asserts that each of `sources` parses as one complete statement.
fn assert_accepts(sources: &[&str]) {
    for source in sources {
        let lexed = lex(source);
        assert!(
            lexed.errors().next().is_none(),
            "lexical errors in {source:?}"
        );
        let mut input = lexed.input();
        Statement::parse(&mut input)
            .unwrap_or_else(|error| panic!("strict statement {source:?}: {error}"));
        assert!(input.is_eof(), "strict parse left input for {source:?}");
        // The raw parser of the target version must agree.
        #[cfg(feature = "postgres-oracle")]
        if let Some(error) = pgtk_oracle::parse_error(source) {
            panic!("PostgreSQL rejects {source:?}: {error}");
        }
    }
}

/// gram.y `privilege: ColId opt_column_list` and `COMMENT ON object_type_name
/// name`: a `type_func_name_keyword` is no `ColId` (issue #261). The grantees
/// are `RoleSpec`, which takes a `NonReservedWord`.
#[test]
fn a_type_func_name_keyword_is_no_granted_role() {
    for keyword in ["authorization", "collation", "current_schema", "is", "left"] {
        let rejected = [
            format!("GRANT {keyword} TO a"),
            format!("GRANT a, {keyword} TO b"),
            format!("GRANT {keyword} ON t TO a"),
            format!("GRANT {keyword} (c) ON t TO a"),
            format!("REVOKE {keyword} FROM a"),
            format!("REVOKE GRANT OPTION FOR {keyword} ON t FROM a"),
            format!("ALTER DEFAULT PRIVILEGES GRANT {keyword} ON TABLES TO a"),
            format!("COMMENT ON ROLE {keyword} IS 'x'"),
            format!("SECURITY LABEL ON ROLE {keyword} IS 'x'"),
        ];
        assert_rejects(
            &rejected.iter().map(String::as_str).collect::<Vec<_>>(),
            "the keyword is no ColId",
        );
        let accepted = [
            format!("GRANT a TO {keyword}"),
            format!("GRANT \"{keyword}\" TO a"),
            format!("REVOKE a FROM {keyword}"),
            format!("COMMENT ON ROLE \"{keyword}\" IS 'x'"),
            format!("DROP ROLE {keyword}"),
        ];
        assert_accepts(&accepted.iter().map(String::as_str).collect::<Vec<_>>());
    }
    // A `col_name_keyword` is a `ColId`.
    assert_accepts(&["GRANT between TO a", "COMMENT ON ROLE between IS 'x'"]);
}

/// gram.y `Sconst` is `SCONST` only: a bit string or a hex string is no
/// `Sconst` (issue #52).
#[test]
fn a_bit_or_hex_string_is_no_sconst() {
    assert_rejects(
        &[
            "CREATE DATABASE id A X''",
            "ALTER USER A PASSWORD B''",
            "CREATE ROLE A PASSWORD B''",
            "CREATE ROLE A VALID UNTIL X''",
            "CREATE SERVER s FOREIGN DATA WRAPPER w OPTIONS (host B'')",
            "CREATE SUBSCRIPTION s CONNECTION X'' PUBLICATION p",
            "COPY t FROM STDIN WITH DELIMITER B'1'",
        ],
        "a bit or hex string is no Sconst",
    );
    assert_accepts(&[
        "CREATE ROLE A PASSWORD 'secret'",
        "CREATE ROLE A PASSWORD E'secret'",
        "CREATE SERVER s FOREIGN DATA WRAPPER w OPTIONS (host U&'h')",
    ]);
}

/// The language of a transform is gram.y `name`, never a string (issue #52).
#[test]
fn the_language_of_a_transform_is_a_name() {
    assert_rejects(
        &[
            "DROP TRANSFORM FOR A LANGUAGE ''",
            "CREATE TRANSFORM FOR A LANGUAGE ''(TO SQL WITH FUNCTION A)",
            "CREATE OR REPLACE TRANSFORM FOR A LANGUAGE ''(TO SQL WITH FUNCTION A)",
        ],
        "the language of a transform is a name",
    );
    assert_accepts(&[
        "DROP TRANSFORM FOR A LANGUAGE plpgsql",
        "CREATE TRANSFORM FOR A LANGUAGE plpgsql (TO SQL WITH FUNCTION A)",
    ]);
}

/// The role statements that gram.y rejects as a syntax error (issue #53).
#[test]
fn role_statements_keep_the_forms_of_gram_y() {
    assert_rejects(
        &[
            // `ALTER ROLE ALL` takes only SET or RESET.
            "ALTER ROLE ALL WITH",
            "ALTER USER ALL WITH",
            "ALTER ROLE ALL RENAME TO r",
            "ALTER GROUP ALL ADD USER r",
            // A role grant names a `privilege_list`, never `ALL`.
            "GRANT ALL TO A",
            "REVOKE ALL FROM A",
            "GRANT ALL(users) TO A",
            "GRANT ALL PRIVILEGES TO A",
            "REVOKE ADMIN OPTION FOR ALL FROM A",
            // `SET ROLE` takes no `DEFAULT` without `TO` or `=`.
            "SET ROLE DEFAULT",
            "SET LOCAL ROLE DEFAULT",
            "SET SESSION ROLE DEFAULT",
            // Only a plain `PASSWORD` takes `NULL`.
            "ALTER ROLE A ENCRYPTED PASSWORD NULL",
            "CREATE ROLE A ENCRYPTED PASSWORD NULL",
            "CREATE USER A ENCRYPTED PASSWORD NULL",
            // A role grant is no CREATE SCHEMA element.
            "CREATE SCHEMA AUTHORIZATION A GRANT r TO A",
        ],
        "gram.y has no such role statement",
    );
    assert_accepts(&[
        "ALTER ROLE ALL SET work_mem = '1MB'",
        "ALTER USER ALL IN DATABASE d RESET ALL",
        "ALTER ROLE r WITH LOGIN",
        "ALTER ROLE CURRENT_USER SET work_mem = '1MB'",
        "ALTER GROUP CURRENT_ROLE ADD USER r",
        "ALTER ROLE r RENAME TO s",
        "ALTER GROUP g RENAME TO h",
        "GRANT r TO A",
        "GRANT ALL ON t TO A",
        "REVOKE r FROM A",
        "REVOKE ALL ON t FROM A",
        "SET ROLE TO DEFAULT",
        "SET ROLE = DEFAULT",
        "SET ROLE NONE",
        "ALTER ROLE A PASSWORD NULL",
        "ALTER ROLE A ENCRYPTED PASSWORD 'x'",
        "CREATE SCHEMA AUTHORIZATION A GRANT SELECT ON t TO A",
    ]);
}

/// The function and operator signatures that gram.y rejects (issue #54).
#[test]
fn signatures_keep_the_forms_of_gram_y() {
    assert_rejects(
        &[
            // An event trigger function takes no arguments.
            "CREATE EVENT TRIGGER id ON title EXECUTE FUNCTION A(0)",
            "CREATE EVENT TRIGGER id ON title EXECUTE PROCEDURE A('x')",
            // `oper_argtypes` has no `(NONE, NONE)`.
            "DROP OPERATOR !(NONE, NONE)",
            "DROP OPERATOR % (NONE, NONE)",
            "ALTER OPERATOR & (NONE, NONE) OWNER TO r",
            "COMMENT ON OPERATOR # (NONE, NONE) IS ''",
            // `aggr_args` has no default, and the old form takes no
            // definition list after it.
            "CREATE AGGREGATE A(A = A)(id)",
            "ALTER AGGREGATE A(A = .0) OWNER TO A",
            "DROP AGGREGATE A(A = 1)",
            "COMMENT ON AGGREGATE A(A = 1) IS 'x'",
            "CREATE OR REPLACE AGGREGATE A(A = <= )(city)",
            // `func_args` has no default.
            "DROP ROUTINE A(JSON = NOT FALSE)",
            "DROP FUNCTION A(IN A DECIMAL = 1)",
            "ALTER ROUTINE A(A JSON[] = NULL) OWNER TO A",
            "DROP PROCEDURE p(int DEFAULT 1)",
            "COMMENT ON FUNCTION f(int = 1) IS ''",
            "GRANT EXECUTE ON FUNCTION f(int = 1) TO r",
        ],
        "gram.y has no such signature",
    );
    assert_accepts(&[
        "CREATE EVENT TRIGGER id ON ddl_command_start EXECUTE FUNCTION A()",
        "DROP OPERATOR !(NONE, int)",
        "DROP OPERATOR !(int, NONE)",
        "CREATE AGGREGATE A(BASETYPE = int, SFUNC = f, STYPE = int)",
        "CREATE AGGREGATE A(int)(SFUNC = f, STYPE = int)",
        "ALTER AGGREGATE A(int) OWNER TO A",
        "DROP FUNCTION A(IN A DECIMAL)",
        "CREATE FUNCTION f(a int = 1) RETURNS int LANGUAGE sql AS 'SELECT a'",
        "CREATE PROCEDURE p(a int DEFAULT 1) LANGUAGE sql AS ''",
    ]);
}

/// gram.y `qualified_name` has at most three parts: its action rejects a
/// longer name (issue #50). `any_name` takes every length.
#[test]
fn a_qualified_name_has_at_most_three_parts() {
    assert_rejects(
        &[
            "LOCK tags.uuid .rating .priority",
            "REINDEX INDEX tags.id .id .email",
            "ANALYZE count.tags .priority .uuid",
            "SELECT * FROM a.b.c.d",
            "DELETE FROM t USING a.b.c.d",
            "CREATE STATISTICS s ON a, b FROM a.b.c.d",
            "INSERT INTO a.b.c.d VALUES (1)",
            "CREATE TABLE a.b.c.d (x int)",
            "ALTER TABLE a.b.c.d RENAME TO e",
            "CREATE TRIGGER t AFTER INSERT ON a.b.c.d EXECUTE FUNCTION f()",
            "SET CONSTRAINTS a.b.c.d IMMEDIATE",
            "GRANT SELECT ON TABLE a.b.c.d TO r",
            // The actions that read an `any_name` with
            // `makeRangeVarFromAnyName`.
            "CREATE TYPE a.b.c.d AS (x int)",
            "ALTER TYPE a.b.c.d ADD ATTRIBUTE x int",
            "ALTER TYPE a.b.c.d RENAME ATTRIBUTE x TO y",
        ],
        "a qualified_name has at most three parts",
    );
    assert_accepts(&[
        "LOCK a.b.c",
        "SELECT * FROM a.b.c",
        "SELECT * FROM a.b.c.d()",
        "DROP TABLE a.b.c.d",
        "DROP RULE r ON a.b.c.d",
        "COMMENT ON TABLE a.b.c.d IS ''",
        "SELECT x COLLATE a.b.c.d",
        "CREATE TYPE a.b.c AS (x int)",
        "CREATE TYPE a.b.c.d AS ENUM ('x')",
        "CREATE TYPE a.b.c.d",
        "ALTER TYPE a.b.c ADD ATTRIBUTE x int",
        "ALTER TYPE a.b.c.d RENAME TO e",
        "ALTER TYPE a.b.c.d ADD VALUE 'x'",
        "CREATE DOMAIN a.b.c.d AS int",
        "SET a.b.c.d = 1",
    ]);
}

/// gram.y `name_list` holds plain names (`ColId`), which take no dot (issue
/// #50).
#[test]
fn a_name_list_holds_plain_names() {
    assert_rejects(
        &[
            "DROP SERVER code.id",
            "DROP SCHEMA city.url",
            "DROP LANGUAGE url.tag",
            "DROP PROCEDURAL LANGUAGE url.tag",
            "DROP ACCESS METHOD a.b",
            "DROP EVENT TRIGGER IF EXISTS a.b",
            "DROP EXTENSION a.b CASCADE",
            "DROP FOREIGN DATA WRAPPER a.b",
            "DROP PUBLICATION a.b",
            "GRANT USAGE ON SCHEMA a.b TO r",
            "GRANT ALL ON DATABASE a.b TO r",
            "GRANT ALL ON FOREIGN DATA WRAPPER a.b TO r",
            "GRANT ALL ON FOREIGN SERVER a.b TO r",
            "GRANT ALL ON LANGUAGE a.b TO r",
            "GRANT ALL ON TABLESPACE a.b TO r",
            "GRANT ALL ON ALL TABLES IN SCHEMA a.b TO r",
            "ALTER DEFAULT PRIVILEGES IN SCHEMA a.b GRANT SELECT ON TABLES TO r",
            "CREATE SCHEMA AUTHORIZATION r GRANT ALL ON TABLESPACE a.b TO r",
            // `opt_definition` takes `definition`, a list of plain names.
            "CREATE TABLE t (a int UNIQUE WITH (a.b))",
            "CREATE TABLE t (a int, PRIMARY KEY (a) WITH (a.b = 1))",
            "CREATE DOMAIN d AS int PRIMARY KEY WITH (a.b)",
        ],
        "a name_list holds plain names",
    );
    assert_accepts(&[
        "DROP SCHEMA a, b CASCADE",
        "DROP FOREIGN DATA WRAPPER a",
        "DROP FOREIGN TABLE a.b.c.d",
        "GRANT USAGE ON SCHEMA a, b TO r",
        "GRANT USAGE ON TYPE a.b.c.d TO r",
        "ALTER DEFAULT PRIVILEGES IN SCHEMA a GRANT SELECT ON TABLES TO r",
        "CREATE TABLE t (a int UNIQUE WITH (fillfactor = 70))",
        "CREATE INDEX i ON t (a) WITH (a.b = 1)",
    ]);
}

/// gram.y `Typename` and `SimpleTypename` (issue #51).
#[test]
fn type_names_keep_the_forms_of_gram_y() {
    assert_rejects(
        &[
            // `opt_array_bounds` or `ARRAY`, never both.
            "DROP TYPE A[0] ARRAY",
            "DROP DOMAIN INT[] ARRAY",
            "DROP FUNCTION A(A A[0] ARRAY)",
            "SELECT 1::int[] ARRAY[2]",
            // `opt_type_modifiers` is `'(' expr_list ')'`, never empty.
            "DROP TYPE A()[0]",
            "DROP DOMAIN BIT()[]",
            "CREATE DOMAIN city BIT()[]",
            "SELECT 1::numeric()",
            // `%TYPE` follows `type_function_name attrs`, a dotted name.
            "DROP FUNCTION A(A A% TYPE)",
            "DROP PROCEDURE A(A A% TYPE)",
            "CREATE FUNCTION A(A A% TYPE) RETURNS int AS ''",
            // `SeqOptElem: AS SimpleTypename` and `XMLSERIALIZE(... AS
            // SimpleTypename)` take no array decoration.
            "CREATE SEQUENCE score AS INTEGER[]",
            "ALTER SEQUENCE amount AS UNKNOWN ARRAY",
            "CREATE UNLOGGED SEQUENCE country AS JSON[]",
            "CREATE TABLE t (a int GENERATED ALWAYS AS IDENTITY (AS int[]))",
            "SELECT XMLSERIALIZE(CONTENT x AS text[])",
            // `ConstInterval '(' Iconst ')' Sconst` takes no qualifier.
            "SELECT INTERVAL(0) '' YEAR",
            "CREATE POLICY currency ON item.uuid FOR ALL USING(INTERVAL(0) '' YEAR TO MONTH)",
            "ALTER POLICY d ON end_date TO CURRENT_ROLE WITH CHECK(INTERVAL(0) '' DAY)",
        ],
        "the type name is not a gram.y Typename",
    );
    assert_accepts(&[
        "DROP TYPE A[0][]",
        "DROP TYPE A ARRAY[0]",
        "DROP TYPE A(1)",
        "CREATE FUNCTION A(A a.b% TYPE) RETURNS int AS ''",
        "CREATE FUNCTION A(A a.b[]) RETURNS int AS ''",
        "CREATE SEQUENCE score AS INTEGER",
        "SELECT XMLSERIALIZE(CONTENT x AS varchar(3))",
        "SELECT INTERVAL(0) ''",
        "SELECT INTERVAL '' YEAR TO MONTH",
    ]);
}

/// The non-empty lists and the one-time clauses of gram.y (issue #56).
#[test]
fn lists_and_clauses_keep_the_cardinality_of_gram_y() {
    assert_rejects(
        &[
            // A list that gram.y has as non-empty.
            "DROP AGGREGATE",
            "DROP AGGREGATE IF EXISTS CASCADE",
            "UPDATE t SET",
            "UPDATE t SET () = (1)",
            "CREATE TRIGGER t AFTER INSERT ON x REFERENCING FOR ROW EXECUTE FUNCTION f()",
            "WITH RECURSIVE a AS (SELECT 1) CYCLE SET c USING p SELECT 1",
            "VACUUM ()",
            "CLUSTER ()",
            "REINDEX () TABLE t",
            "EXECUTE p()",
            "CREATE INDEX ON t ()",
            "CREATE INDEX ON t USING m ()",
            "CREATE INDEX ON t (a) INCLUDE ()",
            "CREATE INDEX ON t (a) WITH ()",
            "CREATE TABLESPACE s LOCATION '' WITH ()",
            "ALTER TABLESPACE s SET ()",
            "ALTER TABLESPACE s RESET ()",
            "INSERT INTO t VALUES ()",
            "VALUES ()",
            "SELECT DISTINCT ON () 1",
            "SELECT 1 GROUP BY GROUPING SETS ()",
            "SELECT * FROM ROWS FROM (f() AS ())",
            "CREATE TABLE t (a int, PRIMARY KEY ())",
            "CREATE TABLE t (a int, UNIQUE ())",
            "CREATE TABLE t (a int, FOREIGN KEY () REFERENCES u)",
            "CREATE TABLE t (a int, PRIMARY KEY (a) INCLUDE ())",
            "CREATE TABLE t (a int) WITH ()",
            "CREATE TABLE t PARTITION OF u () DEFAULT",
            "CREATE TABLE t OF u ()",
            "CREATE TABLE t (a int) PARTITION BY RANGE ()",
            "CREATE TABLE t PARTITION OF u FOR VALUES IN ()",
            "CREATE TABLE t PARTITION OF u FOR VALUES FROM () TO (1)",
            "CREATE TABLE t PARTITION OF u FOR VALUES FROM (1) TO ()",
            "CREATE TABLE t PARTITION OF u FOR VALUES WITH ()",
            "CREATE TABLE t () INHERITS ()",
            "CREATE FOREIGN TABLE t PARTITION OF u () DEFAULT SERVER s",
            "SELECT * FROM JSON_TABLE('{}', '$' COLUMNS ()) AS t",
            "SELECT * FROM JSON_TABLE('{}', '$' COLUMNS (NESTED '$' COLUMNS ())) AS t",
            // A statement that needs an action.
            "ALTER SERVER s",
            "ALTER FOREIGN DATA WRAPPER w",
            // One option list, one FROM SQL and one TO SQL.
            "DROP DATABASE d (FORCE), (FORCE)",
            "CREATE TRANSFORM FOR int LANGUAGE l (TO SQL WITH FUNCTION f, TO SQL WITH FUNCTION f)",
            "CREATE TRANSFORM FOR int LANGUAGE l (FROM SQL WITH FUNCTION f, FROM SQL WITH FUNCTION f)",
            "CREATE TRANSFORM FOR int LANGUAGE l (FROM SQL WITH FUNCTION f, TO SQL WITH FUNCTION f, \
             TO SQL WITH FUNCTION f)",
            // `CREATE AGGREGATE` needs its definition list.
            "CREATE AGGREGATE a(*)",
        ],
        "gram.y wants another number of items",
    );
    assert_accepts(&[
        "CREATE TABLE t ()",
        "CREATE FOREIGN TABLE t () SERVER s",
        "CREATE TYPE t AS ()",
        "CREATE TYPE t AS ENUM ()",
        "CREATE RULE r AS ON INSERT TO t DO ()",
        "SELECT 1 GROUP BY ()",
        "SELECT 1 GROUP BY GROUPING SETS (())",
        "CREATE TRIGGER t AFTER INSERT ON x EXECUTE FUNCTION f()",
        "DROP DATABASE d (FORCE)",
        "DROP DATABASE d WITH (FORCE)",
        "CREATE TRANSFORM FOR int LANGUAGE l (TO SQL WITH FUNCTION f, FROM SQL WITH FUNCTION g)",
        "CREATE TRANSFORM FOR int LANGUAGE l (FROM SQL WITH FUNCTION f, TO SQL WITH FUNCTION g)",
        "CREATE TRANSFORM FOR int LANGUAGE l (TO SQL WITH FUNCTION f)",
        "ALTER SERVER s VERSION '2'",
        "ALTER FOREIGN DATA WRAPPER w NO VALIDATOR",
    ]);
}

/// The places where gram.y wants a narrower form than an expression (issue
/// #59).
#[test]
fn narrow_places_keep_the_forms_of_gram_y() {
    assert_rejects(
        &[
            // `CURRENT OF` is only in `where_or_current_clause`.
            "SELECT WHERE CURRENT OF rating",
            "SELECT ALL WHERE CURRENT OF product",
            "CREATE INDEX ON t (a) WHERE CURRENT OF c",
            "SELECT count(*) FILTER (WHERE CURRENT OF c) FROM t",
            // `UESCAPE` follows only a Unicode identifier.
            "SELECT 1 AS product UESCAPE ''",
            "DELETE FROM t RETURNING X'' AS description UESCAPE ''",
            // A `def_arg` type takes `opt_type_modifiers`, an `expr_list`.
            "CREATE OPERATOR ~<=~ (country = A(BIT(.0)))",
            "CREATE OPERATOR <@ (tag = A(BIT ARRAY) ARRAY)",
            "ALTER TYPE email SET (order_date = A(JSON ARRAY[0]))",
            "CREATE AGGREGATE a(int) (SFUNC = f(bit(1)), STYPE = int)",
            // An operator class parameter is a `def_arg`.
            "CREATE INDEX ON t (a ops (x = ARRAY[]))",
            "CREATE INDEX ON t (a ops (x = U&'' | 1))",
            // `XMLATTRIBUTES` is only the first argument of `XMLELEMENT`.
            "SELECT XMLATTRIBUTES(1 AS a)",
            "CALL p(XMLATTRIBUTES(X'' AS enabled))",
            "SELECT XMLELEMENT(NAME a, 'c', XMLATTRIBUTES(1 AS b))",
            // `XMLEXISTS` and `XMLTABLE` take `c_expr`.
            "SELECT XMLEXISTS('a' || 'b' PASSING x)",
            "SELECT XMLEXISTS('a' PASSING x IS NOT NULL)",
            "SELECT * FROM XMLTABLE('a' || 'b' PASSING x COLUMNS a int) t",
            // The legacy form of `JSON_OBJECT` takes no clauses, and the
            // `VALUE` form takes a `c_expr` key.
            "SELECT JSON_OBJECT(a RETURNING text)",
            "SELECT JSON_OBJECT(a NULL ON NULL)",
            "SELECT JSON_OBJECT(DEFAULT VALUE 1)",
            "SELECT JSON_OBJECTAGG(DEFAULT VALUE 1)",
            // An array constructor holds elements or sub-arrays, not both.
            "SELECT ARRAY[1, [2]]",
            "SELECT ARRAY[[1], 2]",
            "SELECT ARRAY[[$0, []]]",
            // `json_behavior_clause_opt` is ON EMPTY, then ON ERROR.
            "SELECT JSON_QUERY(a, '$' NULL ON EMPTY NULL ON EMPTY)",
            "SELECT JSON_QUERY(a, '$' NULL ON ERROR NULL ON EMPTY)",
            "SELECT JSON_QUERY(a, '$' NULL ON ERROR NULL ON ERROR)",
            // `JSON_EXISTS` and `JSON_TABLE` take only ON ERROR.
            "SELECT JSON_EXISTS(a, '$' TRUE ON EMPTY)",
            "SELECT * FROM JSON_TABLE('{}', '$' COLUMNS (a int) NULL ON EMPTY) AS t",
        ],
        "gram.y wants a narrower form",
    );
    assert_accepts(&[
        "UPDATE t SET a = 1 WHERE CURRENT OF c",
        "DELETE FROM t WHERE CURRENT OF c",
        "SELECT 1 AS U&\"a\" UESCAPE '!'",
        "CREATE AGGREGATE a(int) (SFUNC = balkifnull(int8, int4), STYPE = int8)",
        "CREATE AGGREGATE a(int) (SFUNC = f(a.b, 1), STYPE = int8)",
        "CREATE INDEX ON t (a ops (x = 1))",
        "CREATE INDEX ON t (a ops (x = 'y'))",
        "SELECT XMLELEMENT(NAME a, XMLATTRIBUTES(1 AS b), 'c')",
        "SELECT XMLEXISTS(('a' || 'b') PASSING x)",
        "SELECT JSON_OBJECT(a, b)",
        "SELECT JSON_OBJECT(a => 1)",
        "SELECT ARRAY[[1], [2]]",
        "SELECT ARRAY[[], []]",
        "SELECT ARRAY[]",
    ]);
    // Added in 16 (REL_16_15 gram.y `json_object_constructor`): the SQL/JSON
    // `JSON_OBJECT` and `JSON_OBJECTAGG`. REL_15_19 gram.y has no SQL/JSON.
    #[cfg(feature = "since-pg16")]
    assert_accepts(&[
        "SELECT JSON_OBJECT(a : b RETURNING text)",
        "SELECT JSON_OBJECT(DEFAULT : 1)",
        "SELECT JSON_OBJECT(a VALUE 1, b : 2)",
        "SELECT JSON_OBJECTAGG(a VALUE 1)",
    ]);
    #[cfg(not(feature = "since-pg16"))]
    assert_rejects(
        &[
            "SELECT JSON_OBJECT(a : b RETURNING text)",
            "SELECT JSON_OBJECT(DEFAULT : 1)",
            "SELECT JSON_OBJECT(a VALUE 1, b : 2)",
            "SELECT JSON_OBJECTAGG(a VALUE 1)",
        ],
        "the syntax is added in 16",
    );
    // Added in 17 (REL_17_11 gram.y `JSON_QUERY`, `JSON_EXISTS` and
    // `JSON_TABLE`). REL_16_15 gram.y has none of them.
    #[cfg(feature = "since-pg17")]
    assert_accepts(&[
        "SELECT JSON_QUERY(a, '$' NULL ON EMPTY NULL ON ERROR)",
        "SELECT JSON_QUERY(a, '$' NULL ON ERROR)",
        "SELECT JSON_EXISTS(a, '$' TRUE ON ERROR)",
    ]);
    #[cfg(not(feature = "since-pg17"))]
    assert_rejects(
        &[
            "SELECT JSON_QUERY(a, '$' NULL ON EMPTY NULL ON ERROR)",
            "SELECT JSON_QUERY(a, '$' NULL ON ERROR)",
            "SELECT JSON_EXISTS(a, '$' TRUE ON ERROR)",
        ],
        "the syntax is added in 17",
    );
}

/// A `)` before a set operator closes each form that can end a
/// `select_clause` (issues #60 and #74).
#[test]
fn a_close_before_a_set_operator_parses() {
    assert_accepts(&[
        "TABLE ONLY (t) UNION TABLE u",
        "TABLE ONLY (s.t) INTERSECT TABLE ONLY (u)",
        "(TABLE ONLY (t) EXCEPT TABLE u)",
        "SELECT * FROM ONLY (t) UNION TABLE u",
        "SELECT 1 GROUP BY () UNION SELECT 2",
        "SELECT 1 GROUP BY ALL () INTERSECT SELECT 2",
        "SELECT 1 GROUP BY ROLLUP (a) UNION SELECT 2",
        "SELECT 1 GROUP BY CUBE (a) UNION SELECT 2",
        "SELECT 1 GROUP BY GROUPING SETS (a, ()) EXCEPT SELECT 2",
        "TABLE ONLY (t) ORDER BY 1",
        "SELECT 1 GROUP BY () ORDER BY 1",
    ]);
}

/// A `)` before a set operator is a plain `)`, as in parser.c, which has no
/// lookahead token for it. Each closing rule of the grammar takes it, so each
/// construct that ends in `)` can end the left operand of a set operation
/// (issue #74). One statement for each construct.
#[test]
fn each_construct_that_ends_in_a_close_can_end_a_set_operand() {
    assert_accepts(&[
        "SELECT 1 FROM t WHERE a IN (1) UNION SELECT 2",
        "SELECT 1 FROM t WHERE a IN (SELECT 1) UNION SELECT 2",
        "SELECT 1 FROM t WHERE a = ANY (ARRAY[1]) UNION SELECT 2",
        "SELECT 1 FROM t WHERE a = ANY (SELECT 1) INTERSECT SELECT 2",
        "SELECT 1 FROM t WHERE EXISTS (SELECT 1) EXCEPT SELECT 2",
        "SELECT ROW(1, 2) UNION SELECT ROW(3, 4)",
        "SELECT CAST(1 AS int) UNION SELECT 2",
        "SELECT COALESCE(1, 2) UNION SELECT 2",
        "SELECT EXTRACT(year FROM now()) UNION SELECT 2",
        "SELECT TREAT(a AS int) FROM t UNION SELECT 2",
        "SELECT count(*) OVER (PARTITION BY a) FROM t UNION SELECT 2",
        "SELECT count(*) FILTER (WHERE a > 1) FROM t UNION SELECT 2",
        "SELECT percentile_cont(0.5) WITHIN GROUP (ORDER BY a) FROM t UNION SELECT 2",
        "SELECT count(*) OVER w FROM t WINDOW w AS (PARTITION BY a) UNION SELECT 2",
        "SELECT 1 FROM t TABLESAMPLE system (10) UNION SELECT 2",
        "SELECT 1 FROM t TABLESAMPLE system (10) REPEATABLE (1) UNION SELECT 2",
        "SELECT 1 FROM t JOIN u USING (a) UNION SELECT 2",
        "SELECT 1 FROM ROWS FROM (f(1)) UNION SELECT 2",
        "SELECT 1 FROM XMLTABLE('/a' PASSING x COLUMNS a int) UNION SELECT 2",
        "SELECT XMLELEMENT(NAME a) UNION SELECT 2",
        "SELECT JSON_OBJECT() UNION SELECT 2",
        // The forms that a parenthesized query takes, which gram.y reads
        // through `select_with_parens` (REL_17_11 gram.y 12652-12686).
        "(SELECT 1) UNION SELECT 2",
        "((SELECT 1)) UNION SELECT 2",
        "SELECT (((SELECT 2)) UNION SELECT 2)",
        "SELECT 1 WHERE 1 IN ((SELECT 1) UNION SELECT 2)",
        "SELECT * FROM ((SELECT 1) UNION SELECT 2) s",
        "INSERT INTO t (a) (SELECT 1) UNION SELECT 2",
    ]);
    // Added in 17 (REL_17_11 gram.y `JSON_QUERY`, `JSON_EXISTS` and
    // `JSON_TABLE`). REL_16_15 gram.y has none of them.
    #[cfg(feature = "since-pg17")]
    assert_accepts(&["SELECT * FROM JSON_TABLE(j, '$' COLUMNS (a int)) UNION SELECT 2"]);
    #[cfg(not(feature = "since-pg17"))]
    assert_rejects(
        &["SELECT * FROM JSON_TABLE(j, '$' COLUMNS (a int)) UNION SELECT 2"],
        "the syntax is added in 17",
    );
}

/// gram.y `Sconst` is `SCONST`, which scan.l gives for a dollar-quoted
/// string and a continued string too (issue #74).
#[test]
fn an_sconst_takes_each_string_spelling() {
    assert_accepts(&[
        "CREATE ROLE r PASSWORD $$secret$$",
        "CREATE ROLE r PASSWORD $p$secret$p$",
        "CREATE ROLE r PASSWORD 'se'\n'cret'",
        "COPY t FROM STDIN WITH DELIMITER $$,$$",
        "CREATE DATABASE d LOCALE $$C$$",
    ]);
}

/// gram.y `set_rest_more: ROLE NonReservedWord_or_Sconst` (REL_17_11 gram.y
/// 1752): a `type_func_name_keyword` is a role name here, and the string is
/// any `Sconst` (issue #74).
#[test]
fn set_role_takes_a_non_reserved_word_or_an_sconst() {
    assert_accepts(&[
        "SET ROLE authorization",
        "SET ROLE left",
        "SET ROLE none",
        "SET ROLE 'r'",
        "SET ROLE E'r'",
        "SET ROLE $$r$$",
        "SET ROLE 'r'\n'x'",
    ]);
    assert_rejects(&["SET ROLE DEFAULT"], "DEFAULT is a reserved keyword");
}

/// Statements that a `gram.y` action always rejects with `ereport`, which
/// pgtk-sql rejects as a grammar shape (issue #55). The declared rejections
/// are in `tests/declared_rejections.rs`.
#[test]
fn statements_that_a_gram_y_action_rejects() {
    assert_rejects(
        &[
            // `aggr_arg` refuses the output modes.
            "CREATE AGGREGATE a(INOUT int) (SFUNC = f, STYPE = int)",
            "CREATE AGGREGATE a(x OUT int) (SFUNC = f, STYPE = int)",
            "ALTER AGGREGATE a(OUT int) RENAME TO b",
            "DROP AGGREGATE a(int ORDER BY OUT int)",
            "DROP AGGREGATE a(OUT int)",
            "COMMENT ON AGGREGATE a(ORDER BY INOUT int) IS 'x'",
            // `CREATE SCHEMA IF NOT EXISTS` takes no schema element.
            "CREATE SCHEMA IF NOT EXISTS s CREATE SEQUENCE q",
            "CREATE SCHEMA IF NOT EXISTS AUTHORIZATION r CREATE TABLE t (a int)",
            // `PROGRAM` takes a string, not a standard stream.
            "COPY t TO PROGRAM STDIN",
            "COPY t FROM PROGRAM STDOUT",
            "COPY (SELECT 1) TO PROGRAM STDOUT",
            // `WHERE` only with `COPY FROM`.
            "COPY t TO STDOUT WHERE a > 1",
            "COPY t TO 'f' WITH WHERE true",
            // The legacy forms that the actions refuse.
            "CREATE ROLE r UNENCRYPTED PASSWORD 'x'",
            "ALTER ROLE r UNENCRYPTED PASSWORD 'x'",
            "CREATE TABLE t (a int REFERENCES p MATCH PARTIAL)",
            // A column list on `ON UPDATE SET NULL / SET DEFAULT`.
            "CREATE TABLE t (a int REFERENCES p ON UPDATE SET NULL (a))",
            "CREATE TABLE t (a int, FOREIGN KEY (a) REFERENCES p ON UPDATE SET DEFAULT (a))",
            // `WITH CHECK OPTION` on a recursive view.
            "CREATE RECURSIVE VIEW v (a) AS SELECT 1 WITH CHECK OPTION",
            "CREATE OR REPLACE RECURSIVE VIEW v (a) AS SELECT 1 WITH LOCAL CHECK OPTION",
            // A hash partition bound with no modulus or remainder, or a repeat.
            "CREATE TABLE p1 PARTITION OF p FOR VALUES WITH (MODULUS 2)",
            "CREATE TABLE p1 PARTITION OF p FOR VALUES WITH (REMAINDER 0)",
            "CREATE TABLE p1 PARTITION OF p FOR VALUES WITH (MODULUS 2, MODULUS 2)",
            "CREATE TABLE p1 PARTITION OF p FOR VALUES WITH (MODULUS 2, REMAINDER 0, REMAINDER 1)",
            // `preprocess_pubobj_list`: the first object names its kind, and a
            // schema continuation is a plain name.
            "CREATE PUBLICATION p FOR t",
            "ALTER PUBLICATION p ADD t",
            "ALTER PUBLICATION p DROP t*",
            "CREATE PUBLICATION p FOR TABLES IN SCHEMA s, t (a)",
            "CREATE PUBLICATION p FOR TABLES IN SCHEMA s, t WHERE (a > 1)",
            "CREATE PUBLICATION p FOR TABLES IN SCHEMA s, t*",
            "CREATE PUBLICATION p FOR TABLES IN SCHEMA s, ONLY t",
            "CREATE PUBLICATION p FOR TABLES IN SCHEMA s, a.b",
        ],
        "a gram.y action rejects the statement",
    );
    assert_accepts(&[
        "CREATE AGGREGATE a(IN int) (SFUNC = f, STYPE = int)",
        "CREATE AGGREGATE a(VARIADIC x int ORDER BY VARIADIC int) (SFUNC = f, STYPE = int)",
        "CREATE SCHEMA IF NOT EXISTS s",
        "CREATE SCHEMA IF NOT EXISTS AUTHORIZATION r",
        "CREATE SCHEMA s CREATE SEQUENCE q",
        "COPY t TO PROGRAM 'cat'",
        "COPY t FROM STDIN WHERE a > 1",
        "COPY (SELECT 1) TO STDOUT",
        "CREATE ROLE r ENCRYPTED PASSWORD 'x'",
        "CREATE TABLE t (a int REFERENCES p ON UPDATE NO ACTION ON DELETE SET DEFAULT)",
        "CREATE RECURSIVE VIEW v (a) AS SELECT 1",
        "CREATE VIEW v AS SELECT 1 WITH CASCADED CHECK OPTION",
        "CREATE TABLE p1 PARTITION OF p FOR VALUES WITH (MODULUS 2, REMAINDER 0)",
        "CREATE TABLE p1 PARTITION OF p FOR VALUES WITH (REMAINDER 1, MODULUS 2)",
        "CREATE TRIGGER t AFTER INSERT OR UPDATE OF a OR DELETE OR TRUNCATE ON x EXECUTE FUNCTION f()",
        "CREATE POLICY p ON t AS PERMISSIVE",
        "CREATE POLICY p ON t AS \"restrictive\"",
        "ALTER INDEX i ALTER 1 SET STATISTICS 100",
        "ALTER INDEX i ALTER 32767 SET STATISTICS 100",
        "SELECT U&'d!0061t' UESCAPE '!'",
    ]);
    // Added in 15 (REL_15_19 gram.y): the column list of a `key_action`
    // SET NULL, a publication table's column list and WHERE, `TABLES IN
    // SCHEMA` and `NULLS [NOT] DISTINCT`. REL_14_24 gram.y has none.
    #[cfg(feature = "since-pg15")]
    assert_accepts(&[
        "CREATE TABLE t (a int REFERENCES p MATCH FULL ON DELETE SET NULL (a) ON UPDATE CASCADE)",
        "CREATE PUBLICATION p FOR TABLE t, u (a) WHERE (a > 1), ONLY v",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA s, current_schema, TABLE t, u",
        "ALTER PUBLICATION p ADD TABLE t, TABLES IN SCHEMA s, r",
    ]);
    #[cfg(not(feature = "since-pg15"))]
    assert_rejects(
        &[
            "CREATE TABLE t (a int REFERENCES p MATCH FULL ON DELETE SET NULL (a) ON UPDATE CASCADE)",
            "CREATE PUBLICATION p FOR TABLE t, u (a) WHERE (a > 1), ONLY v",
            "CREATE PUBLICATION p FOR TABLES IN SCHEMA s, current_schema, TABLE t, u",
            "ALTER PUBLICATION p ADD TABLE t, TABLES IN SCHEMA s, r",
        ],
        "the syntax is added in 15",
    );
}

/// CREATE statement forms that gram.y does not have (issue #57).
#[test]
fn create_statements_keep_the_forms_of_gram_y() {
    assert_rejects(
        &[
            // `OptTemp` holds one persistence keyword.
            "CREATE TEMP UNLOGGED TABLE t (a int)",
            "CREATE TEMPORARY UNLOGGED TABLE t OF typ",
            // The clauses of CREATE TABLE are in the order of gram.y.
            "CREATE TABLE t USING heap OF typ",
            "CREATE TABLE t USING heap (a int)",
            "CREATE TABLE t USING heap PARTITION OF p DEFAULT",
            "CREATE TABLE t (a int) WITH OIDS",
            // `IF NOT EXISTS` takes a name.
            "CREATE INDEX IF NOT EXISTS ON t (a)",
            "CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS ON t (a)",
            "CREATE STATISTICS IF NOT EXISTS ON a, b FROM t",
            // A hash partition bound is an integer.
            "CREATE TABLE p1 PARTITION OF p FOR VALUES WITH (MODULUS DEFAULT, REMAINDER 0)",
            "CREATE TABLE p1 PARTITION OF p FOR VALUES WITH (MODULUS 2, REMAINDER 1 + 1)",
            // `PARTITION OF` takes exactly one bound.
            "CREATE TABLE p1 PARTITION OF p",
            "CREATE TABLE p1 PARTITION OF p FOR VALUES IN (1) DEFAULT",
            "CREATE FOREIGN TABLE p1 PARTITION OF p SERVER s",
            "CREATE FOREIGN TABLE p1 PARTITION OF p FOR VALUES IN (1) DEFAULT SERVER s",
            // A view has no access method.
            "CREATE VIEW v USING heap AS SELECT 1",
            "CREATE RECURSIVE VIEW v (a) USING heap AS SELECT 1",
            // A recursive view has a column list.
            "CREATE RECURSIVE VIEW v AS SELECT 1",
            "CREATE RECURSIVE VIEW v WITH (security_barrier) AS SELECT 1",
            // `key_actions`: one ON UPDATE and one ON DELETE at most.
            "CREATE TABLE t (a int REFERENCES p ON UPDATE CASCADE ON UPDATE RESTRICT)",
            "CREATE TABLE t (a int REFERENCES p ON DELETE CASCADE ON UPDATE RESTRICT ON DELETE NO ACTION)",
            // `UNIQUE USING INDEX` has no `NULLS [NOT] DISTINCT`.
            "CREATE TABLE t (a int, UNIQUE NULLS NOT DISTINCT USING INDEX i)",
            "ALTER TABLE t ADD UNIQUE NULLS DISTINCT USING INDEX i",
            // A CREATE SCHEMA element is no CREATE TABLE AS.
            "CREATE SCHEMA s CREATE TABLE t AS SELECT 1",
            // `into_clause` has no access method.
            "SELECT 1 INTO t USING heap",
            "SELECT 1 INTO UNLOGGED t USING heap",
            // `opt_with` comes once before the whole option list (issue #24).
            "CREATE DATABASE d WITH OWNER = x WITH TEMPLATE = y",
            "CREATE EXTENSION e WITH SCHEMA s WITH VERSION '1.0'",
            "CREATE GROUP g WITH SUPERUSER WITH CREATEDB",
            "CREATE ROLE r WITH LOGIN WITH SUPERUSER",
            "CREATE USER u WITH LOGIN WITH SUPERUSER",
        ],
        "gram.y has no such CREATE form",
    );
    assert_accepts(&[
        "CREATE TEMP TABLE t (a int)",
        "CREATE UNLOGGED TABLE t OF typ",
        "CREATE TABLE t OF typ (a WITH OPTIONS NOT NULL) PARTITION BY LIST (a) USING heap WITH (fillfactor = 70) TABLESPACE s",
        "CREATE TABLE t (a int) INHERITS (p) USING heap WITHOUT OIDS",
        "CREATE TABLE t USING heap AS SELECT 1",
        "CREATE TABLE t (a, b) USING heap WITH (fillfactor = 70) TABLESPACE s AS SELECT 1, 2 WITH NO DATA",
        "CREATE TEMP TABLE t ON COMMIT DROP AS SELECT 1",
        "CREATE INDEX IF NOT EXISTS i ON t (a)",
        "CREATE INDEX ON t (a)",
        "CREATE INDEX if ON t (a)",
        "CREATE STATISTICS IF NOT EXISTS s ON a, b FROM t",
        "CREATE STATISTICS s ON a, b FROM t",
        "CREATE TABLE p1 PARTITION OF p DEFAULT",
        "CREATE TABLE p1 PARTITION OF p FOR VALUES IN (1) USING heap",
        "CREATE FOREIGN TABLE p1 PARTITION OF p DEFAULT SERVER s",
        "CREATE RECURSIVE VIEW v (a) WITH (security_barrier) AS SELECT 1",
        "CREATE OR REPLACE TEMP VIEW v (a) AS SELECT 1",
        "CREATE TABLE t (a int REFERENCES p ON DELETE CASCADE ON UPDATE RESTRICT)",
        "ALTER TABLE t ADD UNIQUE USING INDEX i",
        "CREATE SCHEMA s CREATE TABLE t (a int) CREATE VIEW v AS SELECT 1",
        "SELECT 1 INTO TEMP TABLE t",
        "CREATE DATABASE d WITH OWNER = x TEMPLATE = y",
        "CREATE DATABASE d WITH",
        "CREATE EXTENSION e WITH SCHEMA s VERSION '1.0'",
        "CREATE GROUP g WITH SUPERUSER CREATEDB",
        "CREATE ROLE r LOGIN",
        "CREATE USER u WITH LOGIN SUPERUSER",
    ]);
    // Added in 15 (REL_15_19 gram.y): the column list of a `key_action`
    // SET NULL, a publication table's column list and WHERE, `TABLES IN
    // SCHEMA` and `NULLS [NOT] DISTINCT`. REL_14_24 gram.y has none.
    #[cfg(feature = "since-pg15")]
    assert_accepts(&["CREATE TABLE t (a int, UNIQUE NULLS NOT DISTINCT (a))"]);
    #[cfg(not(feature = "since-pg15"))]
    assert_rejects(
        &["CREATE TABLE t (a int, UNIQUE NULLS NOT DISTINCT (a))"],
        "the syntax is added in 15",
    );
}

/// ALTER and utility statement forms that gram.y does not have (issue #58).
#[test]
fn alter_and_utility_statements_keep_the_forms_of_gram_y() {
    assert_rejects(
        &[
            // `IF EXISTS` only where gram.y has it.
            "ALTER STATISTICS IF EXISTS s OWNER TO r",
            "ALTER STATISTICS IF EXISTS s RENAME TO t",
            "ALTER STATISTICS IF EXISTS s SET SCHEMA t",
            "ALTER INDEX IF EXISTS i ATTACH PARTITION j",
            "ALTER INDEX IF EXISTS i DEPENDS ON EXTENSION e",
            "ALTER MATERIALIZED VIEW IF EXISTS m DEPENDS ON EXTENSION e",
            // `DEPENDS ON EXTENSION` is no `alter_table_cmd`.
            "ALTER TABLE t DEPENDS ON EXTENSION e",
            "ALTER FOREIGN TABLE t NO DEPENDS ON EXTENSION e",
            // `RENAME` and `SET SCHEMA` are alone after the name.
            "ALTER MATERIALIZED VIEW m OWNER TO r, SET SCHEMA s",
            "ALTER MATERIALIZED VIEW m SET TABLESPACE s, RENAME TO n",
            // EXPLAIN takes only CREATE TABLE AS.
            "EXPLAIN CREATE TABLE t OF typ",
            "EXPLAIN CREATE TABLE t (a int)",
            "EXPLAIN CREATE TABLE t ()",
            // Neither ALTER EXTENSION nor SECURITY LABEL has these object kinds.
            "ALTER EXTENSION e ADD RULE r ON t",
            "ALTER EXTENSION e ADD TRIGGER tr ON t",
            "ALTER EXTENSION e ADD POLICY p ON t",
            "ALTER EXTENSION e ADD CONSTRAINT c ON t",
            "ALTER EXTENSION e ADD COLUMN t.c",
            "ALTER EXTENSION e ADD LARGE OBJECT 1",
            "ALTER EXTENSION e ADD OPERATOR CLASS o",
            "ALTER EXTENSION e DROP FUNCTION f(int) CASCADE",
            "SECURITY LABEL ON RULE r ON t IS 'x'",
            "SECURITY LABEL ON TRIGGER tr ON t IS 'x'",
            "SECURITY LABEL ON POLICY p ON t IS 'x'",
            "SECURITY LABEL ON CONSTRAINT c ON t IS 'x'",
            "SECURITY LABEL ON OPERATOR + (int, int) IS 'x'",
            "SECURITY LABEL ON OPERATOR CLASS o USING btree IS 'x'",
            "SECURITY LABEL ON OPERATOR FAMILY o USING btree IS 'x'",
            "SECURITY LABEL ON CAST (int AS text) IS 'x'",
            "SECURITY LABEL ON TRANSFORM FOR int LANGUAGE l IS 'x'",
            // COMMENT ON names these objects as their DROP statements do.
            "COMMENT ON OPERATOR CLASS o IS 'x'",
            "COMMENT ON OPERATOR FAMILY o IS 'x'",
            "COMMENT ON CAST (int) IS 'x'",
            "COMMENT ON TRANSFORM int LANGUAGE l IS 'x'",
            "COMMENT ON TRANSFORM FOR int LANGUAGE 'l' IS 'x'",
            // `defacl_privilege_target` has no `PROCEDURES`.
            "ALTER DEFAULT PRIVILEGES GRANT ALL ON PROCEDURES TO r",
            // The option list and the old option keywords do not mix.
            "VACUUM (VERBOSE) FULL",
            "VACUUM (VERBOSE) ANALYZE t",
            "ANALYZE VERBOSE (SKIP_LOCKED) t",
            "CLUSTER (VERBOSE) VERBOSE t",
            "CLUSTER (VERBOSE) i ON t",
            // `DEFAULT VALUES` takes no column list and no `OVERRIDING`.
            "INSERT INTO t (a) DEFAULT VALUES",
            "INSERT INTO t OVERRIDING SYSTEM VALUE DEFAULT VALUES",
            // `TABLES IN SCHEMA` takes no column list.
            "CREATE PUBLICATION p FOR TABLES IN SCHEMA s (a)",
            "ALTER PUBLICATION p ADD TABLES IN SCHEMA s (a)",
            // A column number has no sign, and takes only SET STATISTICS.
            "ALTER INDEX i ALTER 1 SET (fillfactor = 70)",
            "ALTER TABLE t ALTER - 1 SET STATISTICS 1",
            "ALTER TABLE t ALTER 1 DROP NOT NULL",
            "ALTER FOREIGN TABLE t ALTER 1 OPTIONS (ADD a 'b')",
            // `OIDS` is no COPY option.
            "COPY t TO STDOUT OIDS",
            "COPY t FROM STDIN WITH OIDS FREEZE",
            // `ON CONFLICT` with an empty target, or `WHERE` with no target.
            "INSERT INTO t DEFAULT VALUES ON CONFLICT () DO NOTHING",
            "INSERT INTO t VALUES (1) ON CONFLICT WHERE a > 1 DO NOTHING",
            "INSERT INTO t VALUES (1) ON CONFLICT ON CONSTRAINT c WHERE a > 1 DO NOTHING",
        ],
        "gram.y has no such ALTER or utility form",
    );
    assert_accepts(&[
        "ALTER STATISTICS IF EXISTS s SET STATISTICS 100",
        "ALTER STATISTICS s OWNER TO r",
        "ALTER INDEX i ATTACH PARTITION j",
        "ALTER INDEX IF EXISTS i RENAME TO j",
        "ALTER INDEX IF EXISTS i SET TABLESPACE s",
        "ALTER INDEX i DEPENDS ON EXTENSION e",
        "ALTER MATERIALIZED VIEW m NO DEPENDS ON EXTENSION e",
        "ALTER MATERIALIZED VIEW IF EXISTS m RENAME COLUMN a TO b",
        "ALTER MATERIALIZED VIEW m OWNER TO r, SET TABLESPACE s",
        "ALTER MATERIALIZED VIEW m SET SCHEMA s",
        "ALTER TABLE IF EXISTS t RENAME TO u",
        "EXPLAIN CREATE TABLE t AS SELECT 1",
        "EXPLAIN CREATE TABLE t (a) AS SELECT 1",
        "SECURITY LABEL ON TABLE t IS 'x'",
        "SECURITY LABEL FOR p ON FUNCTION f(int) IS 'x'",
        "ALTER EXTENSION e ADD TYPE s.t",
        "ALTER EXTENSION e DROP DOMAIN s.d",
        "ALTER EXTENSION e ADD AGGREGATE a(int)",
        "ALTER EXTENSION e DROP AGGREGATE a(*)",
        "ALTER EXTENSION e ADD AGGREGATE a(ORDER BY int)",
        "ALTER EXTENSION e DROP AGGREGATE a(int ORDER BY int)",
        "ALTER EXTENSION e ADD FUNCTION s.f(int, text)",
        "ALTER EXTENSION e DROP FUNCTION f",
        "ALTER EXTENSION e ADD PROCEDURE p(int)",
        "ALTER EXTENSION e DROP ROUTINE r(int)",
        "ALTER EXTENSION e ADD OPERATOR s.+ (int, int)",
        "ALTER EXTENSION e DROP OPERATOR class.+ (int, int)",
        "ALTER EXTENSION e ADD OPERATOR CLASS s.o USING btree",
        "ALTER EXTENSION e DROP OPERATOR FAMILY s.o USING btree",
        "ALTER EXTENSION e ADD CAST (int AS s.t)",
        "ALTER EXTENSION e DROP TRANSFORM FOR s.t LANGUAGE l",
        "COMMENT ON OPERATOR CLASS s.o USING btree IS 'x'",
        "COMMENT ON OPERATOR FAMILY s.o USING btree IS NULL",
        "COMMENT ON OPERATOR class.+ (int, int) IS 'x'",
        "COMMENT ON OPERATOR family.+ (int, int) IS 'x'",
        "COMMENT ON CAST (int AS s.t[]) IS 'x'",
        "COMMENT ON TRANSFORM FOR s.t LANGUAGE l IS 'x'",
        "ALTER DEFAULT PRIVILEGES GRANT ALL ON ROUTINES TO r",
        "VACUUM FULL FREEZE VERBOSE ANALYZE t",
        "VACUUM (VERBOSE, ANALYZE) t (a)",
        "ANALYZE VERBOSE t",
        "ANALYZE (SKIP_LOCKED) t",
        "CLUSTER VERBOSE i ON t",
        "CLUSTER (VERBOSE) t USING i",
        "INSERT INTO t DEFAULT VALUES",
        "INSERT INTO t (a) OVERRIDING USER VALUE VALUES (1)",
        "ALTER INDEX i ALTER 1 SET STATISTICS 100",
        "ALTER INDEX i ALTER a SET (fillfactor = 70)",
        "ALTER TABLE t ALTER a DROP NOT NULL",
        "COPY t TO STDOUT CSV HEADER",
        "INSERT INTO t VALUES (1) ON CONFLICT (a) WHERE a > 1 DO NOTHING",
        "INSERT INTO t VALUES (1) ON CONFLICT DO NOTHING",
        "INSERT INTO t VALUES (1) ON CONFLICT ON CONSTRAINT c DO NOTHING",
    ]);
    // Added in 15 (REL_15_19 gram.y): the column list of a `key_action`
    // SET NULL, a publication table's column list and WHERE, `TABLES IN
    // SCHEMA` and `NULLS [NOT] DISTINCT`. REL_14_24 gram.y has none.
    #[cfg(feature = "since-pg15")]
    assert_accepts(&["CREATE PUBLICATION p FOR TABLES IN SCHEMA s"]);
    #[cfg(not(feature = "since-pg15"))]
    assert_rejects(
        &["CREATE PUBLICATION p FOR TABLES IN SCHEMA s"],
        "the syntax is added in 15",
    );
}

/// `ALTER TYPE ... SET (...)` takes gram.y `operator_def_list`, whose value is
/// optional only from 17 (REL_17_11 gram.y 10252; issue #58).
#[test]
fn alter_type_set_takes_an_operator_def_list() {
    assert_accepts(&["ALTER TYPE t SET (send = none, receive = r)"]);
    #[cfg(feature = "since-pg17")]
    assert_accepts(&["ALTER TYPE t SET (send)"]);
    #[cfg(not(feature = "since-pg17"))]
    assert_rejects(
        &["ALTER TYPE t SET (send)", "ALTER TYPE t SET (a = 1, b)"],
        "an operator_def_elem has a value before 17",
    );
}

/// A JSON_TABLE `EXISTS` column takes only a path and an `ON ERROR`
/// behavior (REL_17_11 gram.y 14228-14246).
#[cfg(feature = "since-pg17")]
#[test]
fn a_json_table_exists_column_has_no_wrapper_or_format() {
    assert_rejects(
        &[
            "SELECT * FROM JSON_TABLE('{}', '$' COLUMNS (a int EXISTS WITH WRAPPER))",
            "SELECT * FROM JSON_TABLE('{}', '$' COLUMNS (a int EXISTS FORMAT JSON))",
            "SELECT * FROM JSON_TABLE('{}', '$' COLUMNS (a int EXISTS KEEP QUOTES))",
            "SELECT * FROM JSON_TABLE('{}', '$' COLUMNS (a int EXISTS NULL ON EMPTY))",
        ],
        "an EXISTS column has no wrapper, format, quotes or ON EMPTY",
    );
    assert_accepts(&[
        "SELECT * FROM JSON_TABLE('{}', '$' COLUMNS (a int EXISTS PATH '$.a' FALSE ON ERROR))",
        "SELECT * FROM JSON_TABLE('{}', '$' COLUMNS (a jsonb FORMAT JSON PATH '$.a' WITH WRAPPER KEEP QUOTES NULL ON EMPTY))",
    ]);
}

/// gram.y `a_expr: row OVERLAPS row` takes a row on each side: `ROW(...)` or
/// `(a, b)` (issue #59). A row takes no indirection: `(a, b).x` is a syntax
/// error, because only `'(' a_expr ')' opt_indirection` has one.
#[test]
fn overlaps_takes_a_row_on_each_side() {
    assert_rejects(
        &[
            "SELECT a OVERLAPS (3, 4) FROM t",
            "SELECT (a) OVERLAPS (3, 4) FROM t",
            "SELECT (1, 2) OVERLAPS (3)",
            "SELECT ARRAY[] OVERLAPS (1, 2)",
            "SELECT (1, 2) OVERLAPS ((3, 4))",
            "SELECT (1, 2) OVERLAPS (3, 4) OVERLAPS (5, 6)",
            "DELETE FROM t WHERE E'' OVERLAPS ARRAY[]",
            "SELECT (1, 2).x",
        ],
        "an operand of OVERLAPS is a row",
    );
    assert_accepts(&[
        "SELECT (1, 2) OVERLAPS (3, 4)",
        "SELECT ROW(1, 2) OVERLAPS ROW(3, 4)",
        "SELECT (1, 2) OVERLAPS ROW(3, 4)",
        "SELECT x < (1, 2) OVERLAPS (3, 4) FROM t",
        "SELECT NOT (1, 2) OVERLAPS (3, 4) AND true",
        "SELECT * FROM t WHERE (a, b) OVERLAPS (c, d) IS TRUE",
        "SELECT (1, 2, 3), ((1, 2)), ((1, 2)).f1",
        "SELECT (a).x, (a).* FROM t",
    ]);
}

/// gram.y `func_name: ColId indirection` and `check_func_name`: a function
/// name or the type name of a typed literal is dotted attribute names only,
/// never a `.*` or a subscript (issue #59). `check_indirection` refuses a `.*`
/// that is not the last element (issue #55).
#[test]
fn a_qualified_name_keeps_the_forms_of_gram_y() {
    assert_rejects(
        &[
            "EXECUTE p(t.* ())",
            "SELECT t.*() FROM t",
            "SELECT t.a.*(1) FROM t",
            "SELECT t.a[1](2) FROM t",
            "SELECT t.a[1] 'x' FROM t",
            "SELECT t.a[1](2) 'x' FROM t",
            "SELECT t.*.a FROM t",
            "SELECT t.*.* FROM t",
            "SELECT t.a[1].*.b FROM t",
            "SELECT t.a.*[1] FROM t",
        ],
        "gram.y refuses this qualified name",
    );
    assert_accepts(&[
        "SELECT pg_catalog.int4 '1'",
        "SELECT pg_catalog.numeric(10, 2) '1'",
        "SELECT s.f(1), s.f(1) 'x'",
        "SELECT t.*, t.a.*, t.a[1].*, t.a[1].b, t.a[1:2][3].c.d FROM t",
    ]);
}

/// The path of `JSON_TABLE` is a string constant, in parentheses or not: the
/// gram.y action refuses each other value (issue #59).
#[cfg(feature = "since-pg17")]
#[test]
fn the_path_of_json_table_is_a_string_constant() {
    assert_rejects(
        &[
            "SELECT * FROM JSON_TABLE(j, p COLUMNS (a int))",
            "SELECT * FROM JSON_TABLE(j, '$' || '' COLUMNS (a int))",
            "SELECT * FROM JSON_TABLE(j, B'1' COLUMNS (a int))",
            "SELECT * FROM JSON_TABLE(j, text '$' COLUMNS (a int))",
        ],
        "the path is a string constant",
    );
    assert_accepts(&[
        "SELECT * FROM JSON_TABLE(j, '$' COLUMNS (a int))",
        "SELECT * FROM JSON_TABLE(j, E'$' COLUMNS (a int))",
        "SELECT * FROM JSON_TABLE(j, $p$$$p$ COLUMNS (a int))",
        "SELECT * FROM JSON_TABLE(j, (('$')) AS p COLUMNS (a int))",
    ]);
}

/// gram.y `frame_extent` refuses some combinations of frame bounds in its
/// actions (REL_17_11 gram.y 16327-16383; issue #55). The grammar admits only
/// the combinations that the actions keep, except a start of `UNBOUNDED
/// FOLLOWING` and an end of `UNBOUNDED PRECEDING`, which stay so that the
/// keyword shifts.
#[test]
fn a_window_frame_keeps_the_bounds_that_gram_y_keeps() {
    assert_rejects(
        &[
            "SELECT count(*) OVER (ROWS 1 FOLLOWING) FROM t",
            "SELECT count(*) OVER (ROWS UNBOUNDED FOLLOWING) FROM t",
            "SELECT count(*) OVER (ROWS BETWEEN CURRENT ROW AND 1 PRECEDING) FROM t",
            "SELECT count(*) OVER (ROWS BETWEEN CURRENT ROW AND UNBOUNDED PRECEDING) FROM t",
            "SELECT count(*) OVER (ROWS BETWEEN 1 FOLLOWING AND CURRENT ROW) FROM t",
            "SELECT count(*) OVER (ROWS BETWEEN 1 FOLLOWING AND 1 PRECEDING) FROM t",
            "SELECT count(*) OVER (ROWS BETWEEN 1 FOLLOWING AND UNBOUNDED PRECEDING) FROM t",
        ],
        "gram.y refuses this frame",
    );
    assert_accepts(&[
        "SELECT count(*) OVER (ROWS UNBOUNDED PRECEDING) FROM t",
        "SELECT count(*) OVER (ROWS 1 PRECEDING) FROM t",
        "SELECT count(*) OVER (ROWS CURRENT ROW) FROM t",
        "SELECT count(*) OVER (ROWS unbounded PRECEDING) FROM t",
        "SELECT count(*) OVER (ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING) FROM t",
        "SELECT count(*) OVER (ROWS BETWEEN 1 PRECEDING AND UNBOUNDED FOLLOWING) FROM t",
        "SELECT count(*) OVER (ROWS BETWEEN CURRENT ROW AND CURRENT ROW EXCLUDE TIES) FROM t",
        "SELECT count(*) OVER (ROWS BETWEEN CURRENT ROW AND 1 FOLLOWING) FROM t",
        "SELECT count(*) OVER (ROWS BETWEEN 1 FOLLOWING AND 2 FOLLOWING) FROM t",
        "SELECT count(*) OVER (ROWS BETWEEN 1 FOLLOWING AND UNBOUNDED FOLLOWING) FROM t",
        "SELECT count(*) OVER (ROWS BETWEEN 1 PRECEDING AND \"unbounded\" FOLLOWING) FROM t",
    ]);
}

/// `check_indirection` refuses a `.*` that is not the last element of the
/// indirection of a parenthesized value or a sub-select too (REL_17_11 gram.y
/// 18779; issue #55).
#[test]
fn a_star_ends_the_indirection_of_a_parenthesized_value() {
    assert_rejects(
        &[
            "SELECT (a).*.b FROM t",
            "SELECT (a).*[1] FROM t",
            "SELECT (a).b.*.* FROM t",
            "SELECT (SELECT 1).*[1]",
            "SELECT (SELECT a FROM t).*.b",
        ],
        "a star ends the indirection",
    );
    assert_accepts(&[
        "SELECT (a).*, (a).b.*, (a).b[1].*, (a)[1].b FROM t",
        "SELECT (SELECT a FROM t).b[1], (SELECT a FROM t).*",
    ]);
}

/// gram.y `json_wrapper_behavior` (REL_17_11 gram.y 16854-16864):
/// `CONDITIONAL` and `UNCONDITIONAL` follow `WITH` only.
#[cfg(feature = "since-pg17")]
#[test]
fn a_json_wrapper_takes_its_behavior_after_with_only() {
    assert_rejects(
        &[
            "SELECT JSON_QUERY(j, '$' WITHOUT CONDITIONAL WRAPPER)",
            "SELECT JSON_QUERY(j, '$' WITHOUT UNCONDITIONAL ARRAY WRAPPER)",
        ],
        "the behavior follows WITH only",
    );
    assert_accepts(&[
        "SELECT JSON_QUERY(j, '$' WITHOUT WRAPPER)",
        "SELECT JSON_QUERY(j, '$' WITHOUT ARRAY WRAPPER)",
        "SELECT JSON_QUERY(j, '$' WITH WRAPPER)",
        "SELECT JSON_QUERY(j, '$' WITH CONDITIONAL ARRAY WRAPPER)",
        "SELECT JSON_QUERY(j, '$' WITH UNCONDITIONAL WRAPPER)",
    ]);
}

/// gram.y `opt_cycle_clause` takes an `AexprConst` after `TO` and after
/// `DEFAULT`, in each target version (REL_17_11 gram.y 12944; issue #87).
#[test]
fn a_cycle_mark_value_is_a_constant() {
    let cycle = |values: &str| {
        format!(
            "WITH RECURSIVE c(a, x) AS (SELECT 1, true) CYCLE a SET x TO {values} USING p SELECT 1"
        )
    };
    let rejected = [
        "-1 DEFAULT 0",
        "(1) DEFAULT 0",
        "1 + 1 DEFAULT 0",
        "1::int DEFAULT 0",
        "a DEFAULT 0",
        "$1 DEFAULT 0",
        "f(1) DEFAULT 0",
        "XMLELEMENT(NAME e) DEFAULT 0",
        "CURRENT_DATE DEFAULT 0",
        "DEFAULT DEFAULT 0",
        "1 DEFAULT 'a' || 'b'",
    ]
    .map(cycle);
    assert_rejects(
        &rejected.iter().map(String::as_str).collect::<Vec<_>>(),
        "a CYCLE mark value is an AexprConst",
    );
    let accepted = [
        "'Y' DEFAULT 'N'",
        "1 DEFAULT 0",
        "1.5 DEFAULT B'1'",
        "X'1F' DEFAULT $$x$$",
        "E'x' DEFAULT U&'x'",
        "TRUE DEFAULT FALSE",
        "NULL DEFAULT NULL",
        "int4 '1' DEFAULT numeric(10, 2) '2'",
        "bool 't' DEFAULT varchar(3) 'x'",
        "timestamp '2000-01-01' DEFAULT time with time zone '1:00'",
        "interval '1' day DEFAULT interval(3) '1'",
        "pg_catalog.int4 '1' DEFAULT char(3) 'x'",
        "s.t(3) 'x' DEFAULT t(3) 'x'",
    ]
    .map(cycle);
    assert_accepts(&accepted.iter().map(String::as_str).collect::<Vec<_>>());
}

/// gram.y `columnref: ColId indirection` and `c_expr: PARAM
/// opt_indirection` (REL_17_11 gram.y 15357): a subscripted column and a
/// parameter take each indirection element, and a `.*` is the last element
/// only (`check_indirection`; issue #87).
#[test]
fn a_subscripted_column_or_a_parameter_takes_an_indirection() {
    assert_rejects(
        &[
            "SELECT a[1].*.b FROM t",
            "SELECT a[1].*[1] FROM t",
            "SELECT $1.*.a",
            "SELECT $1.*[1]",
            "SELECT $1.a(1)",
            "SELECT $1 'x'",
        ],
        "gram.y refuses this indirection",
    );
    assert_accepts(&[
        "SELECT a[1].*, a[1].b.*, a[1][2].b.c[3].* FROM t",
        "SELECT $1.a, $1.*, $1.a.b[1].c, $1[1].a.*",
        "SELECT $1.a FROM t WHERE $1.* IS NULL",
    ]);
}

/// gram.y `set_target` and `insert_column_item` are `ColId
/// opt_indirection`, so the raw parser takes a `.*` as the last element
/// (REL_17_11 gram.y 12209, 12405; issue #87).
#[test]
fn an_assignment_target_takes_an_indirection() {
    assert_rejects(
        &[
            "UPDATE t SET a.*.b = 1",
            "UPDATE t SET a.*[1] = 1",
            "INSERT INTO t (a.*.b) VALUES (1)",
        ],
        "gram.y refuses this indirection",
    );
    assert_accepts(&[
        "UPDATE t SET a.* = 1, b[1].* = 2, c[1].d = 3",
        "UPDATE t SET (a.*, b[1].c) = (1, 2)",
        "INSERT INTO t (a.*, b[1].*, c[1].d) VALUES (1, 2, 3)",
    ]);
}

/// gram.y `qual_Op: OPERATOR '(' any_operator ')'` stands before an `a_expr`
/// or a `b_expr`, and a string literal can start it (REL_17_11 gram.y 14844,
/// 14846, 15324; issue #89).
#[test]
fn an_operator_call_takes_a_string_literal_after_its_close() {
    assert_accepts(&[
        "SELECT OPERATOR(@#@) ''",
        "SELECT 1 OPERATOR(+) '2'",
        "CREATE TABLE t (CHECK (OPERATOR(@#@) ''))",
        "SELECT 1 OPERATOR(pg_catalog.+) '2'::int",
        "SELECT OPERATOR(-) OPERATOR(-) '1'",
        "SELECT a FROM t WHERE a OPERATOR(=) 'x'",
        "SELECT 1 BETWEEN 1 OPERATOR(+) '2' AND 3",
        "CREATE TABLE t (a int DEFAULT 1 OPERATOR(+) '2')",
        "SELECT 1 OPERATOR(+) E'2', 1 OPERATOR(+) $$2$$",
        "SELECT 1 OPERATOR(=) ANY ('{1}')",
        "SELECT a FROM t ORDER BY a USING OPERATOR(<)",
    ]);
}

/// A target list can start with a string literal, and two lists in
/// parentheses come before one: `DISTINCT ON (...)` (REL_17_11 gram.y
/// `distinct_clause`) and, from 18, `RETURNING WITH (...)` (REL_18_6 gram.y
/// `returning_with_clause`; issue #107).
#[test]
fn a_target_list_takes_a_string_literal_after_a_close() {
    assert_accepts(&[
        "SELECT DISTINCT ON (a) 'x' FROM t",
        "SELECT DISTINCT ON (a, b) E'x', $$y$$ FROM t",
        "SELECT DISTINCT ON (a) a FROM t",
    ]);
    #[cfg(feature = "since-pg18")]
    assert_accepts(&[
        "DELETE FROM t RETURNING WITH (OLD AS o) 'x'",
        "UPDATE t SET a = 1 RETURNING WITH (NEW AS n) $$x$$ AS y",
        "INSERT INTO t DEFAULT VALUES RETURNING WITH (OLD AS o, NEW AS n) U&'x' a",
        "DELETE FROM t RETURNING WITH (OLD AS o) o.a",
    ]);
}

/// gram.y `Sconst` is `SCONST`, which scan.l gives for each string spelling:
/// a plain string, a continued string, an escape string and a dollar-quoted
/// string. parser.c makes a Unicode string an `SCONST` too (REL_17_11
/// parser.c 316-319). Each typed literal of `AexprConst` (REL_17_11 gram.y
/// 17223-17281), `zone_value` (1840-1877), the `CYCLE` mark values and the
/// `extract_arg` take an `Sconst` (issue #93).
#[test]
fn a_typed_literal_takes_each_sconst_spelling() {
    assert_accepts(&[
        "SELECT date E'2000-01-01'",
        "SELECT date $$x$$",
        "SELECT char(3) E'x'",
        "SELECT f(3) $$x$$",
        "SET TIME ZONE INTERVAL(3) $$1$$",
        "SELECT date 'x'\n'y'",
        "SELECT f(3) 'x'\n'y'",
        "SELECT f(3) E'x', f(3) U&'x', f(3) U&'x' UESCAPE '!'",
        "SELECT pg_catalog.int4 E'1', pg_catalog.int4 $$1$$, s.t(3) $$x$$",
        "SELECT numeric(10, 2) $$1.5$$, varchar(3) U&'x', bit(1) E'1'",
        "SELECT int4 U&'1' UESCAPE '!', text 'a'\n'b'",
        "SELECT timestamp(3) E'2000-01-01', time with time zone $$00:00$$",
        "SELECT interval $$1$$ year, interval(2) E'1 s', interval 'x'\n'y' day",
        "SELECT EXTRACT(E'year' FROM now())",
        "SET TIME ZONE E'UTC'",
        "SET TIME ZONE $$UTC$$",
        "SET TIME ZONE INTERVAL $$1$$ HOUR",
        "SET TIME ZONE INTERVAL(3) U&'1'",
        "SET TIME ZONE INTERVAL 'x'\n'y'",
        "WITH RECURSIVE c(a) AS (SELECT 1) CYCLE a SET m TO date E'x' \
         DEFAULT s.t(3) $$x$$ USING p SELECT 1",
        "WITH RECURSIVE c(a) AS (SELECT 1) CYCLE a SET m TO t(3) U&'x' \
         DEFAULT pg_catalog.text $$y$$ USING p SELECT 1",
        "SELECT 1 OPERATOR(+) U&'2', 1 OPERATOR(+) '2'\n'3'",
        "COPY t FROM U&'f' UESCAPE '!'",
    ]);
}

/// The other rules that take gram.y `Sconst` take each of its spellings too
/// (issue #93): `copy_file_name`, `func_as`, `NonReservedWord_or_Sconst`,
/// `enum_val_list`, `TriggerFuncArg`, `event_trigger_value_list`,
/// `comment_text`, `security_label`, `opt_boolean_or_string`,
/// `notify_payload`, `file_name` and the `Sconst` of the transaction, `SET`,
/// tablespace and conversion statements.
#[test]
fn each_rule_that_takes_an_sconst_takes_each_spelling() {
    assert_accepts(&[
        "COPY t FROM E'f'",
        "COPY t TO PROGRAM $$cat$$",
        "COPY t FROM 'a'\n'b' WITH (FORMAT $$csv$$)",
        "CREATE FUNCTION f() RETURNS int AS E'select 1' LANGUAGE $$sql$$",
        "CREATE FUNCTION f() RETURNS int AS U&'lib', $$sym$$ LANGUAGE c",
        "CREATE TYPE e AS ENUM (E'a', $$b$$, U&'c')",
        "ALTER TYPE e ADD VALUE E'x' BEFORE $$y$$",
        "ALTER TYPE e RENAME VALUE E'x' TO $$y$$",
        "CREATE TRIGGER tr AFTER INSERT ON t EXECUTE FUNCTION f(E'a', $$b$$)",
        "CREATE EVENT TRIGGER e ON ddl_command_start WHEN TAG IN (E'a', $$b$$) \
         EXECUTE FUNCTION f()",
        "COMMENT ON TABLE t IS $$x$$",
        "SECURITY LABEL FOR $$p$$ ON TABLE t IS E'x'",
        "EXPLAIN (FORMAT $$json$$) SELECT 1",
        "VACUUM (INDEX_CLEANUP $$on$$) t",
        "NOTIFY c, $$x$$",
        "LOAD E'lib'",
        "PREPARE TRANSACTION $$g$$",
        "COMMIT PREPARED E'g'",
        "SET x = E'a', $$b$$",
        "SET SESSION AUTHORIZATION $$r$$",
        "SET SCHEMA E's'",
        "SET NAMES $$utf8$$",
        "SET TRANSACTION SNAPSHOT $$s$$",
        "CREATE TABLESPACE s LOCATION $$/x$$",
        "CREATE CONVERSION c FOR E'a' TO $$b$$ FROM f",
        "ALTER EXTENSION e UPDATE TO $$2$$",
    ]);
}

/// gram.y `Iconst` and `SignedIconst` take only an `ICONST`. scan.l makes an
/// `ICONST` only from an integer that fits in `int32`, and an `FCONST` from a
/// larger one (`process_integer_literal`: REL_14_24 scan.l 1305 with
/// `strtoint`, REL_17_11 scan.l 1370 with `pg_strtoint32_safe`). A rule that
/// takes `NumericOnly`, `FCONST` or an expression takes both. The sign is a
/// separate token, so `-2147483648` is `'-'` and an `FCONST` (issue #96).
#[test]
fn an_iconst_takes_only_an_integer_that_fits_in_int32() {
    assert_accepts(&[
        "CREATE ROLE r SYSID 2147483647",
        "CREATE ROLE r SYSID 0002147483647",
        "CREATE ROLE r CONNECTION LIMIT -2147483647",
        "ALTER ROLE r CONNECTION LIMIT 2147483647",
        "FETCH -2147483647 FROM c",
        "FETCH ABSOLUTE 2147483647 FROM c",
        "MOVE RELATIVE -2147483647 IN c",
        "MOVE FORWARD 2147483647 FROM c",
        "MOVE BACKWARD -2147483647 FROM c",
        "ALTER TABLE t ALTER c SET STATISTICS 2147483647",
        "ALTER STATISTICS s SET STATISTICS -2147483647",
        "SELECT 1::int[2147483647]",
        "SELECT 1::int ARRAY[2147483647]",
        "SELECT CURRENT_TIME(2147483647)",
        "SELECT 1::char(2147483647)",
        "SELECT 1::timestamp(2147483647)",
        "SELECT 1::interval second(2147483647)",
        "SELECT INTERVAL(2147483647) '1'",
        "SET TIME ZONE INTERVAL(2147483647) '1'",
        "CREATE TABLE p PARTITION OF q FOR VALUES WITH (MODULUS 2147483647, REMAINDER 0)",
        "CREATE OPERATOR CLASS c FOR TYPE int USING btree AS OPERATOR 2147483647 <",
        "ALTER OPERATOR FAMILY f USING btree DROP FUNCTION 2147483647 (int)",
        // `AexprConst`, `NumericOnly`, `TriggerFuncArg`, an option value and
        // an expression take an `FCONST` too.
        "SELECT 2147483648",
        "SELECT -2147483648",
        "SELECT 1 LIMIT 2147483648",
        "SET x = -2147483648",
        "CREATE SEQUENCE s START -2147483648",
        "CREATE TRIGGER tr AFTER INSERT ON t EXECUTE FUNCTION f(2147483648)",
        "COPY t FROM STDIN WITH (x 2147483648)",
        "EXPLAIN (x 2147483648) SELECT 1",
    ]);
    assert_rejects(
        &[
            "CREATE ROLE r SYSID 2147483648",
            "CREATE ROLE r SYSID 0002147483648",
            "CREATE ROLE r CONNECTION LIMIT -2147483648",
            "ALTER ROLE r CONNECTION LIMIT 2147483648",
            "FETCH 2147483648 FROM c",
            "FETCH -2147483648 FROM c",
            "FETCH ABSOLUTE 2147483648 FROM c",
            "MOVE RELATIVE -2147483648 IN c",
            "MOVE FORWARD 2147483648 FROM c",
            "MOVE BACKWARD -2147483648 FROM c",
            "ALTER TABLE t ALTER c SET STATISTICS 2147483648",
            "ALTER TABLE t ALTER 2147483648 SET STATISTICS 1",
            "ALTER STATISTICS s SET STATISTICS -2147483648",
            "SELECT 1::int[2147483648]",
            "SELECT 1::int ARRAY[2147483648]",
            "SELECT CURRENT_TIMESTAMP(2147483648)",
            "SELECT LOCALTIME(2147483648)",
            "SELECT 1::char(2147483648)",
            "SELECT 1::float(2147483648)",
            "SELECT 1::timestamp(2147483648)",
            "SELECT 1::interval second(2147483648)",
            "SELECT INTERVAL(2147483648) '1'",
            "SET TIME ZONE INTERVAL(2147483648) '1'",
            "CREATE TABLE p PARTITION OF q FOR VALUES WITH (MODULUS 2147483648, REMAINDER 0)",
            "CREATE OPERATOR CLASS c FOR TYPE int USING btree AS OPERATOR 2147483648 <",
            "CREATE OPERATOR CLASS c FOR TYPE int USING btree AS FUNCTION 2147483648 f(int)",
            "ALTER OPERATOR FAMILY f USING btree DROP OPERATOR 2147483648 (int, int)",
        ],
        "an Iconst takes only an integer that fits in int32",
    );
}

/// From 16 an integer can have a `0x`, `0o` or `0b` prefix and `_`
/// separators, and scan.l applies the same `int32` limit to each form
/// (REL_16_15 scan.l 395-410 and `process_integer_literal`; issue #96).
#[cfg(feature = "since-pg16")]
#[test]
fn an_iconst_takes_each_integer_form_that_fits_in_int32() {
    assert_accepts(&[
        "CREATE ROLE r SYSID 0x7FFFFFFF",
        "CREATE ROLE r SYSID 0x0_7fff_ffff",
        "CREATE ROLE r SYSID 0o17777777777",
        "CREATE ROLE r SYSID 0b1111111111111111111111111111111",
        "CREATE ROLE r SYSID 2_147_483_647",
        "CREATE ROLE r SYSID 0_002_147_483_647",
        "CREATE ROLE r CONNECTION LIMIT -0x7FFFFFFF",
        "SELECT 0x80000000",
        "SELECT -0o20000000000",
        "SELECT 1 LIMIT 0b10000000000000000000000000000000",
        "SET x = 2_147_483_648",
    ]);
    assert_rejects(
        &[
            "CREATE ROLE r SYSID 0x80000000",
            "CREATE ROLE r SYSID 0X0000_8000_0000",
            "CREATE ROLE r SYSID 0o20000000000",
            "CREATE ROLE r SYSID 0b10000000000000000000000000000000",
            "CREATE ROLE r SYSID 2_147_483_648",
            "CREATE ROLE r CONNECTION LIMIT -0x80000000",
            "FETCH 0o20000000000 FROM c",
            "SELECT 1::int[0x8000_0000]",
        ],
        "an Iconst takes only an integer that fits in int32",
    );
}

/// Four places take a set of words that is smaller than every keyword (issue
/// #262): gram.y `extract_arg`, `utility_option_name`, `utility_option_arg` and
/// the `NonReservedWord_or_Sconst` after `LANGUAGE`.
#[test]
fn extract_language_and_utility_options_take_the_words_of_gram_y() {
    assert_rejects(
        &[
            "SELECT EXTRACT(select FROM a)",
            "SELECT EXTRACT(abort FROM a)",
            "SELECT EXTRACT(between FROM a)",
            "SELECT EXTRACT(left FROM a)",
            "SELECT EXTRACT(zone FROM a)",
        ],
        "the field is no IDENT",
    );
    assert_accepts(&[
        "SELECT EXTRACT(YEAR FROM a), EXTRACT(month FROM a), EXTRACT(day FROM a)",
        "SELECT EXTRACT(hour FROM a), EXTRACT(minute FROM a), EXTRACT(second FROM a)",
        "SELECT EXTRACT(epoch FROM a), EXTRACT(\"select\" FROM a), EXTRACT('dow' FROM a)",
        "SELECT EXTRACT(U&\"\\0065poch\" FROM a)",
        // A keyword of pgtk-sql, and a plain name to PostgreSQL.
        "SELECT EXTRACT(hash FROM a)",
    ]);
    assert_rejects(
        &[
            "VACUUM (select) t",
            "VACUUM (full, table) t",
            "ANALYZE (select) t",
            "CLUSTER (select) t",
            "REINDEX (select) TABLE t",
            "ANALYZE (verbose default) t",
            "ANALYZE (verbose select) t",
            "VACUUM (verbose default) t",
        ],
        "the word is reserved",
    );
    assert_accepts(&[
        "VACUUM (full, freeze, analyze, analyse, \"select\") t",
        "ANALYZE (verbose, analyze true, skip_locked off, a on, b false, c left, d 1, e 'x') t",
        "CLUSTER (verbose) t",
        "REINDEX (verbose, concurrently, tablespace a) TABLE t",
    ]);
    assert_rejects(
        &[
            "CREATE FUNCTION f() RETURNS int LANGUAGE select AS 'x'",
            "CREATE FUNCTION f() RETURNS int AS 'x' LANGUAGE default",
            "CREATE PROCEDURE p() LANGUAGE table AS 'x'",
        ],
        "the word is reserved",
    );
    assert_accepts(&[
        "CREATE FUNCTION f() RETURNS int LANGUAGE sql AS 'x'",
        "CREATE FUNCTION f() RETURNS int LANGUAGE left AS 'x'",
        "CREATE FUNCTION f() RETURNS int LANGUAGE 'select' AS 'x'",
        "CREATE PROCEDURE p() LANGUAGE \"select\" AS 'x'",
    ]);
}

/// `createdb_opt_item` takes a `SignedIconst` at 14 (REL_14_24 gram.y 10203)
/// and a `NumericOnly` from 15 (commit 34fa0ddae5c, back-patched to 15.1).
#[test]
fn a_createdb_option_number_takes_a_float_from_15() {
    assert_accepts(&[
        "CREATE DATABASE d OID = 2147483647",
        "ALTER DATABASE d CONNECTION LIMIT -2147483647",
    ]);
    let wide = [
        "CREATE DATABASE d OID = 2147483648",
        "ALTER DATABASE d CONNECTION LIMIT -2147483648",
    ];
    if cfg!(feature = "since-pg15") {
        assert_accepts(&wide);
    } else {
        assert_rejects(&wide, "a createdb option number is a SignedIconst at 14");
    }
}

/// scan.l `<xb,xh,xq,xe,xus>{quote}` (REL_17_11 scan.l 588-606) looks for a
/// `quotecontinue` after each string kind, so an escape, a bit, a hex and a
/// Unicode string continue over a newline as one constant, as a plain string
/// does. The continued part keeps the rules of the first part: in
/// `E'a'` newline `'\''` the `\'` is an escaped quote. A continuation needs a
/// newline, takes no block comment, and starts with a plain quote.
#[test]
fn each_string_kind_continues_over_a_newline() {
    assert_accepts(&[
        "SELECT E'a'\n'b'",
        "SELECT E'a'\n'\\''",
        "SELECT E'a' -- c\n  'b'\n'c'",
        "SELECT E'\\\n'",
        "SELECT B'1'\n'0'",
        "SELECT B'1'\n'0'\n'1'",
        "SELECT X'1'\n'F'",
        "SELECT U&'a'\n'b'",
        "SELECT U&'a'\n'!0061' UESCAPE '!'",
        "SELECT date E'a'\n'b'",
        "SELECT f(3) E'x'\n'y'",
        "COPY t FROM E'a'\n'b'",
        "SELECT X'1'\n'F' :: int",
    ]);
    assert_rejects(
        &[
            "SELECT 'a'\nE'b'",
            "SELECT E'a' /* c */\n'b'",
            "SELECT B'1' '0'",
            "SELECT E'a' 'b'",
            "SELECT U&'a'\nU&'b'",
        ],
        "a continuation needs a newline and a plain quote",
    );
}

/// `base_yylex` (`parser.c`) reads the string after `UESCAPE` with
/// `core_yylex` and asks for an `SCONST` (REL_17_11 parser.c 268-274): a
/// plain, a continued, an escape or a dollar-quoted string. The escape
/// character is the value of the string.
#[test]
fn uescape_takes_each_simple_string_spelling() {
    assert_accepts(&[
        "SELECT U&'x' UESCAPE E'!'",
        "SELECT U&'x' UESCAPE $$!$$",
        "SELECT U&'x' UESCAPE $t$!$t$",
        "SELECT U&'x' UESCAPE E'\\x21'",
        "SELECT U&'x' UESCAPE E'\\041'",
        "SELECT U&'x' UESCAPE E'\\u0021'",
        "SELECT U&'x' UESCAPE ''\n'!'",
        "SELECT 1 AS U&\"x\" UESCAPE E'!'",
        "SELECT 1 AS U&\"x\" UESCAPE $$!$$",
    ]);
    assert_rejects(
        &[
            "SELECT U&'x' UESCAPE U&'!'",
            "SELECT U&'x' UESCAPE B'1'",
            "SELECT U&'x' UESCAPE E'!!'",
            "SELECT U&'x' UESCAPE '!'\n'!'",
            "SELECT U&'x' UESCAPE E'\\''",
            "SELECT U&'x' UESCAPE $$ $$",
        ],
        "the UESCAPE string is no SCONST, or its value is no escape character",
    );
}

/// `\v` is an escape of `E'...'` from 17 (REL_17_11 scan.l 1420; REL_16_15
/// scan.l `unescape_single_char` has no `case 'v'`). Before 17 it is `v`,
/// which is a valid escape character; from 17 it is a vertical tab, which
/// is white space.
#[test]
fn the_v_escape_of_an_escape_string_follows_the_version() {
    let source = "SELECT U&'x' UESCAPE E'\\v'";
    if cfg!(feature = "since-pg17") {
        assert_rejects(&[source], "a vertical tab is no escape character");
    } else {
        assert_accepts(&[source]);
    }
}

/// gram.y `NonReservedWord_or_Sconst` (REL_17_11 gram.y 1885) is a string
/// constant or a word that is not a reserved keyword. `ALTER EXTENSION ...
/// UPDATE TO`, `CREATE EXTENSION ... VERSION` and the `FOR` provider of
/// `SECURITY LABEL` take it (`alter_extension_opt_item`,
/// `create_extension_opt_item`, `opt_provider`).
#[test]
fn a_non_reserved_word_or_sconst_takes_each_word_and_string() {
    assert_accepts(&[
        "ALTER EXTENSION e UPDATE TO v2",
        "ALTER EXTENSION e UPDATE TO \"2.0\"",
        "ALTER EXTENSION e UPDATE TO int",
        "ALTER EXTENSION e UPDATE TO E'2'",
        "CREATE EXTENSION e VERSION v2",
        "CREATE EXTENSION e VERSION int",
        "SECURITY LABEL FOR selinux ON TABLE t IS 'x'",
        "SECURITY LABEL FOR \"p\" ON TABLE t IS 'x'",
        "SECURITY LABEL FOR int ON TABLE t IS 'x'",
        "SECURITY LABEL FOR left ON TABLE t IS 'x'",
        "SECURITY LABEL FOR E'p' ON TABLE t IS 'x'",
    ]);
    assert_rejects(
        &[
            "ALTER EXTENSION e UPDATE TO select",
            "CREATE EXTENSION e VERSION select",
            "CREATE EXTENSION e VERSION table",
            "SECURITY LABEL FOR select ON TABLE t IS 'x'",
            "SECURITY LABEL FOR 1 ON TABLE t IS 'x'",
        ],
        "a reserved keyword is no NonReservedWord",
    );
}

/// gram.y `DoStmt: DO dostmt_opt_list` (REL_17_11 gram.y 9037-9060), with
/// `dostmt_opt_item: Sconst | LANGUAGE NonReservedWord_or_Sconst`. The body
/// is any `Sconst`, the language any `NonReservedWord_or_Sconst`, and the
/// items come in any order and any number: the raw parser leaves a missing
/// or repeated body or language to `ExecuteDoStmt` (issue #102).
#[test]
fn do_takes_a_list_of_sconst_bodies_and_languages() {
    assert_accepts(&[
        "DO $$BEGIN NULL; END$$",
        "DO 'BEGIN NULL; END'",
        "DO LANGUAGE plpgsql 'BEGIN NULL; END'",
        "DO 'BEGIN NULL; END' LANGUAGE plpgsql",
        "DO E'BEGIN NULL; END'",
        "DO U&'BEGIN NULL; END'",
        "DO U&'BEGIN NULL; END' UESCAPE '!'",
        "DO 'BEGIN NULL;'\n' END'",
        "DO $body$BEGIN NULL; END$body$ LANGUAGE 'plpgsql'",
        "DO LANGUAGE E'plpgsql' $$BEGIN NULL; END$$",
        "DO LANGUAGE \"plpgsql\" 'x'",
        // A COL_NAME and a TYPE_FUNC_NAME keyword are each a NonReservedWord.
        "DO LANGUAGE int 'x'",
        "DO LANGUAGE left 'x'",
        // gram.y takes any non-empty list of items.
        "DO LANGUAGE plpgsql",
        "DO 'x' 'y'",
        "DO LANGUAGE a 'x' LANGUAGE b",
        "DO LANGUAGE a LANGUAGE b 'x' 'y'",
    ]);
    assert_rejects(
        &[
            "DO",
            "DO LANGUAGE",
            "DO LANGUAGE select 'x'",
            "DO 'x' LANGUAGE table",
            "DO 1",
            "DO x",
            "DO X'00'",
            "DO B'1'",
            "DO LANGUAGE 1 'x'",
        ],
        "a DO item is an Sconst or LANGUAGE NonReservedWord_or_Sconst",
    );
}

/// `base_yylex` reads `WITH` before `TIME` or `ORDINALITY` as `WITH_LA`, which
/// `GrantRoleStmt` does not take (issue #263). Before 16 the only option is
/// `ADMIN OPTION`.
#[test]
fn the_first_grant_role_option_is_not_time_or_ordinality() {
    assert_rejects(
        &[
            "GRANT a TO b WITH TIME TRUE",
            "GRANT a TO b WITH time OPTION",
            "GRANT a TO b WITH ORDINALITY FALSE",
            "GRANT a TO b WITH TIME TRUE, ADMIN TRUE",
        ],
        "GrantRoleStmt takes no WITH_LA",
    );
    assert_accepts(&["GRANT a TO b WITH ADMIN OPTION GRANTED BY c"]);
    #[cfg(feature = "since-pg16")]
    assert_accepts(&[
        "GRANT a TO b WITH ADMIN TRUE, TIME TRUE, ORDINALITY OPTION",
        "GRANT a TO b WITH \"time\" TRUE",
        "GRANT a TO b WITH INHERIT FALSE GRANTED BY c",
        "GRANT a TO b WITH select TRUE",
    ]);
}

/// The statements that PostgreSQL rejects and that the strict differential
/// check found accepted (issue #95), with forms near them.
#[test]
fn over_acceptances_of_the_strict_differential_check_are_rejected() {
    assert_rejects(
        &[
            // parser.c `str_udeescape`: an incorrect escape in `U&'...'`.
            "SELECT U&'wrong: \\061'",
            "SELECT U&'wrong: \\+0061'",
            "SELECT U&'wrong: \\db99'",
            "SELECT U&'wrong: \\db99xy'",
            "SELECT U&'wrong: \\db99\\\\'",
            "SELECT U&'wrong: \\db99\\0061'",
            "SELECT U&'wrong: \\+00db99\\+000061'",
            "SELECT U&'wrong: \\+2FFFFF'",
            "SELECT U&'wrong: \\0000'",
            "SELECT U&'wrong: \\dc00'",
            "SELECT U&'wrong: !061' UESCAPE '!'",
            "SELECT U&'it''s \\061'",
            "CREATE TABLE t (a text DEFAULT U&'\\061')",
            "COMMENT ON TABLE t IS U&'\\061'",
            // scan.l: an incorrect `\u` or `\U` escape in `E'...'`.
            "SELECT E'wrong: \\u061'",
            "SELECT E'wrong: \\U0061'",
            "SELECT E'wrong: \\udb99'",
            "SELECT E'wrong: \\udb99xy'",
            "SELECT E'wrong: \\udb99\\\\'",
            "SELECT E'wrong: \\udb99\\u0061'",
            "SELECT E'wrong: \\U0000db99\\U00000061'",
            "SELECT E'wrong: \\U002FFFFF'",
            "SELECT E'wrong: \\u0000'",
            "SELECT E'wrong: \\udc00'",
            "SELECT E'wrong: \\udb99'''",
            "COMMENT ON TABLE t IS E'\\u061'",
            // gram.y `func_expr`: `WITHIN GROUP` with an argument `ORDER BY`,
            // `DISTINCT` or `VARIADIC`.
            "SELECT percentile_cont(p ORDER BY p) WITHIN GROUP (ORDER BY x) FROM t",
            "SELECT f(DISTINCT a) WITHIN GROUP (ORDER BY x) FROM t",
            "SELECT f(VARIADIC a) WITHIN GROUP (ORDER BY x) FROM t",
            "SELECT f(a, VARIADIC b) WITHIN GROUP (ORDER BY x) FROM t",
            "SELECT f(ALL a ORDER BY a) WITHIN GROUP (ORDER BY x) FROM t",
            // gram.y `insertSelectOptions`: `WITH TIES` and `SKIP LOCKED`.
            "SELECT a FROM t ORDER BY a FETCH FIRST 1 ROW WITH TIES FOR UPDATE SKIP LOCKED",
            "SELECT a FROM t ORDER BY a FOR UPDATE SKIP LOCKED FETCH FIRST 1 ROW WITH TIES",
            "SELECT a FROM t ORDER BY a FETCH FIRST ROW WITH TIES FOR SHARE FOR UPDATE SKIP LOCKED",
            "(SELECT a FROM t FOR UPDATE SKIP LOCKED) ORDER BY a FETCH FIRST 1 ROW WITH TIES",
            // `CURRENT_SCHEMA` is no `ColId`.
            "CREATE PUBLICATION p FOR TABLE CURRENT_SCHEMA",
            "DROP TABLE current_schema",
        ],
        "PostgreSQL rejects it",
    );
    #[cfg(feature = "since-pg15")]
    assert_rejects(
        &[
            "CREATE PUBLICATION p FOR TABLE s.t, CURRENT_SCHEMA",
            "ALTER PUBLICATION p ADD TABLE t, current_schema",
        ],
        "a table object is no CURRENT_SCHEMA",
    );
    assert_accepts(&[
        "SELECT U&'d\\0061t\\+000061'",
        "SELECT U&'d!0061t\\+000061' UESCAPE '!'",
        "SELECT U&'\\061' UESCAPE '!'",
        "SELECT U&'\\d83d\\de00'",
        "SELECT U&'it''s'",
        "SELECT E'd\\u0061t\\U00000061'",
        "SELECT E'\\ud83d\\ude00'",
        "SELECT E'\\\\u061'",
        "SELECT E'\\''",
        "SELECT E'\\x41\\101\\n'",
        "SELECT percentile_cont(0.5) WITHIN GROUP (ORDER BY x) FROM t",
        "SELECT f(ALL a) WITHIN GROUP (ORDER BY x) FROM t",
        "SELECT string_agg(a, ',' ORDER BY a) FROM t",
        "SELECT a FROM t ORDER BY a FETCH FIRST 1 ROW WITH TIES FOR UPDATE NOWAIT",
        "SELECT a FROM t ORDER BY a FETCH FIRST 1 ROW ONLY FOR UPDATE SKIP LOCKED",
        "SELECT a FROM t ORDER BY a LIMIT 1 FOR UPDATE SKIP LOCKED",
        "SELECT current_schema",
        "SELECT current_schema()",
        "SELECT * FROM \"current_schema\".t",
        "SELECT * FROM current_schema()",
        "DROP TABLE \"current_schema\"",
    ]);
    #[cfg(feature = "since-pg15")]
    assert_accepts(&[
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA CURRENT_SCHEMA",
        "CREATE PUBLICATION p FOR TABLES IN SCHEMA s, CURRENT_SCHEMA",
        "CREATE PUBLICATION p FOR TABLE t, \"current_schema\"",
    ]);
    // scan.l: a zero-length delimited identifier is a lexical error.
    for source in [
        "CREATE TABLE i_am_a_failure() USING \"\"",
        "SELECT 1 AS \"\"",
        "SELECT 1 AS U&\"\"",
    ] {
        assert!(
            lex(source).errors().next().is_some(),
            "{source:?} must not lex"
        );
        #[cfg(feature = "postgres-oracle")]
        assert!(
            pgtk_oracle::parse_error(source).is_some(),
            "PostgreSQL accepts {source:?}"
        );
    }
    assert_accepts(&["SELECT 1 AS \"\"\"\"", "SELECT 1 AS \"a\"\"\""]);
}

/// gram.y `opt_routine_body: BEGIN_P ATOMIC routine_body_stmt_list END_P`,
/// with `routine_body_stmt_list: routine_body_stmt_list routine_body_stmt ';'
/// | EMPTY` and `routine_body_stmt: stmt | ReturnStmt`. `stmt` can be empty,
/// and it does not hold `TransactionStmtLegacy` (`BEGIN`, `END`). The rules
/// are the same from 14 to 19 (REL_14_24 gram.y 7942-7981, REL_17_11 gram.y
/// 8731-8770; issue #97).
#[test]
fn a_begin_atomic_body_holds_statements_that_end_in_a_semicolon() {
    let accepted = [
        "CREATE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; END",
        "CREATE OR REPLACE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; SELECT 2; END",
        "CREATE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC RETURN 1; END",
        "CREATE FUNCTION f() RETURNS boolean BEGIN ATOMIC ; END",
        "CREATE FUNCTION f() RETURNS boolean BEGIN ATOMIC ; ; SELECT 1; ; END",
        "CREATE FUNCTION f(x int) RETURNS boolean LANGUAGE sql \
         BEGIN ATOMIC SELECT CASE WHEN x % 2 = 0 THEN true ELSE false END; END",
        "CREATE FUNCTION f() RETURNS SETOF int LANGUAGE sql STABLE \
         BEGIN ATOMIC SELECT * FROM t; END",
        "CREATE FUNCTION f(a int) RETURNS void LANGUAGE sql \
         BEGIN ATOMIC INSERT INTO t SELECT a + $1; END",
        "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC COMMIT; START TRANSACTION; END",
        "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC \
         CREATE FUNCTION g() RETURNS int BEGIN ATOMIC SELECT 1; END; END",
        "CREATE PROCEDURE p() LANGUAGE sql \
         BEGIN ATOMIC INSERT INTO t VALUES (1); DELETE FROM t; END",
        "CREATE OR REPLACE PROCEDURE p(x int) BEGIN ATOMIC UPDATE t SET a = x; END",
        "CREATE PROCEDURE p() BEGIN ATOMIC END",
    ];
    assert_accepts(&accepted);
    // The formatted text parses again to the same text, and PostgreSQL
    // accepts it.
    for source in accepted {
        let lexed = lex(source);
        let mut input = lexed.input();
        let parsed = Statement::parse(&mut input).expect("strict statement");
        let once = pgtk_sql::formatter::format_tokens_sql(parsed.ast(), Default::default());
        let relexed = lex(&once);
        let mut reinput = relexed.input();
        let reparsed = Statement::parse(&mut reinput)
            .unwrap_or_else(|error| panic!("formatted {once:?} does not parse: {error}"));
        assert!(reinput.is_eof(), "formatted {once:?} left input");
        let twice = pgtk_sql::formatter::format_tokens_sql(reparsed.ast(), Default::default());
        assert_eq!(once, twice, "formatting {source:?} is not a fixed point");
        #[cfg(feature = "postgres-oracle")]
        if let Some(error) = pgtk_oracle::parse_error(&once) {
            panic!("PostgreSQL rejects the formatted {once:?}: {error}");
        }
    }
    assert_rejects(
        &[
            "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT 1 END",
            "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT 1;",
            "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC BEGIN; END",
            "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC BEGIN; COMMIT; END",
            "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT 1; END TRANSACTION",
            "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC RETURN; END",
            "CREATE FUNCTION f() RETURNS int BEGIN ATOMIC SELECT 1; END RETURN 1",
            "CREATE PROCEDURE p() BEGIN ATOMIC SELECT 1 END",
        ],
        "a routine body statement ends in a `;` and is a gram.y `stmt`",
    );
}

/// Asserts that each of `sources` is a lexical error, and that the raw parser
/// of the target version rejects it.
fn assert_lex_errors(sources: &[&str]) {
    for source in sources {
        assert!(
            lex(source).errors().next().is_some(),
            "{source:?} must not lex"
        );
        #[cfg(feature = "postgres-oracle")]
        assert!(
            pgtk_oracle::parse_error(source).is_some(),
            "PostgreSQL accepts {source:?}"
        );
    }
}

/// scan.l `ident_start [A-Za-z\200-\377_]` and `ident_cont
/// [A-Za-z\200-\377_0-9\$]` (REL_17_11 scan.l 346-349; REL_14_24 scan.l
/// 344-347 has the same rules). A byte with the high bit set is an identifier
/// character, so each non-ASCII character of a UTF-8 source is one, and `$`
/// continues an identifier. Thus `a$$x$$` is one identifier, not an
/// identifier and a dollar-quoted string. Found by string-agent.
#[test]
fn an_identifier_takes_each_character_of_scan_l() {
    assert_accepts(&[
        "SELECT a$b",
        "SELECT a$b$c FROM t",
        "SELECT _$",
        "SELECT a$1",
        "SELECT a$$x$$",
        "SELECT é",
        "SELECT naïve FROM t",
        "SELECT 日本",
        "SELECT a.é",
        "SELECT é$1",
        "SELECT 1 AS é",
        "SELECT 1 é",
        "SELECT U&\"x\" FROM é.ü",
        "CREATE TABLE é (naïve int)",
        "SELECT $1 a",
    ]);
}

/// scan.l `dolq_start [A-Za-z\200-\377_]` and `dolq_cont
/// [A-Za-z\200-\377_0-9]` (REL_17_11 scan.l 299-300; REL_14_24 scan.l
/// 296-297). A tag holds no `$`. Found by string-agent.
#[test]
fn a_dollar_quote_tag_takes_each_character_of_scan_l() {
    assert_accepts(&[
        "SELECT $é$x$é$",
        "SELECT $é$1x$é$",
        "SELECT $a1$x$a1$",
        "SELECT $_$x$_$",
        "SELECT $日本$x$日本$",
        "SELECT $a$b$x$a$b$",
    ]);
}

/// From 15 a number or a parameter that an identifier follows directly is a
/// lexical error (scan.l `integer_junk`, `numeric_junk`, `real_junk` and
/// `param_junk`, REL_17_11 scan.l 435-438), and an identifier can start with
/// a non-ASCII character. Before 15 there are no such rules, so `123é` is
/// `123` with the alias `é` (REL_14_24 scan.l).
#[test]
fn a_number_before_a_non_ascii_identifier_follows_the_version() {
    let sources = [
        "SELECT 123é",
        "SELECT 123日",
        "SELECT 1.5é",
        "SELECT 1e5é",
        "SELECT 0x1é",
        "SELECT $1é",
        "SELECT $1a",
        "SELECT $1é$x$1é$",
    ];
    if cfg!(feature = "since-pg15") {
        assert_lex_errors(&sources);
    } else {
        assert_accepts(&sources);
    }
}

/// scan.l verifies the value of an `E'...'` string when an octal or a
/// hexadecimal escape gives a zero byte or a byte with the high bit set
/// (`saw_non_ascii`, then `pg_verifymbstr` at the closing quote: REL_17_11
/// scan.l 627-636 and 735-750; REL_14_24 scan.l 588-597). In a UTF8 database
/// a zero byte or a byte sequence that is not UTF-8 is "invalid byte
/// sequence for encoding". The check reads the whole value of a continued
/// string, also the string after `UESCAPE`. Found by string-agent.
#[test]
fn an_escape_string_value_is_valid_utf8_without_a_zero_byte() {
    assert_rejects(
        &[
            "SELECT E'\\0'",
            "SELECT E'\\400'",
            "SELECT E'\\777'",
            "SELECT E'\\x00'",
            "SELECT E'\\377'",
            "SELECT E'\\xff'",
            "SELECT E'\\303'",
            "SELECT E'é\\377'",
            "SELECT E'\\u00e9\\303'",
            "SELECT E'a'\n'\\303'",
            "SELECT date E'\\xff'",
            "COMMENT ON TABLE t IS E'\\xff'",
            "SELECT U&'x' UESCAPE E'\\0'",
            "SELECT U&'x' UESCAPE E'\\377'",
        ],
        "the value is no valid UTF-8 or holds a zero byte",
    );
    assert_accepts(&[
        "SELECT E'\\303\\251'",
        "SELECT E'\\x41\\xc3\\xa9'",
        "SELECT E'\\303'\n'\\251'",
        "SELECT E'\\001'",
        "SELECT E'\\é'",
    ]);
}

/// gram.y `merge_insert` takes the `insert_column_list` of a plain INSERT:
/// `insert_column_item: ColId opt_indirection` (REL_17_11 gram.y 12596;
/// REL_15_19 gram.y 12207). Found by submission-agent (rules.sql).
#[cfg(feature = "since-pg15")]
#[test]
fn a_merge_insert_column_takes_an_indirection() {
    let merge = "MERGE INTO t USING s ON t.a = s.a WHEN NOT MATCHED THEN INSERT";
    let accepted = [
        format!("{merge} (filling[1], id) VALUES (1, 2)"),
        format!("{merge} (f.x, id) VALUES (1, 2)"),
        format!("{merge} (f[1:2].x) VALUES (1)"),
        format!("{merge} (f.*) VALUES (1)"),
        format!("{merge} (value) VALUES (1)"),
        format!("{merge} (a, b) VALUES (1, 2)"),
    ];
    assert_accepts(&accepted.iter().map(String::as_str).collect::<Vec<_>>());
    let rejected = [
        format!("{merge} (select) VALUES (1)"),
        format!("{merge} (left) VALUES (1)"),
    ];
    assert_rejects(
        &rejected.iter().map(String::as_str).collect::<Vec<_>>(),
        "a column name is a ColId",
    );
}

/// `base_yylex` (`parser.c`) decodes each `U&"..."` identifier with
/// `str_udeescape`, with the escape character of its `UESCAPE` clause or `\`
/// (REL_17_11 parser.c 315-343; REL_14_24 has the same rules), and refuses an
/// incorrect Unicode escape in each identifier position. The check is the
/// check of a `U&'...'` string. Found by diff-agent.
#[test]
fn a_unicode_identifier_with_an_incorrect_escape_is_refused() {
    assert_rejects(
        &[
            "SELECT U&\"\\061\" FROM t",
            "SELECT a FROM U&\"\\061\"",
            "CREATE TABLE U&\"\\db99\" (a int)",
            "SELECT 1 AS U&\"\\0000\"",
            "SELECT 1 U&\"\\+2FFFFF\"",
            "SELECT U&\"\\dc00\"()",
            "SELECT x::U&\"\\061\"",
            "SELECT t.U&\"\\061\" FROM t",
            "GRANT r TO U&\"\\061\"",
            "SELECT 1 AS U&\"!061\" UESCAPE '!'",
        ],
        "str_udeescape refuses the escape",
    );
    assert_accepts(&[
        "SELECT U&\"\\0061\" FROM U&\"\\+000074\"",
        "SELECT U&\"\\d83d\\de00\"",
        "SELECT U&\"a\\\\b\"",
        "SELECT 1 AS U&\"\\\" UESCAPE '!'",
        "SELECT 1 AS U&\"\\061\" UESCAPE '!'",
        "SELECT 1 AS U&\"d!0061t\" UESCAPE '!'",
    ]);
}

/// A `type_func_name_keyword` is no gram.y `ColId`, so it names a function in
/// FROM and never a relation (issue #260).
#[test]
fn a_type_func_name_keyword_is_no_relation() {
    for keyword in [
        "authorization",
        "binary",
        "concurrently",
        "cross",
        "freeze",
        "full",
        "ilike",
        "inner",
        "is",
        "isnull",
        "join",
        "left",
        "like",
        "natural",
        "notnull",
        "outer",
        "overlaps",
        "right",
        "similar",
        "tablesample",
        "verbose",
    ] {
        let rejected = [
            format!("SELECT * FROM {keyword}"),
            format!("SELECT * FROM {keyword} AS x"),
            format!("SELECT * FROM {keyword} *"),
            format!("SELECT * FROM {keyword}.t"),
            format!("SELECT * FROM {keyword} TABLESAMPLE system (1)"),
            format!("SELECT * FROM a JOIN {keyword} ON true"),
            format!("DELETE FROM a USING {keyword}"),
            format!("UPDATE a SET b = 1 FROM {keyword}"),
            format!("CREATE STATISTICS s ON a, b FROM {keyword}"),
        ];
        assert_rejects(
            &rejected.iter().map(String::as_str).collect::<Vec<_>>(),
            "the keyword is no ColId",
        );
        let accepted = [
            format!("SELECT * FROM {keyword}(1)"),
            format!("SELECT * FROM {keyword}(1) WITH ORDINALITY AS x (a, b)"),
            format!("SELECT * FROM a LEFT JOIN {keyword}(1) ON true"),
            format!("SELECT * FROM LATERAL {keyword}(1) x"),
            format!("SELECT * FROM ROWS FROM ({keyword}(1))"),
            format!("SELECT * FROM \"{keyword}\" AS x"),
            format!("SELECT * FROM a.{keyword}"),
        ];
        assert_accepts(&accepted.iter().map(String::as_str).collect::<Vec<_>>());
    }
}

/// kwlist.h makes `current_schema` a `TYPE_FUNC_NAME_KEYWORD` (REL_17_11
/// kwlist.h 115; REL_14_24 has the same class), so it is no `ColId`.
/// pgtk-sql lexes it as that keyword, so no `ColId` takes it: a dotted name,
/// a FROM name with a dot, a subscript, an alias, a window name, an INSERT
/// target and a column definition. As an expression and as a function name
/// it is gram.y
/// `SQLValueFunction` and `type_function_name`, and a quoted
/// `"current_schema"` is a plain name. Found by diff-agent.
#[test]
fn current_schema_is_no_col_id() {
    assert_rejects(
        &[
            "SELECT * FROM current_schema.t",
            "SELECT current_schema.x FROM t",
            "SELECT Current_Schema.x FROM t",
            "SELECT current_schema.*",
            "SELECT current_schema.f()",
            "SELECT current_schema.t 'x'",
            "SELECT current_schema[1]",
            "SELECT * FROM current_schema.f()",
            "SELECT * FROM current_schema.b.c.d()",
            "SELECT * FROM current_schema *",
            "SELECT * FROM current_schema TABLESAMPLE system (1)",
            "SELECT * FROM current_schema AS x TABLESAMPLE system (1)",
            "SELECT * FROM t current_schema",
            "SELECT * FROM t AS current_schema",
            "SELECT * FROM generate_series(1, 2) AS current_schema",
            "SELECT * FROM generate_series(1, 2) current_schema",
            "SELECT * FROM (SELECT 1) AS current_schema",
            "SELECT x FROM t WINDOW current_schema AS ()",
            "SELECT x FROM t WINDOW w AS (current_schema)",
            "UPDATE t current_schema SET a = 1",
            "UPDATE t AS current_schema SET a = 1",
            "DELETE FROM t AS current_schema",
            "INSERT INTO t (current_schema) VALUES (1)",
            "CREATE TABLE t (current_schema int)",
            "ALTER TABLE t ADD COLUMN current_schema int",
        ],
        "current_schema is no ColId",
    );
    #[cfg(feature = "since-pg15")]
    assert_rejects(
        &["MERGE INTO t AS current_schema USING s ON true WHEN MATCHED THEN DELETE"],
        "current_schema is no ColId",
    );
    assert_accepts(&[
        "SELECT current_schema",
        "SELECT current_schema()",
        "SELECT current_schema::text",
        "SELECT current_schema 'x'",
        "SELECT CAST(1 AS current_schema)",
        "SELECT a FROM t ORDER BY current_schema",
        "SELECT t.current_schema FROM t",
        "SELECT 1 AS current_schema",
        "SELECT * FROM current_schema",
        "SELECT * FROM current_schema AS x",
        "SELECT * FROM current_schema x",
        "SELECT * FROM current_schema()",
        "SELECT * FROM a.b.c.current_schema()",
        "CREATE INDEX ON t (current_schema)",
        "SET search_path = current_schema",
        "SELECT \"current_schema\"[1]",
        "SELECT * FROM \"current_schema\".t",
        "SELECT \"current_schema\".x FROM t",
    ]);
}

/// The column names of a table, function-table or subquery alias, of a CTE,
/// a view, a materialized view, a CREATE TABLE AS and a JOIN USING, and the
/// name of a CTE, are `ColId`s in gram.y (`name_list`, `columnList`,
/// `TableFuncElement`), so each refuses an unquoted `current_schema`.
#[test]
fn current_schema_is_no_column_name_of_a_list() {
    assert_rejects(
        &[
            "SELECT * FROM t AS x (current_schema)",
            "SELECT * FROM t AS x (a, current_schema)",
            "SELECT * FROM t x (current_schema)",
            "SELECT * FROM (SELECT 1) AS s (current_schema)",
            "SELECT * FROM generate_series(1, 2) AS x (current_schema)",
            "SELECT * FROM generate_series(1, 2) x (a, current_schema)",
            "SELECT * FROM generate_series(1, 2) AS x (current_schema int)",
            "SELECT * FROM ROWS FROM (f()) AS x (current_schema)",
            "WITH current_schema AS (SELECT 1) SELECT 1",
            "WITH current_schema (a) AS (SELECT 1) SELECT 1",
            "WITH w (current_schema) AS (SELECT 1) SELECT 1",
            "CREATE VIEW v (current_schema) AS SELECT 1",
            "CREATE VIEW v (Current_Schema) AS SELECT 1",
            "CREATE MATERIALIZED VIEW v (current_schema) AS SELECT 1",
            "CREATE TABLE t (current_schema) AS SELECT 1",
            "SELECT * FROM t JOIN u USING (current_schema)",
            "SELECT * FROM t JOIN u USING (a) AS current_schema",
        ],
        "current_schema is no ColId",
    );
    assert_accepts(&[
        "SELECT * FROM t AS x (\"current_schema\")",
        "SELECT * FROM t AS x (a, b)",
        "SELECT * FROM generate_series(1, 2) AS x (a int)",
        "SELECT * FROM generate_series(1, 2) x (a, b)",
        "WITH w (a) AS (SELECT 1) SELECT 1",
        "CREATE VIEW v (a) AS SELECT 1",
        "CREATE TABLE t (a) AS SELECT 1",
        "SELECT * FROM t JOIN u USING (a) AS j",
    ]);
}

/// `ColId` (REL_17_11 gram.y 17475) holds no `TYPE_FUNC_NAME` keyword, so
/// each position that gram.y writes as `ColId` or `name` refuses
/// `current_schema`, `left`, `freeze`, `similar` and the rest (issue #103).
/// These positions read a `ColId`; before, some read a wider word
/// (`NonReservedWord`, or every keyword), and pgtk-sql lexed `current_schema`
/// as an identifier and refused it with a hook on each node, which some
/// nodes missed. A quoted name stays a name. Where gram.y also reads a
/// bare `current_schema` as `SQLValueFunction` (an expression, an index or
/// statistics element), it stays accepted, and `SET` and `EXPLAIN` values
/// are `NonReservedWord`s, which hold the keywords.
#[test]
fn a_col_id_position_refuses_a_type_func_name_keyword() {
    assert_rejects(
        &[
            // The sites of issue #103.
            "SELECT * FROM XMLTABLE('/a' PASSING '<a/>' COLUMNS current_schema int)",
            "SELECT * FROM XMLTABLE('/a' PASSING '<a/>' COLUMNS current_schema FOR ORDINALITY)",
            "ALTER TABLE t DROP COLUMN current_schema",
            "ALTER TABLE t ALTER COLUMN current_schema SET DEFAULT 1",
            "ALTER TABLE t RENAME COLUMN current_schema TO b",
            "COPY t (current_schema) FROM STDIN",
            "GRANT SELECT (current_schema) ON t TO u",
            "DROP SCHEMA current_schema",
            "CREATE SCHEMA current_schema",
            "CREATE TABLE t2 (a int, PRIMARY KEY (current_schema))",
            "CREATE TABLE t2 (a int, UNIQUE (current_schema))",
            "VACUUM t (current_schema)",
            // A type-function-name keyword in the same positions.
            "SELECT * FROM XMLTABLE('/a' PASSING '<a/>' COLUMNS freeze int)",
            "SELECT * FROM XMLTABLE('/a' PASSING '<a/>' COLUMNS select int)",
            "ALTER TABLE t DROP COLUMN freeze",
            "ALTER TABLE t DROP COLUMN IF EXISTS left",
            "ALTER TABLE t RENAME COLUMN left TO b",
            "ALTER TABLE t RENAME COLUMN a TO similar",
            "ALTER TABLE t RENAME COLUMN a TO current_schema",
            "ALTER VIEW v ALTER COLUMN collation SET DEFAULT 1",
            "ALTER VIEW v ALTER COLUMN current_schema DROP DEFAULT",
            "ALTER VIEW v RENAME COLUMN similar TO b",
            "WITH w (left) AS (SELECT 1) SELECT 1",
            "WITH w (select) AS (SELECT 1) SELECT 1",
            "CREATE VIEW v (left) AS SELECT 1",
            "CREATE VIEW v (select) AS SELECT 1",
            // gram.y `name` in ALTER TABLE and CREATE TABLE.
            "ALTER TABLE t ADD CONSTRAINT left CHECK (a > 0)",
            "ALTER TABLE t ADD CONSTRAINT current_schema CHECK (a > 0)",
            "ALTER TABLE t ADD CONSTRAINT c PRIMARY KEY USING INDEX freeze",
            "CREATE TABLE t (a int PRIMARY KEY USING INDEX TABLESPACE left)",
            "CREATE TABLE t (a int) TABLESPACE current_schema",
            "CREATE TABLE t (a int) USING left",
            "CREATE TABLE t OF ty (current_schema WITH OPTIONS NOT NULL)",
            "CREATE TABLE t PARTITION OF p (left NOT NULL) FOR VALUES IN (1)",
            "CREATE TABLE t (left int) PARTITION BY LIST (a)",
            "CREATE TABLE left (a int) PARTITION BY LIST (a)",
            "CREATE TABLE t PARTITION OF left FOR VALUES IN (1)",
            "ALTER TABLE t RENAME CONSTRAINT left TO b",
            "ALTER TABLE t RENAME CONSTRAINT a TO current_schema",
            "ALTER TABLE t ALTER CONSTRAINT freeze DEFERRABLE",
            "ALTER TABLE t DROP CONSTRAINT left",
            "ALTER TABLE t DROP CONSTRAINT IF EXISTS current_schema",
            "ALTER TABLE t ENABLE TRIGGER left",
            "ALTER TABLE t DISABLE TRIGGER current_schema",
            "ALTER TABLE t ENABLE ALWAYS TRIGGER similar",
            "ALTER TABLE t ENABLE REPLICA TRIGGER freeze",
            "ALTER TABLE t ENABLE RULE left",
            "ALTER TABLE t ENABLE ALWAYS RULE current_schema",
            "ALTER TABLE t ENABLE REPLICA RULE freeze",
            "ALTER TABLE t DISABLE RULE similar",
            "ALTER TABLE t CLUSTER ON left",
            "ALTER TABLE t REPLICA IDENTITY USING INDEX current_schema",
            "ALTER TABLE t VALIDATE CONSTRAINT freeze",
            "ALTER TABLE t RENAME TO left",
            "ALTER TABLE t SET SCHEMA current_schema",
            "ALTER INDEX i RENAME TO freeze",
            "ALTER SCHEMA s RENAME TO current_schema",
            // Other gram.y `name` and `ColId` positions.
            "DEALLOCATE left",
            "DEALLOCATE current_schema",
            "CLOSE left",
            "CLOSE current_schema",
            "UPDATE t SET left = 1",
            "UPDATE t SET current_schema = 1",
            "UPDATE t SET (a, freeze) = (1, 2)",
            "SELECT * FROM t* left",
            "SELECT * FROM t* current_schema",
            "SELECT 1 OPERATOR(left.+) 2",
            "SELECT 1 OPERATOR(current_schema.+) 2",
            "CREATE INDEX ON t (left)",
        ],
        "a type-function-name keyword is no ColId",
    );
    #[cfg(feature = "since-pg15")]
    assert_rejects(
        &["CREATE PUBLICATION p FOR TABLE t (current_schema)"],
        "current_schema is no ColId",
    );
    // `REVOKE ColId OPTION FOR` takes more than `ADMIN` from 16
    // (`RoleRevokeOptionWord`).
    #[cfg(feature = "since-pg16")]
    assert_rejects(
        &["REVOKE current_schema OPTION FOR r FROM u"],
        "current_schema is no ColId",
    );
    #[cfg(feature = "since-pg17")]
    assert_rejects(
        &[
            "SELECT * FROM JSON_TABLE('[]', '$' COLUMNS (current_schema int))",
            "SELECT * FROM JSON_TABLE('[]', '$' COLUMNS (current_schema FOR ORDINALITY))",
            "SELECT * FROM JSON_TABLE('[]', '$' COLUMNS (freeze int))",
            "SELECT * FROM JSON_TABLE('[]', '$' COLUMNS (select int))",
        ],
        "a type-function-name keyword is no ColId",
    );
    assert_accepts(&[
        "SELECT * FROM XMLTABLE('/a' PASSING '<a/>' COLUMNS \"current_schema\" int)",
        "SELECT * FROM XMLTABLE('/a' PASSING '<a/>' COLUMNS path int, b FOR ORDINALITY)",
        "ALTER TABLE t DROP COLUMN \"current_schema\"",
        "ALTER TABLE t DROP COLUMN \"left\"",
        "ALTER TABLE t DROP a",
        "ALTER TABLE t ALTER COLUMN \"current_schema\" SET DEFAULT 1",
        "ALTER TABLE t RENAME COLUMN \"current_schema\" TO \"freeze\"",
        "COPY t (\"current_schema\") FROM STDIN",
        "GRANT SELECT (\"current_schema\") ON t TO u",
        "DROP SCHEMA \"current_schema\"",
        "CREATE SCHEMA \"current_schema\"",
        "CREATE TABLE t2 (a int, PRIMARY KEY (\"current_schema\"))",
        "VACUUM t (\"current_schema\")",
        "WITH w (\"left\") AS (SELECT 1) SELECT 1",
        "CREATE VIEW v (\"select\") AS SELECT 1",
        "ALTER TABLE t ENABLE TRIGGER ALL",
        "DEALLOCATE ALL",
        "CLOSE ALL",
        "UPDATE t SET \"left\" = 1",
        "SELECT * FROM t* x",
        "SELECT * FROM t* LEFT JOIN u ON true",
        "ALTER ROLE a RENAME TO left",
        "SELECT 1 OPERATOR(pg_catalog.+) 2",
        "SELECT pg_catalog.left('a', 1)",
        // gram.y `SQLValueFunction`.
        "SELECT current_schema",
        "SELECT * FROM t WHERE current_schema = 'x'",
        "CREATE INDEX ON t (current_schema)",
        "CREATE INDEX ON t (current_schema text_ops)",
        "CREATE TABLE t (a int) PARTITION BY LIST (current_schema)",
        "CREATE STATISTICS s ON current_schema, b FROM t",
        "CREATE STATISTICS s ON current_date, coalesce(a, 0) FROM t",
        // gram.y `type_function_name` and `attr_name: ColLabel` in a
        // function name.
        "SELECT pg_catalog.current_schema()",
        "SELECT * FROM current_schema()",
        "SELECT * FROM current_schema() WITH ORDINALITY AS x (a, n)",
        "SELECT * FROM current_schema WITH ORDINALITY",
        "SELECT * FROM LATERAL current_schema()",
        "CREATE STATISTICS s ON current_schema(), left(a, 1) FROM t",
        "SELECT s.select(), a.b.c.d.from(1)",
        "SELECT * FROM s.left()",
        "SELECT * FROM s.select",
        // gram.y `NonReservedWord`.
        "SET search_path = current_schema, public",
        "SET search_path = left",
        "EXPLAIN (FORMAT left) SELECT 1",
        "EXPLAIN (COSTS current_schema) SELECT 1",
    ]);
    #[cfg(feature = "since-pg15")]
    assert_accepts(&["CREATE PUBLICATION p FOR TABLE t (\"current_schema\")"]);
    #[cfg(feature = "since-pg17")]
    assert_accepts(&[
        "SELECT * FROM JSON_TABLE('[]', '$' COLUMNS (\"current_schema\" int))",
        "SELECT * FROM JSON_TABLE('[]', '$' COLUMNS (nested int, NESTED PATH '$' COLUMNS (b int)))",
    ]);
}

/// scan.l lexes `U&"..."` as a `UIDENT`, and `parser.c` (`base_yylex`) makes
/// one `IDENT` of it and an optional `UESCAPE 'c'` clause (REL_17_11 parser.c
/// 238-343), so each identifier position takes `U&"x" UESCAPE '!'`. After a
/// plain identifier, `UESCAPE` stays an unreserved keyword.
#[test]
fn a_unicode_identifier_takes_a_uescape_clause_in_each_identifier_position() {
    assert_accepts(&[
        // A column, and an attribute after a dot.
        "SELECT U&\"d!0061t\" UESCAPE '!' FROM t",
        "SELECT t.U&\"d!0061t\" UESCAPE '!' FROM t",
        "SELECT U&\"t\" UESCAPE '!'.U&\"c\" UESCAPE '!' FROM t",
        "SELECT * FROM t WHERE U&\"a\" UESCAPE '#' = 1",
        "UPDATE t SET U&\"c\" UESCAPE '!' = 1",
        // A table.
        "SELECT * FROM U&\"t!0061b\" UESCAPE '!'",
        "SELECT * FROM s.U&\"t\" UESCAPE '!'",
        "INSERT INTO U&\"t\" UESCAPE '!' (U&\"c\" UESCAPE '!') VALUES (1)",
        "CREATE TABLE U&\"t\" UESCAPE '!' (U&\"c\" UESCAPE '!' int)",
        "DROP TABLE U&\"t\" UESCAPE '!'",
        // An alias: with AS, bare, of a table, and of its columns.
        "SELECT 1 AS U&\"a\" UESCAPE '!'",
        "SELECT 1 U&\"a\" UESCAPE '!'",
        "SELECT * FROM t U&\"x\" UESCAPE '!'",
        "SELECT * FROM t AS U&\"x\" UESCAPE '!' (U&\"c\" UESCAPE '!')",
        "WITH U&\"w\" UESCAPE '!' AS (SELECT 1) SELECT * FROM U&\"w\" UESCAPE '!'",
        // A type.
        "CREATE TABLE t (a U&\"int!0034\" UESCAPE '!')",
        "SELECT CAST(1 AS U&\"int4\" UESCAPE '!')",
        "SELECT 1::U&\"int4\" UESCAPE '!'",
        "SELECT 1::s.U&\"t\" UESCAPE '!'",
        // A role.
        "CREATE ROLE U&\"r\" UESCAPE '!'",
        "GRANT SELECT ON t TO U&\"r\" UESCAPE '!'",
        "GRANT U&\"g\" UESCAPE '!' TO U&\"r\" UESCAPE '!'",
        "ALTER TABLE t OWNER TO U&\"r\" UESCAPE '!'",
        "SET ROLE U&\"r\" UESCAPE '!'",
        // A function name.
        "SELECT U&\"f\" UESCAPE '!'(1)",
        "SELECT s.U&\"f\" UESCAPE '!'(1)",
        "SELECT * FROM U&\"f\" UESCAPE '!'(1)",
        "CREATE FUNCTION U&\"f\" UESCAPE '!'() RETURNS int LANGUAGE sql AS 'SELECT 1'",
        // An option name, a window name and an XMLTABLE option.
        "EXPLAIN (U&\"verbose\" UESCAPE '!') SELECT 1",
        "SELECT count(*) OVER U&\"w\" UESCAPE '!' FROM t WINDOW U&\"w\" UESCAPE '!' AS ()",
        "SELECT * FROM XMLTABLE('/r' PASSING x COLUMNS a int U&\"p!0061th\" UESCAPE '!' 'b')",
        // Each simple string after `UESCAPE`, and a name without a clause.
        "SELECT U&\"x\" UESCAPE E'!' FROM t",
        "SELECT U&\"x\" UESCAPE $$!$$ FROM t",
        "SELECT U&\"d\\0061t\" FROM t",
        "SELECT U&\"d\\0061t\" AS U&\"x\" FROM U&\"t\"",
        // After a plain identifier, `UESCAPE` is a keyword: a label, a type,
        // an alias.
        "SELECT a uescape FROM t",
        "CREATE TABLE t (a uescape)",
        "SELECT * FROM t uescape",
        "EXPLAIN (verbose uescape) SELECT 1",
    ]);
    assert_rejects(
        &[
            "SELECT U&\"x\" UESCAPE FROM t",
            "SELECT U&\"x\" UESCAPE 1",
            "SELECT U&\"x\" UESCAPE U&'!'",
            "SELECT * FROM U&\"t\" UESCAPE",
            "CREATE TABLE t (a U&\"x\" UESCAPE)",
            // An escape character that `check_uescapechar` refuses, and an
            // incorrect escape.
            "SELECT U&\"x\" UESCAPE '+' FROM t",
            "SELECT * FROM U&\"t\" UESCAPE 'ab'",
            "SELECT U&\"d!00zz\" UESCAPE '!' FROM t",
            "CREATE ROLE U&\"!D83D\" UESCAPE '!'",
        ],
        "after a U&\"...\" identifier, UESCAPE is a clause with a correct escape",
    );
}

/// `COLLATION FOR '(' a_expr ')'` is a `func_expr_common_subexpr`, so a
/// `COLLATE any_name` may follow it as any `a_expr` (gram.y `a_expr: a_expr
/// COLLATE any_name`, issue #104).
#[test]
fn collation_for_takes_a_collate_clause() {
    assert_accepts(&[
        "SELECT COLLATION FOR (1) COLLATE \"C\"",
        "SELECT COLLATION FOR ('a') COLLATE \"C\" AS c",
        "SELECT COLLATION FOR (1) COLLATE pg_catalog.\"default\"",
        "SELECT x FROM t WHERE COLLATION FOR (x) COLLATE \"C\" = 'y'",
        "SELECT (COLLATION FOR (1)) COLLATE \"C\"",
        "SELECT COLLATION FOR ('a') COLLATE \"C\" = 'x'",
        "SELECT COLLATION FOR (a COLLATE \"C\") COLLATE pg_catalog.\"POSIX\" FROM t",
    ]);
}

/// gram.y `DoStmt: DO dostmt_opt_list`, with `dostmt_opt_list` one or more
/// `dostmt_opt_item: Sconst | LANGUAGE NonReservedWord_or_Sconst` (REL_17_11
/// gram.y 9037-9061; REL_14_24 has the same rules). The body is any `Sconst`,
/// the language a word or a string, and the raw parser takes the items in any
/// order, with repeats and without a body: `ExecuteDoStmt` refuses those
/// after parsing (issue #102).
#[test]
fn a_do_statement_takes_a_list_of_sconst_and_language_items() {
    assert_accepts(&[
        "DO $$BEGIN NULL; END$$",
        "DO 'BEGIN NULL; END'",
        "DO E'BEGIN NULL; END'",
        "DO U&'BEGIN NULL; END'",
        "DO 'BEGIN NULL;'\n' END'",
        "DO LANGUAGE plpgsql 'BEGIN NULL; END'",
        "DO 'BEGIN NULL; END' LANGUAGE plpgsql",
        "DO LANGUAGE 'plpgsql' $$BEGIN NULL; END$$",
        "DO LANGUAGE $l$plpgsql$l$ 'BEGIN NULL; END'",
        "DO LANGUAGE \"plpgsql\" 'x'",
        "DO LANGUAGE left 'x'",
        "DO LANGUAGE plpgsql",
        "DO 'a' 'b'",
        "DO LANGUAGE a LANGUAGE b 'x'",
        "DO LANGUAGE a 'x' LANGUAGE b",
        "DO 'x' LANGUAGE a 'y' LANGUAGE 'b'",
    ]);
    assert_rejects(
        &[
            "DO",
            "DO LANGUAGE",
            "DO LANGUAGE 'x' LANGUAGE",
            "DO LANGUAGE select 'x'",
            "DO 1",
            "DO B'1'",
            "DO X'1'",
            "DO plpgsql 'x'",
        ],
        "a DO item is an Sconst or LANGUAGE NonReservedWord_or_Sconst",
    );
}

/// A `RETURNS TABLE` column is gram.y `param_name: type_function_name`, and
/// the `SET SESSION AUTHORIZATION` role is `NonReservedWord_or_Sconst`: both
/// hold the type-function-name keywords, `current_schema` among them. A
/// `CREATE INDEX ... INCLUDE` item is an `index_elem`, which reads a bare
/// `current_schema` as `SQLValueFunction`.
#[test]
fn a_type_function_name_position_takes_current_schema() {
    assert_accepts(&[
        "CREATE FUNCTION f() RETURNS TABLE (current_schema int) LANGUAGE sql AS 'SELECT 1'",
        "CREATE FUNCTION f() RETURNS TABLE (left int) LANGUAGE sql AS 'SELECT 1'",
        "SET SESSION AUTHORIZATION current_schema",
        "SET SESSION AUTHORIZATION left",
        "CREATE INDEX ON t (a) INCLUDE (current_schema)",
        "CREATE INDEX ON t (a) INCLUDE (b, current_schema)",
    ]);
}

/// gram.y `ExplainStmt` has forms with `ANALYZE` and `VERBOSE` outside
/// parentheses, and `analyze_keyword` is `ANALYZE` or `ANALYSE`.
#[test]
fn explain_takes_analyze_and_verbose_without_parentheses() {
    assert_accepts(&[
        "EXPLAIN ANALYZE SELECT 1",
        "EXPLAIN VERBOSE SELECT 1",
        "EXPLAIN ANALYZE VERBOSE SELECT 1",
        "EXPLAIN ANALYSE VERBOSE SELECT 1",
        "EXPLAIN ANALYZE (SELECT 1)",
        "EXPLAIN VERBOSE (SELECT 1)",
        "EXPLAIN ANALYZE INSERT INTO t VALUES (1)",
        "EXPLAIN ANALYZE EXECUTE a",
        "EXPLAIN ANALYZE VERBOSE CREATE MATERIALIZED VIEW a AS SELECT 1",
        "EXPLAIN (ANALYSE) SELECT 1",
        "ANALYSE",
        "ANALYSE VERBOSE t (a)",
        "VACUUM ANALYSE t",
        "VACUUM FULL FREEZE VERBOSE ANALYSE",
        "VACUUM (ANALYSE, FULL off) t",
    ]);
    assert_rejects(
        &[
            "EXPLAIN VERBOSE ANALYZE SELECT 1",
            "EXPLAIN ANALYZE ANALYZE SELECT 1",
            "EXPLAIN ANALYZE EXPLAIN SELECT 1",
            "EXPLAIN ANALYZE (VERBOSE) SELECT 1",
            "SELECT analyse",
        ],
        "EXPLAIN takes ANALYZE and then VERBOSE",
    );
}

/// gram.y `select_limit_value: a_expr | ALL`.
#[test]
fn limit_takes_all() {
    assert_accepts(&[
        "SELECT 1 LIMIT ALL",
        "SELECT 1 LIMIT ALL OFFSET 2",
        "SELECT 1 OFFSET 2 LIMIT ALL",
        "SELECT 1 LIMIT ALL FOR UPDATE",
        "SELECT (SELECT 1 LIMIT ALL) LIMIT ALL",
    ]);
    assert_rejects(
        &[
            "SELECT 1 LIMIT ALL + 1",
            "SELECT 1 LIMIT (ALL)",
            "SELECT 1 OFFSET ALL",
            "SELECT 1 FETCH FIRST ALL ROWS ONLY",
        ],
        "only LIMIT takes ALL",
    );
}

/// gram.y `opt_type_modifiers: '(' expr_list ')'`: a type modifier is any
/// expression to the raw parser.
#[test]
fn a_type_modifier_is_an_expression() {
    assert_accepts(&[
        "SELECT a::geometry(Point, 4326)",
        "SELECT a::public.geometry(Point, 4326)",
        "SELECT 1::foo('x')",
        "SELECT 1::foo(1 + 2)[3]",
        "SELECT 1::numeric(1 + 2, a), 1::dec('x'), 1::bit(a, b), 1::bit varying(x)",
        "CREATE TABLE t (a geometry(Point, 4326)[] NOT NULL, b numeric(+3, -2))",
        "ALTER TABLE t ADD COLUMN g geography(Point, 4326)",
        "CREATE FUNCTION f(a foo(b)) RETURNS foo(c, 1) AS 'x' LANGUAGE sql",
    ]);
    assert_rejects(
        &[
            "SELECT 1::foo()",
            "SELECT 1::foo(a => 1)",
            "SELECT 1::foo(DISTINCT a)",
            "SELECT 1::varchar(a)",
        ],
        "a type modifier list is an expr_list",
    );
}

/// gram.y `Typename` starts with an optional `SETOF`, and a
/// `type_function_name` can be the schema of a type.
#[test]
fn a_type_name_takes_setof_and_any_schema() {
    assert_accepts(&[
        "SELECT CAST(a AS setof int[])",
        "SELECT a::setof int ARRAY[3]",
        "CREATE TABLE t (a setof int)",
        "CREATE FUNCTION f(a setof b.c%TYPE) RETURNS TABLE (a setof b.c%TYPE) AS 'x' LANGUAGE sql",
        "DROP FUNCTION f(setof int)",
        "SELECT 1::text.a, 1::bool.a, 1::unknown.b, 1::serial.b[]",
    ]);
    assert_rejects(
        &["SELECT CAST(a AS setof setof int)", "SELECT setof int 'x'"],
        "SETOF comes once, in a Typename",
    );
}

/// The generic actions of `ALTER TABLE` parse on an index, a view, a
/// materialized view and a sequence (gram.y `AlterTableStmt`).
#[test]
fn other_relations_take_the_actions_of_alter_table() {
    assert_accepts(&[
        "ALTER INDEX i OWNER TO r, CLUSTER ON x",
        "ALTER INDEX IF EXISTS i ADD COLUMN a int",
        "ALTER INDEX i ALTER COLUMN 2 SET STATISTICS 5",
        "ALTER VIEW v ADD COLUMN a int",
        "ALTER VIEW v ENABLE RULE r",
        "ALTER VIEW v ALTER a SET DEFAULT 1, OWNER TO r",
        "ALTER MATERIALIZED VIEW v ALTER a SET STORAGE plain",
        "ALTER MATERIALIZED VIEW v ENABLE TRIGGER ALL",
        "ALTER SEQUENCE s OWNER TO r",
        "ALTER SEQUENCE IF EXISTS s ADD COLUMN a int, OWNER TO r",
        "ALTER SEQUENCE s NO MINVALUE NO CYCLE",
    ]);
    assert_rejects(
        &[
            "ALTER SEQUENCE s NO MINVALUE, OWNER TO r",
            "ALTER SEQUENCE s SET SCHEMA x, OWNER TO r",
            "ALTER INDEX ONLY i OWNER TO r",
            "ALTER VIEW v ATTACH PARTITION p DEFAULT",
        ],
        "gram.y has no such action list",
    );
}

/// gram.y `OptTemp` and `OptTempTableName`: `LOCAL` and `GLOBAL` before
/// `TEMP`, and `UNLOGGED` on every relation.
#[test]
fn temporary_relations_take_local_and_global() {
    assert_accepts(&[
        "CREATE LOCAL TEMPORARY TABLE t (a int)",
        "CREATE GLOBAL TEMP TABLE t AS SELECT 1",
        "CREATE GLOBAL TEMP SEQUENCE s",
        "CREATE OR REPLACE LOCAL TEMP VIEW v AS SELECT 1",
        "CREATE GLOBAL TEMPORARY RECURSIVE VIEW v (a) AS SELECT 1",
        "CREATE UNLOGGED VIEW v AS SELECT 1",
        "SELECT 1 INTO LOCAL TEMP x",
        "SELECT 1 INTO GLOBAL TEMPORARY TABLE x",
        "SELECT 1 INTO local FROM t",
    ]);
    assert_rejects(
        &[
            "CREATE LOCAL TABLE t (a int)",
            "CREATE LOCAL UNLOGGED TABLE t (a int)",
            "SELECT 1 INTO LOCAL x",
        ],
        "LOCAL and GLOBAL need TEMP",
    );
}

/// gram.y `transaction_mode_list` makes the comma optional, and `COMMIT`,
/// `END`, `ROLLBACK` and `ABORT` share `opt_transaction_chain`.
#[test]
fn transaction_modes_need_no_comma() {
    assert_accepts(&[
        "BEGIN ISOLATION LEVEL SERIALIZABLE READ ONLY",
        "START TRANSACTION READ ONLY, READ WRITE NOT DEFERRABLE",
        "SET TRANSACTION READ ONLY DEFERRABLE",
        "SET SESSION CHARACTERISTICS AS TRANSACTION READ ONLY DEFERRABLE",
        "END AND NO CHAIN",
        "END WORK AND CHAIN",
        "ABORT TRANSACTION AND CHAIN",
    ]);
    assert_rejects(
        &[
            "BEGIN READ ONLY,",
            "BEGIN , READ ONLY",
            "BEGIN READ ONLY,, READ WRITE",
            "SET TRANSACTION",
        ],
        "a comma stands between two modes",
    );
}

/// gram.y `def_arg: func_type | reserved_keyword | qual_all_Op | NumericOnly
/// | Sconst | NONE`, in a definition list and in a relation option.
#[test]
fn a_definition_value_is_a_def_arg() {
    assert_accepts(&[
        "CREATE OPERATOR @@ (commutator = OPERATOR(pg_catalog.=), negator = <>)",
        "CREATE AGGREGATE a(int) (sfunc = select)",
        "CREATE TYPE t (a = table, b = null, c = none, d = -1.5, e = foo.bar%TYPE, f = setof int)",
        "CREATE TABLE t (a int) WITH (x = analyze, y = on, z = OPERATOR(a.+))",
        "ALTER TABLE t SET (a = null)",
        "CREATE INDEX i ON t (a foo.ops (b, c.d = 1, e = select) DESC)",
    ]);
    assert_rejects(
        &[
            "CREATE TYPE t (a = 1 + 2)",
            "CREATE TYPE t (a = foo%TYPE)",
            "CREATE TABLE t (a int) WITH (x = (1))",
        ],
        "a def_arg is no expression",
    );
}

/// gram.y `IDENT` is a name that kwlist.h does not have. pgtk-sql must know
/// each keyword of that list, and must not refuse a word that is a keyword of
/// pgtk-sql alone, such as `hash` (issue #264).
#[test]
fn ident_is_every_name_that_is_no_postgres_keyword() {
    let statements = |word: &str| {
        [
            format!("CREATE DATABASE a {word} 1"),
            format!("CREATE DATABASE a WITH {word} = b"),
            format!("ALTER DATABASE a WITH {word} DEFAULT"),
            format!("CREATE AGGREGATE a ({word} = 1, basetype = int)"),
            format!("SET TIME ZONE {word}"),
        ]
    };
    for word in ["assertion", "catalog", "views", "abort"] {
        assert_rejects(
            &statements(word).each_ref().map(String::as_str),
            "the word is a keyword",
        );
    }
    for word in [
        "bool",
        "btree",
        "excluded",
        "hash",
        "login",
        "main",
        "restricted",
        "serial",
        "superuser",
        "timing",
        "strategy",
    ] {
        assert_accepts(&statements(word).each_ref().map(String::as_str));
    }
    // `plan` is a keyword from 17.
    #[cfg(feature = "since-pg17")]
    assert_rejects(
        &statements("plan").each_ref().map(String::as_str),
        "the word is a keyword",
    );
    #[cfg(not(feature = "since-pg17"))]
    assert_accepts(&statements("plan").each_ref().map(String::as_str));
    // They are unreserved, so each is still a name.
    for word in ["assertion", "catalog", "plan", "views"] {
        assert_accepts(&[
            format!("SELECT {word}, a {word} FROM {word} AS {word}").as_str(),
            format!("SELECT {word}(1), a::{word} FROM {word}(1) {word}").as_str(),
            format!("CREATE TABLE {word} ({word} {word})").as_str(),
        ]);
    }
}

/// gram.y `SUBSTRING '(' func_arg_list_opt ')'`, `OVERLAY '('
/// func_arg_list_opt ')'`, and the forms of `substr_list` and
/// `xml_whitespace_option`.
#[test]
fn substring_overlay_and_xmlparse_take_every_form() {
    assert_accepts(&[
        "SELECT SUBSTRING()",
        "SELECT SUBSTRING(a => 1, b := 2)",
        "SELECT SUBSTRING(a FOR 1 FROM 2)",
        "SELECT SUBSTRING(a FROM 2 FOR 1)",
        "SELECT OVERLAY()",
        "SELECT OVERLAY(a, b)",
        "SELECT XMLPARSE(DOCUMENT a PRESERVE WHITESPACE)",
        "SELECT XMLPARSE(CONTENT a STRIP WHITESPACE)",
    ]);
    assert_rejects(
        &[
            "SELECT SUBSTRING(VARIADIC a)",
            "SELECT SUBSTRING(DISTINCT a)",
            "SELECT SUBSTRING(a, b ORDER BY c)",
            "SELECT SUBSTRING(a FOR 1 FROM 2 FOR 3)",
            "SELECT OVERLAY(a PLACING b)",
            "SELECT XMLPARSE(CONTENT a STRIP)",
        ],
        "gram.y has no such argument list",
    );
}

/// gram.y `RuleActionList`: each action of a list can be empty, and a query
/// in parentheses is one action (`select_with_parens`), so more of the query can
/// follow it.
#[test]
fn rule_actions_can_be_empty_or_in_parentheses() {
    assert_accepts(&[
        "CREATE RULE r AS ON UPDATE TO b DO INSTEAD ()",
        "CREATE RULE r AS ON UPDATE TO b DO INSTEAD (;)",
        "CREATE RULE r AS ON UPDATE TO b DO INSTEAD (;; SELECT 1; ; NOTIFY x;;)",
        "CREATE RULE r AS ON UPDATE TO b DO (SELECT 1)",
        "CREATE RULE r AS ON UPDATE TO b DO (SELECT 1) UNION SELECT 2",
        "CREATE RULE r AS ON UPDATE TO b DO ((SELECT 1); (TABLE t) UNION SELECT 2)",
        "CREATE RULE r AS ON UPDATE TO b DO (WITH a AS (SELECT 1) SELECT 1) LIMIT 1",
        "CREATE RULE r AS ON UPDATE TO b DO (WITH a AS (SELECT 1) INSERT INTO b SELECT 1)",
        "CREATE RULE r AS ON UPDATE TO b DO WITH a AS (SELECT 1) (SELECT 1)",
    ]);
    assert_rejects(
        &[
            "CREATE RULE r AS ON UPDATE TO b DO (SELECT 1 NOTIFY x)",
            "CREATE RULE r AS ON UPDATE TO b DO (NOTHING)",
            "CREATE RULE r AS ON UPDATE TO b DO (INSERT INTO b SELECT 1) UNION SELECT 1",
        ],
        "gram.y has no such rule action",
    );
}

/// gram.y `qual_Op a_expr` and `a_expr qual_Op a_expr` take every operator,
/// also one that PostgreSQL defines in one position only.
#[test]
fn every_operator_is_a_prefix_and_an_infix_operator() {
    assert_accepts(&[
        "SELECT || a, -> a, ->> a, && a, !~ a, ~~* a, <-> a, *<> a, ? a",
        "SELECT a |/ b, a ||/ b, a @ b, a @-@ b, a !=- b",
        "SELECT 1 BETWEEN || 2 AND 3",
        "SELECT a = || b || c",
    ]);
    assert_rejects(
        &["SELECT = a", "SELECT <= a", "SELECT a ||"],
        "only an Op token is a prefix operator",
    );
}

/// An operator word is a bare column label when no expression can follow it
/// (gram.y `target_el: a_expr BareColLabel`), and a non-reserved keyword is
/// a name.
#[test]
fn keywords_are_names_where_gram_y_takes_them() {
    assert_accepts(&[
        "SELECT 1 and",
        "SELECT 1 and, 2 or",
        "SELECT a is FROM t",
        "SELECT a not WHERE b",
        "SELECT (SELECT a between)",
        "SELECT a like, b similar, c at, d collate, e operator",
        "SELECT * FROM national AS x JOIN char ON a",
        "SELECT * FROM real, smallint, bigint, float, dec, decimal, nchar, treat",
        "SELECT * FROM collation(1)",
        "WITH recursive AS (SELECT 1) SELECT 1",
        "WITH recursive (a) AS (SELECT 1) SELECT 1",
        "WITH RECURSIVE recursive AS (SELECT 1) SELECT 1",
    ]);
    assert_rejects(
        &["SELECT 1 overlaps", "WITH RECURSIVE SELECT 1"],
        "the word starts something else",
    );
}

/// gram.y `LATERAL_P func_table`, whose function is a call, a special form or
/// a `ROWS FROM` list.
#[test]
fn lateral_takes_every_function_table() {
    assert_accepts(&[
        "SELECT * FROM LATERAL coalesce(a, b) x",
        "SELECT * FROM LATERAL CAST(a AS int) WITH ORDINALITY",
        "SELECT * FROM LATERAL ROWS FROM (f(), coalesce(a)) x",
        "SELECT * FROM LATERAL current_schema()",
    ]);
    assert_rejects(
        &[
            "SELECT * FROM LATERAL t",
            "SELECT * FROM LATERAL (a JOIN b ON c)",
        ],
        "LATERAL takes a query or a function",
    );
}

/// Clauses that took fewer forms than gram.y does.
#[test]
fn clauses_take_every_form_of_gram_y() {
    assert_accepts(&[
        "CREATE TABLE t (a int) INHERITS (a.b, c)",
        "CREATE FOREIGN TABLE t (a int) INHERITS (a.b) SERVER s",
        "CREATE TABLESPACE t OWNER CURRENT_USER LOCATION '/x'",
        "ALTER TABLESPACE t OWNER TO SESSION_USER",
        "IMPORT FOREIGN SCHEMA s LIMIT TO (ONLY a, b *) FROM SERVER x INTO y",
        "ALTER USER r",
        "ALTER ROLE r WITH",
        "ALTER EXTENSION a UPDATE TO b TO 'c'",
        "ALTER POLICY IF EXISTS a ON b RENAME TO c",
        "ALTER FUNCTION f PARALLEL foo",
        "CREATE FUNCTION f(IN OUT a int) AS 'x' LANGUAGE sql",
        "CREATE TRIGGER a BEFORE UPDATE ON b EXECUTE FUNCTION f(, 1, c)",
        "CREATE SCHEMA a CREATE CONSTRAINT TRIGGER t AFTER INSERT ON b FOR EACH ROW EXECUTE FUNCTION f()",
        "CREATE STATISTICS s ON f(*), g(VARIADIC a), h(DISTINCT b) FROM t",
    ]);
    assert_rejects(
        &[
            "ALTER POLICY IF EXISTS a ON b",
            "CREATE FUNCTION f(IN OUT a int) RETURNS TABLE (b int) AS 'x' LANGUAGE sql",
            "CREATE TRIGGER a BEFORE UPDATE ON b EXECUTE FUNCTION f(,)",
            "CREATE TRIGGER a BEFORE UPDATE ON b EXECUTE FUNCTION f(1,, 2)",
            "CREATE TABLESPACE t OWNER user LOCATION '/x'",
        ],
        "gram.y has no such form",
    );
}

/// gram.y `func_expr_windowless` includes `json_aggregate_func`. PostgreSQL
/// refuses the aggregate after the parse.
#[cfg(feature = "since-pg16")]
#[test]
fn json_aggregates_stand_where_a_windowless_function_does() {
    assert_accepts(&[
        "SELECT * FROM JSON_OBJECTAGG(a: b)",
        "SELECT * FROM LATERAL JSON_ARRAYAGG(a ORDER BY b) x",
        "SELECT * FROM ROWS FROM (JSON_ARRAYAGG(a) AS (x int))",
        "CREATE INDEX ON t (JSON_ARRAYAGG(a))",
        "CREATE STATISTICS s ON JSON_ARRAYAGG(a), b FROM t",
    ]);
    assert_rejects(
        &[
            "SELECT * FROM JSON_ARRAYAGG(a) FILTER (WHERE b)",
            "SELECT * FROM JSON_ARRAYAGG(a) OVER ()",
        ],
        "no FILTER and no OVER can follow",
    );
}

/// gram.y `json_argument: json_value_expr AS ColLabel`.
#[cfg(feature = "since-pg17")]
#[test]
fn a_json_passing_argument_takes_a_format() {
    assert_accepts(&["SELECT JSON_EXISTS(a, 'b' PASSING c FORMAT JSON AS d, e AS f)"]);
}
