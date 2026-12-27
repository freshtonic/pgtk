//! A complete visitor, on the "Find something in a query" page.
// ANCHOR: sample
use std::{convert::Infallible, ops::ControlFlow};

use pgtk_sql::ast::shared::names::RelationExpr;
use pgtk_sql::document::parse_sql;
use recursa::{TotalVisitor, Visit, VisitBreak, Visitor};

#[derive(Default, TotalVisitor)]
#[total_visitor(
    dispatch = [pgtk_sql::ast::shared::names::RelationExpr<'a>],
    error = Infallible,
    event = pgtk_sql::__RecursaVisitEvent,
)]
struct Changed {
    tables: Vec<String>,
}

impl Visitor<RelationExpr<'_>> for Changed {
    type Error = Infallible;

    fn enter(&mut self, relation: &RelationExpr<'_>) -> ControlFlow<VisitBreak<Infallible>> {
        self.tables.push(relation.name().parts().join("."));
        ControlFlow::Continue(())
    }
}

fn main() {
    let sql = "WITH old AS (DELETE FROM app.orders RETURNING id)
               UPDATE totals SET count = count - (SELECT count(*) FROM old)";
    let document = parse_sql(sql).expect("PostgreSQL accepts it");

    let mut changed = Changed::default();
    for statement in document.statements() {
        let _ = statement.visit(&mut changed);
    }
    println!("{:?}", changed.tables);
}
// ANCHOR_END: sample
