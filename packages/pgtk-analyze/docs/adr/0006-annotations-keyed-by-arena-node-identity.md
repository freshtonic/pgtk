---
status: accepted
---

# Annotation Tables are keyed by node identity on the arena AST

ADR 0001 keyed Annotation Tables by the flat AST's `Handle<T>`, because the arena parse then had no path from a node reference to its span and zero-sized marker nodes made address identity unsafe. pgtk-sql has since dropped its flat AST, which cost a third of its compile time, and recursa now closes both gaps: `ArenaParsed::node_index` maps any node reached from the root to its span, and it indexes nodes by address and type, so a struct and its first field, which share an address, stay apart.

We decided that Analysis walks pgtk-sql's arena parse by plain references, and that a Node Handle is a node's address and type name (`NodeHandle::from(&node)`). A boxed node has the Node Handle of the node it holds. Analysis still produces Annotation Tables rather than a resolved tree, as ADR 0001 decided.

## Consequences

- A consumer parses with `pgtk_sql::ast::Statement::parse` and passes the parse (`ParsedStatement`) to `analyze`; pgtk-sql must be built with spans, which pgtk-analyze turns on.
- A Node Handle is meaningful only while its parse lives; two parses can reuse an address.
- Zero-sized nodes all share one address, so they have no usable Node Handle. Analysis keys no table by a zero-sized node: every key is an expression, a statement or another node that holds data.
- The Minimum Version check and Analysis share one parse.
