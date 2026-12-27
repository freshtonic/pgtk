//! A visitor, on the pgtk-sql page.
use std::{convert::Infallible, ops::ControlFlow};

use pgtk_sql::{ast::dml::delete::DeleteStmt, document::parse_sql};
use recursa::{TotalVisitor, Visit, VisitBreak, Visitor};

#[derive(TotalVisitor)]
#[total_visitor(
    dispatch = [pgtk_sql::ast::dml::delete::DeleteStmt<'a>],
    error = Infallible,
    event = pgtk_sql::__RecursaVisitEvent,
)]
struct Lint;

impl Visitor<DeleteStmt<'_>> for Lint {
    type Error = Infallible;

    // ANCHOR: sample
    fn enter(&mut self, delete: &DeleteStmt<'_>) -> ControlFlow<VisitBreak<Infallible>> {
        if delete.where_clause.is_none() {
            println!("DELETE with no WHERE");
        }
        ControlFlow::Continue(())
    }

    // WITH gone AS (DELETE FROM orders RETURNING id)
    // SELECT count(*) FROM gone
    // ANCHOR_END: sample
}

fn main() {
    let sql = "WITH gone AS (DELETE FROM orders RETURNING id) SELECT count(*) FROM gone";
    let document = parse_sql(sql).expect("PostgreSQL accepts it");
    for statement in document.statements() {
        // The walk can't fail, because its error type is `Infallible`.
        let _ = statement.visit(&mut Lint);
    }
}
