# pgtk-catalog

`pgtk-catalog` is a Rust model of one PostgreSQL database's system catalog. It
exists so that a consumer, first `pgtk-analyze`, can resolve the names in a
SQL statement and reason about PostgreSQL types without a live connection at
the point of use.

## Language

### Snapshot

**Catalog**:
An immutable, self-contained picture of one PostgreSQL database's system
catalog as it was at one moment. A Catalog is built by a Loader and is never
mutated; a refresh produces a new Catalog.
_Avoid_: Database, schema (both mean other things in PostgreSQL), mirror, cache

**Loader**:
The part of the crate that turns the rows of the catalog queries into a
Catalog. The Loader does no I/O itself; an Executor runs the queries.
_Avoid_: Hydrator, fetcher, sync

**Executor**:
The caller-supplied adapter that runs one SQL text against a live PostgreSQL
server and returns its rows as text. Adapters for common drivers are optional.
_Avoid_: Driver, client, connection

**Diagnostic**:
A note produced by the Loader about an Entity it could not fully represent
and either kept as opaque or skipped. Diagnostics never abort a load. This is
a different concept from `pgtk-analyze`'s Diagnostic, which is the error
PostgreSQL would raise for a Statement.
_Avoid_: Warning, error (a load error is fatal; a Diagnostic is not)

**Fixture**:
A serialized Catalog saved to a file so that a Catalog can be reconstructed
with no server. The crate ships one Fixture of a stock database for each supported
version, from PostgreSQL 14 to 19.
_Avoid_: Snapshot file, dump

**Catalog Builder**:
The only way to construct a Catalog. The Loader drives it from query rows;
tests drive it by hand, usually starting from the Fixture and adding Entities.
_Avoid_: Factory, mock catalog

**Handle**:
A typed identifier for one Entity within one Catalog. A Handle is only
meaningful for the Catalog that issued it. A Handle for one kind of Entity
cannot address another kind.
_Avoid_: ID, reference, pointer, OID (an OID is the server's identifier, not
ours)

**OID**:
PostgreSQL's own object identifier for an Entity, kept on every Entity for
display and for correlating with server output. Never used as the Rust-side
identity.

### Entities

**Entity**:
Any catalog object the Catalog represents: a Schema, Type, Relation, Column,
Function, Operator, Cast, Role, or Extension. Every Entity has an OID
and, when it belongs to one, an owning Extension.

