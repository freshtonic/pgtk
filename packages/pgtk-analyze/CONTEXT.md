# pgtk-analyze

A Rust crate that performs PostgreSQL parse analysis: it takes one parsed Statement from `pgtk-sql` and a Catalog from `pgtk-catalog`, resolves every name, operator, function and type exactly as PostgreSQL of the Target Version would, and reports the Diagnostic PostgreSQL would report. It exists so that a consumer can know what a Statement means without a live server.

## Language

### The pass

**Analysis**:
The single pass that turns a Statement into its resolved meaning, equivalent to PostgreSQL's `parse_analyze`. Type checking is part of Analysis, not a separate step.
_Avoid_: Type check (as a separate phase), semantic analysis, validation, resolution (for the whole pass)

**Statement**:
One parsed PostgreSQL statement as `pgtk-sql` produces it. Analysis reads a Statement and never changes it.
_Avoid_: Query (that is PostgreSQL's name for the analysed form), AST, parse tree

**Utility Statement**:
A Statement that PostgreSQL's `parse_analyze` does not transform, such as DDL. Analysis leaves it unanalysed, a query embedded in it included, as PostgreSQL leaves it at Parse time: the query inside CREATE VIEW, CREATE RULE, PREPARE, COPY or CREATE TABLE AS EXECUTE is analysed only when the Statement runs, so Analysis reports no Diagnostic for it and an empty Result Descriptor. EXPLAIN, DECLARE and CREATE TABLE AS with a query are not Utility Statements in this sense: `parse_analyze` transforms their query.

**Utility Check**:
A pass beside Analysis that looks up the object names of a Utility Statement in the Catalog, before the Statement runs, and reports the Diagnostic PostgreSQL raises for a name that does not exist or names an object of the wrong kind. PostgreSQL raises it only when the Statement runs, mostly with no cursor position; the Utility Check gives the same SQLSTATE and message, no position, and the span of the name. It reports an error only when it is sure PostgreSQL raises that error first, and otherwise says nothing. It assumes the role may run the Statement, because privileges are not in the Catalog. It is not Analysis: `parse_analyze` does not do it, and Analysis still reports no Diagnostic for a Utility Statement.
_Avoid_: Utility analysis, DDL analysis, validation, lint

**Rewrite**:
The part of PostgreSQL's rewriter that runs before a Describe answers, which Analysis reproduces: a data-modifying Statement on a view is checked as the rewriter checks it and its target becomes the base relation, a rule refuses RETURNING or ON CONFLICT as the rewriter does, generated and identity columns refuse the values the rewriter refuses, and the row-level security policies of the tables a Statement reads are followed when the Settings name the current role. Analysis reports only the errors of these policies; it adds no policy to a Statement. Analysis does not reproduce a rule's actions.
_Avoid_: Query rewriting (the whole of PostgreSQL's rewriter), view expansion

**Catalog**:
The immutable snapshot of one database's system catalog, as defined by `pgtk-catalog`. Analysis reads it and never changes it.

**Search Path**:
The ordered list of schemas used to resolve an unqualified name, as defined by `pgtk-catalog`.

**Settings**:
The configuration that changes what a Statement means, supplied by the caller for every Analysis. The Search Path is the one mandatory member, given as already-resolved schema names; substituting `$user` and temporary schemas is the caller's job. The current role is optional; without one, Analysis reports no error of a row-level security policy.
_Avoid_: GUCs, config, options, session state

**Session**:
What a PostgreSQL session holds that a Parse or a Describe reads: its prepared statements, its open cursors, the custom configuration placeholders a SET created, and whether its transaction has failed. A Session is a snapshot the caller supplies next to the Settings; an empty Session is the default. Analysis reads it and never changes it: EXECUTE answers with the prepared statement's Result Descriptor, FETCH with the cursor's, SHOW of a placeholder with its name. A prepared statement or a cursor the Session does not hold answers with an empty Result Descriptor and no Diagnostic, because a Describe answers that way and PostgreSQL raises the error only when the Statement runs.
_Avoid_: connection, backend, portal, plan cache

**Session Effect**:
What a Statement would add to or remove from the Session when it runs, reported by Analysis so that a caller replaying statements in order can fold it into the next Session: PREPARE adds a prepared statement, DECLARE a cursor, SET a placeholder, DEALLOCATE and CLOSE remove theirs, the end of a transaction closes the cursors that are not held, and ROLLBACK TO closes the cursors opened after the savepoint. The end of a transaction and ROLLBACK TO also end the failed state. Analysis reports the Effect; applying it is the caller's job.
_Avoid_: side effect, mutation, execution

**Target Version**:
The PostgreSQL major version, 14 through 19, whose rules and diagnostic wording an Analysis applies: the version of the server the Statement will run on. The caller chooses it at run time, and it must not be newer than the Grammar Version. The Catalog's own version does not choose it. If Analysis accepts a Statement, PostgreSQL of the Target Version accepts it, except for the known divergences, most of which are literals whose text Analysis does not check.
_Avoid_: Compatibility mode, dialect, rules version

**Grammar Version**:
The PostgreSQL major version whose grammar parsed the Statement, fixed for each build. `pgtk-sql` calls it its target version. It can be newer than the Target Version; then Analysis rejects each construct that the Target Version cannot parse. A Grammar Version newer than the Target Version can also reject a Statement that the Target Version would accept.
_Avoid_: parser version, build version

**Minimum Version**:
The lowest PostgreSQL major version whose grammar accepts a Statement, as `pgtk-sql` reports it. Analysis rejects a Statement whose Minimum Version is newer than the Target Version.
_Avoid_: required version, since version

**Analyzer**:
The value a caller builds once from a Catalog, Settings and an optional Literal Validator, and then asks to analyse Statements.
_Avoid_: Checker, engine, context

### The result

**Annotation**:
One piece of resolved information that refers to a node of the Statement. Everything Analysis learns, including things PostgreSQL would represent as new tree nodes, is an Annotation.
_Avoid_: Metadata, resolved node, decoration

**Annotation Table**:
The collection of all Annotations of one kind for one Statement, keyed by Node Handle. Analysis produces one Annotation Table per kind of Annotation.
_Avoid_: Side table, map, index

**Node Handle**:
The identity of one node of a Statement in `pgtk-sql`'s arena parse: the node's address and type. It is meaningful only while the parse that holds the node lives.
_Avoid_: Node key, node id, address, handle (bare)

**Catalog Handle**:
The identifier of one Catalog entity, as `pgtk-catalog` issues it. Annotations name types, relations, functions, operators and casts by Catalog Handle.
_Avoid_: OID, handle (bare)

**Mirrored Concept**:
A concept Analysis copies from PostgreSQL's analysed form and calls by PostgreSQL's own name: range table, range table entry, target entry, resjunk, `Var`, coercion. Each is one kind of Annotation.

**Result Descriptor**:
What a client would learn from a Describe message: the result columns with their names and types, and the type of every parameter in order.
_Avoid_: Row description, schema, shape

**Declared Parameter Type**:
A type the caller states for a positional parameter before Analysis. Analysis infers the type of every parameter without one.

**Diagnostic**:
The error PostgreSQL would raise for a Statement. Its PostgreSQL part (the SQLSTATE, message, hint and cursor position) agrees with PostgreSQL exactly. Its Explanation adds what PostgreSQL does not give: the spans, labels, notes and help. Analysis stops at the first Diagnostic, as PostgreSQL does. This is a different concept from `pgtk-catalog`'s Diagnostic, which is a loader note.
_Avoid_: Error (for the PostgreSQL-defined ones), warning, finding, report

**Explanation**:
The part of a Diagnostic that PostgreSQL does not give: labels (a span with a short message), notes, and help (a suggested change, for example a column name that is near the misspelled one). It adds to the PostgreSQL part and never changes it. `pgtk-sql` uses the same term for a Rejection.
_Avoid_: Embellishment, decoration, extras

**Unsupported**:
The outcome when Analysis meets something PostgreSQL would accept but this crate cannot yet analyse. Never reported as a Diagnostic and never as a wrong answer. A text that `pgtk-sql` rejects is a Rejection, never Unsupported.
_Avoid_: Unimplemented, todo, unknown

### Fidelity

**Oracle**:
A real PostgreSQL server, of the version that Analysis targets, whose behaviour on a Statement is the authority for what Analysis must produce.
_Avoid_: Reference implementation, golden

**Literal Validator**:
A caller-supplied extension that checks the text of a literal against its type, doing what PostgreSQL's type input function does during analysis. It answers that the type accepts the text, that the type rejects it (with the error of the input function), or that it does not know. Without one, Analysis never rejects a literal for its text. The crate has one for some built-in types, `BuiltinLiterals`, which is off unless the caller asks for it.
