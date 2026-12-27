# Load a catalog

A `Catalog` holds the schemas, tables, types, functions, operators and casts of one database. You can load
it from a server, read it from a file, or use one that comes with the crate.

## From a server

Turn on the feature for your driver, `postgres` or `tokio-postgres`:

```console
cargo add pgtk-catalog --features postgres
cargo add postgres
```

```rust,ignore
let url = "postgresql://postgres@localhost/postgres";
let mut client = postgres::Client::connect(url, postgres::NoTls)?;

let loaded = pgtk_catalog::load(&mut client)?;
for diagnostic in &loaded.diagnostics {
    eprintln!("{diagnostic}");
}
let catalog = loaded.catalog;
```

With `tokio-postgres`, call `load_async` and await it. The loader works with PostgreSQL 14 to 19 and finds
the version by itself. It only reads the system catalog, so it doesn't look at the data in your tables.

`diagnostics` is normally empty. It has a note for each object that couldn't be loaded completely, such as
a type of a kind that pgtk-catalog doesn't know.

## From a file

With the `serde` feature, you can save a catalog and use it where no server is available:

```rust,ignore
let json = serde_json::to_string(&catalog)?;
std::fs::write("catalog.json", json)?;

let catalog: pgtk_catalog::Catalog = serde_json::from_slice(&std::fs::read("catalog.json")?)?;
```

The file shows the database as it was when you saved it, so save it again after each migration. Its format
has a version, and a later release of pgtk-catalog may ask you to make a new file.

The file has the names of all your tables, columns and functions. Treat it as you treat your schema.

## Built in

The `fixture` feature includes the catalog of a new database for each version, from `fixture::pg14()` to
`fixture::pg19()`. They suit tests, and queries that use only PostgreSQL's own tables and functions.

## Another driver

Implement `Executor` for your client. It has one method, which runs a query and returns each value as text,
or `None` for `NULL`:

```rust,ignore
impl pgtk_catalog::Executor for MyClient {
    type Error = MyError;

    fn query(&mut self, sql: &str) -> Result<pgtk_catalog::Rows, MyError> {
        // Rows is Vec<Vec<Option<String>>>.
        self.run_and_read_text(sql)
    }
}
```

For an async driver, turn on the `async` feature and implement `AsyncExecutor`.
