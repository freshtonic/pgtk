# Parse only statements and expressions

Status: accepted

Every node of the grammar was a parse entry point: recursa gave each of the roughly 1,700 nodes a
start state in the LR tables and generated `parse`, `parse_spanned` and `parse_without_spans` for
it. pgtk-sql's callers, pgtk-psql and pgtk-analyze parse statements, documents and, in a few places,
expressions. Only the tests parsed inner nodes directly.

The grammar now declares `entry_points(ast::Statement, ast::shared::expr::Expr)` (recursa ADR 0016).
Those two and the document framing island are the only nodes with a start state and parse methods.
Every other node still parses inside them, and keeps its traversal, pretty-printing and other
capabilities.

With Cargo on four cores and no incremental compilation, a rebuild of pgtk-sql-grammar went from
about 89 s to about 59 s, its rlib from 429 MB to 176 MB, the generated Rust from 47 MB to 37 MB
and the LR tables from 2.03 MB to 1.63 MB.

The tests that parsed an inner node now parse the statement or expression that holds it and find
the node with a visitor (`embedded-tests/src/ast/node_finder.rs`). That moved some tests onto a
host statement, and it showed that no statement or expression reaches `BareColLabel`,
`tokens::literal::Ident` (only through `QuotedFuncName`), `CreatePartitionedTableStmt` or
`CreatePartitionOfStmt`.
