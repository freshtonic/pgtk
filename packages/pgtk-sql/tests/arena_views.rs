//! Arena views: the root view of an arena parse, view identity, and generic child access.
#![cfg(feature = "spans")]

use std::collections::HashMap;

use pgtk_sql::{ast::Statement, lex};
use recursa::HasSpan;

#[test]
fn an_arena_parse_reaches_child_spans_through_generic_child_access() {
    let source = "SELECT 1 ORDER BY 1";
    let lexed = lex(source);
    let mut input = lexed.input();
    let parsed = Statement::parse_spanned(&mut input).expect("strict statement");
    let root = parsed.root();
    assert_eq!(root.span().map(|span| span.range()), Some(0..source.len()));

    let Statement::Query(query) = root.node_value() else {
        panic!("a query statement");
    };
    let query = root
        .child_view(&**query)
        .expect("the query is a child of the statement");
    assert_eq!(query.node_id(), query.node_id());
    assert_ne!(query.node_id(), root.node_id());

    let order_by = query
        .node_value()
        .order_by
        .as_deref()
        .expect("an ORDER BY clause");
    let order_by = query
        .child_view(order_by)
        .expect("ORDER BY is a child of the query");
    let span = order_by.span().expect("a spanned ORDER BY");
    assert_eq!(&source[span.range()], "ORDER BY 1");

    // The named accessor and generic access agree, and node ids key a map.
    let named = query.order_by().expect("the named accessor");
    assert_eq!(named, order_by);
    let mut seen = HashMap::new();
    seen.insert(order_by.node_id(), "order by");
    assert_eq!(seen.get(&named.node_id()), Some(&"order by"));

    // The node index finds any value's span from a plain reference.
    let index = parsed.node_index();
    let clause = query
        .node_value()
        .order_by
        .as_deref()
        .expect("an ORDER BY clause");
    assert_eq!(index.span(clause), Some(span));
    assert_eq!(index.view(clause), Some(order_by));
    // A struct and its first field share an address but not a type.
    assert_eq!(
        index
            .span(&query.node_value().clause)
            .map(|span| &source[span.range()]),
        Some("SELECT 1")
    );

    // A value that is not a child is not found.
    assert!(root.child_view(order_by.node_value()).is_none());
}
