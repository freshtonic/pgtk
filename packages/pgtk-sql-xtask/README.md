# pgtk-sql-xtask

**The railroad diagrams of the SQL grammar as web pages.**

pgtk-sql-xtask draws the grammar of `pgtk-sql` for readers who do not use Rust. It is a development
crate of [pgtk](https://github.com/freshtonic/pgtk). It is not published. Only the build of the
website runs it, for <https://pgtk.dev/pgtk-sql/grammar/>.

## Make the pages

Run the task in the root of the repository:

```sh
cargo xtask railroad --pg18 --out target/railroad
```

Open `target/railroad/index.html`. It lists each SQL statement, and each node of the grammar has its
own page.

- The version is required. It has the name of the version feature of `pgtk-sql`: `--pg14` to `--pg19`.
- `--out` is required. The task replaces the pages of an earlier run, and refuses a directory that
  holds anything else.
- The output is HTML, one style sheet and its fonts. The pages hold no styles and no script. Each link
  is relative, so the directory works from a disk or below any URL.

## What a diagram shows

- The straight line takes the first alternative. What is optional, another alternative or a repeat
  drops below it.
- A red box links to the page of its node. A small node is drawn in place, as in the Rustdoc of
  `pgtk-sql`, with a bracket below it, and the name at the bracket is the link.
- A diagram that is too wide for a page links to its parts. Each part has a card below the diagram, and
  the title of the card links to the page of the node.
- A diagram wraps to the width of the page. A dashed line leads from the end of a row, back to the left
  edge, and into the next row.
- A keyword or symbol has no link.
- A token with no fixed text, such as a literal, has a dashed box. Point at it to see its regular
  expression. For a dollar-quoted string, the expression matches only the opening delimiter.

The page of a statement also gives its shortest form, which counts each box as one word. A page lists
what later versions added to its diagram, and the diagrams that use its node.

`src/diagram.rs` writes a diagram as nested HTML elements, and `src/style.css` draws every line.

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
| `docs` | Where the PostgreSQL documentation describes the node: see below |

Two nodes cannot have the same name. The name of a token comes from `diagram = "..."` in its
`#[lex(...)]`, or from its type.

## Official descriptions

A page shows the official description of its node, with a link to <https://www.postgresql.org/docs/>.
The metadata holds only the place of the description:

```rust,ignore
#[meta(docs = "sql-createindex: INCLUDE")]
pub struct IncludeClause {
    // ...
}
```

- `sql-createindex` is the id of a page or section in the source of the PostgreSQL documentation.
- `INCLUDE` is a term that the page defines. It is optional, and the start of the term is enough.
- `"sql-createrule: INSTEAD; sql-createrule: ALSO"` names two places.

The text is in `postgres-docs/`, in one file for each version. After you add or change a `docs`, write
the files again and commit them:

```sh
scripts/update-postgres-docs
```

The script needs git, Python and access to GitHub. `cargo xtask railroad` needs no network. The script
takes the newest text of each release branch, so run it also to follow corrections to the documentation.
It copies whole paragraphs until it has enough, and the page links to the rest.

A version that does not have the place has no text for it. A node with no text links to the official
pages of the closest nodes that use it, unless there are more than four.

## Licence

MIT. The fonts in `src/fonts` have the SIL Open Font License 1.1: see `src/fonts/OFL.txt`.
The descriptions in `postgres-docs` have the PostgreSQL License. Its notice is in each file, and on a page
that each description links to.
