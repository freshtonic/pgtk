# pgtk-sql-xtask

**The railroad diagrams of the SQL grammar as web pages.**

pgtk-sql-xtask draws the grammar of `pgtk-sql` for readers who do not use Rust. It is a development
crate of [pgtk](https://github.com/freshtonic/pgtk). It is not published, and no other build runs it.

## Make the pages

Run the task in the root of the repository:

```sh
cargo xtask railroad --pg18 --out target/railroad
```

Open `target/railroad/index.html`. It is the diagram of an SQL statement, and each other node has its
own page.

- The version is required. It has the name of the version feature of `pgtk-sql`: `--pg14` to `--pg19`.
- `--out` is required. The task replaces the pages of an earlier run, and refuses a directory that
  holds anything else.
- The output is HTML with inline SVG, and one CSS file. Each link is relative, so the directory works
  from a disk or below any URL.

## What a diagram shows

- A box for a node links to the page of that node. A small node is drawn in place, as in the
  Rustdoc of `pgtk-sql`, and its label is the link.
- A keyword or symbol has no link.
- A token with no fixed text, such as a literal, has a dashed box. Point at it to see its regular
  expression. For a dollar-quoted string, the expression matches only the opening delimiter.

"Since" is the first version whose grammar has the node. `pgtk-sql` starts at PostgreSQL 14, so the
oldest nodes say "PostgreSQL 14 or earlier".

## Name a node

The task makes a name from the Rust type: `CreateTableStmt` gives "Create Table Statement".
`src/names.rs` lists the words that it writes in full. Put `#[meta(...)]` on the type when that is not
enough:

```rust,ignore
#[meta(name = "Query", description = "Retrieve or compute rows.")]
pub enum QueryBody {
    // ...
}
```

| Key | Meaning |
|---|---|
| `name` | The title of the page and the label of each box |
| `description` | One sentence below the title |
| `since` | The version feature, such as `pg14`, when the syntax is older than the Rust type |

Two nodes cannot have the same name. The name of a token comes from `diagram = "..."` in its
`#[lex(...)]`, or from its type.

## Licence

MIT.