**Name**:
An identifier exactly as the server stores it, already case-folded and
unquoted. Names match byte-for-byte; folding and quoting belong to the parser.
_Avoid_: Identifier (the parser's term for the unfolded form)

**Qualified Name**:
A Schema Name and an Entity Name together, naming one Entity without a Search
Path.

**Type**:
A PostgreSQL data type: a `pg_type` row. Never a Rust type; say "Rust struct"
for those. A Type is one of: base, composite, domain, enum, range, multirange,
array, or pseudo-type.
_Avoid_: Datatype, PgType (in prose)

**Domain**:
A Type that wraps another Type and adds constraints. A Domain is a kind of
Type, not a separate Entity.

**Custom Type**:
Any Type that is not part of a stock PostgreSQL installation: created by a
user or installed by an Extension. Not a distinct kind; a Custom Type is still
a base, composite, domain, enum, or range Type.
_Avoid_: User-defined type (excludes Extension types)

**Built-in Type**:
A Type that every PostgreSQL server ships with a fixed OID, such as `int4`,
`text`, or `anyelement`. The model names each one in a closed set so a
consumer can reach it without a name lookup. A server missing one is not
PostgreSQL.
_Avoid_: Core type, system type, well-known type

**Field**:
One member of a composite Type, with its Name and Type. A Field belongs to a
Type; a Column belongs to a Relation. A table's row Type has one Field per
Column.
_Avoid_: Attribute, composite column

**Pseudo-type**:
A Type that stands for a family of Types or a special value rather than a
storable value: `anyelement`, `anyarray`, `anycompatible`, `record`, `void`,
`unknown`, and their kin. Pseudo-types are a closed set in the model.
_Avoid_: Polymorphic type (only some Pseudo-types are polymorphic)

**Type Modifier**:
The per-column integer that refines a Type, such as the length of a
`varchar` or the precision and scale of a `numeric`. Held raw; its meaning
is specific to each Type.
_Avoid_: Typmod (in prose), length, precision

**Relation**:
A `pg_class` row that has Columns and can be named in a `FROM` clause: a
table, view, materialized view, foreign table, partitioned table, or
sequence. A sequence has exactly three Columns: `last_value`, `log_cnt`, and
`is_called`. The server gives a sequence no row Type, so a sequence is the
one Relation without one. The model holds no parameter of a sequence, such as
the start or the increment. Indexes and TOAST tables are not Relations in
this model.

**View Definition**:
The query of a view or of a materialized view, as the SQL text that
`pg_get_viewdef` gives. The Catalog holds the text and does not parse it. A
consumer parses it, for example to decide if the view is automatically
updatable.

**Rule**:
A `pg_rewrite` row of a Relation, other than the `_RETURN` Rule of a view: its
name, its statement kind, if it is `INSTEAD`, if it has a condition, and when
it fires. A statement on a view that is not updatable is permitted when an
unconditional `INSTEAD` Rule for its kind fires. A Rule also holds its whole
definition as SQL text, which the Catalog does not parse: a consumer reads the
`RETURNING` list of the action from it.

**Trigger**:
A `pg_trigger` row of a Relation that is not internal: its name, its timing,
its statement kinds, if it is for each row, and when it fires. A view with an
`INSTEAD OF` row Trigger for a statement kind is updatable for that kind.

**Policy**:
A `pg_policy` row of a Relation: a row-level security policy. It has a name, a
command, a flag that says if it is permissive or restrictive, the Roles that it
applies to (or `PUBLIC`), and the SQL text of its `USING` and `WITH CHECK`
expressions, which the Catalog does not parse. A Policy has no effect until the
Relation enables row-level security, and none on the owner of the Relation
until the Relation forces it.

**Typed Table**:
A Relation made with `CREATE TABLE ... OF` a composite Type. It holds that
Type, which is not its own row Type. PostgreSQL accepts the row Type of a
Typed Table where it expects the Type that the table is `OF`.

**Parent**:
A Relation that another Relation inherits from, or the partitioned table of a
partition: a `pg_inherits` row. A Relation holds its direct Parents, in
order. PostgreSQL accepts the row Type of a Relation where it expects the row
Type of one of its ancestors.

**Column**:
One live attribute of a Relation, with its Type, Type Modifier, and
nullability. An identity Column also has its kind, `ALWAYS` or `BY DEFAULT`,
because only an `ALWAYS` Column rejects a value other than `DEFAULT`. Dropped
attributes are not Columns.
_Avoid_: Attribute, field (a Field belongs to a composite Type)

**Constraint**:
A `pg_constraint` row of a Relation: its name, its kind (primary key, unique,
check, foreign key, exclusion, constraint trigger), if it is deferrable, and
its Columns. A statement names one in `ON CONFLICT ON CONSTRAINT`. The Primary
Key of a Relation is also one of its Constraints.

**Primary Key**:
The Columns that a Relation's `PRIMARY KEY` constraint names, in key order,
with a flag that says if the constraint is deferrable. PostgreSQL reads it in
its check of an ungrouped Column: when `GROUP BY` names each Column of a
Primary Key that is not deferrable, each other Column of that Relation is
grouped too. No other constraint is in the model.

**Function**:
A `pg_proc` row: a plain function, procedure, aggregate, or window function.
A Function that has defaults holds the Type of each default expression, and
not the expression. PostgreSQL reads that Type when a call leaves out a
polymorphic argument.
_Avoid_: Routine, proc

**Aggregate**:
A Function that combines a set of rows, with an aggregate kind (normal,
ordered-set, hypothetical-set) and a count of direct arguments. An Aggregate
is a kind of Function, not a separate Entity.

**Operator**:
A `pg_operator` row: a named symbol with zero-or-one left operand Type, one
right operand Type, a result Type, and an implementing Function. Distinct from
an operator class or operator family, which describe index behaviour. The
model holds no operator class. It holds only the Sort Operators that a default
operator class gives a Type.

**Operator Class**:
A `pg_opclass` row: a name in a Schema, for one access method and one input
Type, with a flag for the default class. A statement names one in
`ON CONFLICT (column opclass)` and in an index definition. One name can be a
class of more than one access method, so a lookup takes the access method too.

**Sort Operators**:
The Operators that PostgreSQL uses to sort and to group values of one Type:
the `<`, `<=`, `=`, `>=`, and `>` members of the Type's default btree operator
class, and the `=` member of its default hash operator class. Each takes the
Type on both sides. The lookup is for the exact Type; the rules for a Domain,
a binary-coercible Type, and a container Type belong to the consumer. A Type
without them, such as `json` or `xml`, cannot be sorted or grouped.
_Avoid_: Op

**Cast**:
A `pg_cast` row: a conversion from one Type to another, with a Cast Context
and a method.

**Cast Context**:
The strength of a Cast: implicit (applied silently), assignment (applied on
assignment to a Column), or explicit (applied only when written).
_Avoid_: Cast kind, coercion level

**Schema**:
A `pg_namespace` row. The container that qualifies an Entity's name. At most
one Schema in a Catalog is temporary: the `pg_temp_N` Schema of the session
that the Loader used.
_Avoid_: Namespace (in prose)

**Role**:
A `pg_roles` row: its name, if it is a superuser, if it has the attribute
`BYPASSRLS`, and the Roles whose privileges it inherits. A Role belongs to the
whole server and not to one database. A Relation has one Role as its owner.
The model holds a Role only to decide if a Policy applies. It holds no
privilege on an object.
_Avoid_: User, group

**Extension**:
A `pg_extension` row. An installed package that owns Entities; ownership comes
from `pg_depend`.

**Collation**:
A `pg_collation` row: a name in a Schema, the encoding that it is for (or
none, for each encoding), its provider, and if it is deterministic. A
collatable Type and a Column of such a Type point at one. The `default`
Collation stands for the collation of the database. Two Collations in one
Schema can have one name, each for a different encoding; a lookup by name
gives the one that the database encoding can use.

**Encoding**:
The character encoding of the database, as a number and a name. The Catalog
holds it because a lookup of a Collation by name needs it.

**Parameter**:
A configuration parameter of the server, from `pg_settings`: its name in the
canonical spelling, such as `TimeZone`, and its kind of value. `SHOW` gives
its result column that name. A lookup does not see the case of an ASCII
letter. The Catalog holds no value of a Parameter and no custom Parameter,
because both are the state of a session. A Parameter is not an Entity: it has
no OID and no Handle.

**Search Path**:
An ordered list of Schemas used to resolve an unqualified name, with
PostgreSQL's implicit rules already applied: the temporary Schema first, then
`pg_catalog`, unless the list names them. The name `pg_temp` is an alias for
the temporary Schema. A lookup of a Function or of an Operator skips the
temporary Schema, as PostgreSQL does. A Catalog does not hold a Search Path;
lookups take one as an argument.

## Out of scope

These are deliberate exclusions, not omissions:

- Operator families, and the members of an Operator Class other than the Sort
  Operators of a default btree or hash class. A cross-type member of an
  operator family (such as `int4 < int8`) is out of scope.
- The locale of a Collation: `collcollate`, `collctype`, the ICU locale and
  rules, and the version. The collation settings of the database other than
  its encoding (`datcollate`, `datlocprovider`). Parse analysis compares the
  identity of two Collations and never sorts text.
- The Collation of a Field of a composite Type and of a range subtype.
- Indexes and privileges. The password, the login attributes, and the settings
  of a Role, and a membership that needs `SET ROLE`. The expression of a `CHECK`
  Constraint, the target of a foreign key, and the index of a Constraint. The
  Constraints of a Domain, other than their count.
- A parsed form of the action and the condition of a Rule; the Catalog holds
  only the text of the Rule. The function, the column list, and
  the `WHEN` condition of a Trigger. The internal Triggers of constraints. A
  parsed form of a View Definition and of the expressions of a Policy.
- Default and constraint expression text. The Type of the default expression
  of a Function argument is in scope; the expression is not.
- The temporary Schemas of other sessions, and the Entities in them. The
  temporary Schema of the Loader's own session is in scope.
- Function bodies, languages, cost, and execution detail of Aggregates.
