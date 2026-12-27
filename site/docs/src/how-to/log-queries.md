# Log the SQL an application sends

If you can't change an application, put a proxy between it and the database. The
[sql_logging_proxy](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-proto/examples/sql_logging_proxy/main.rs)
example prints each query and the number of rows that came back.

Run it from a copy of the repository. Without arguments it builds and starts a PostgreSQL 18 server of its
own, with some sample tables, and the first build takes a while:

```console
cargo run -p pgtk-proto --example sql_logging_proxy
```

Connect to it from another terminal:

```console
psql "host=127.0.0.1 port=6432 user=postgres dbname=postgres sslmode=require" \
    -c "SELECT count(*) FROM customers"
```

The proxy prints the number of the connection, the SQL, and the row count:

```text
[1] SQL: SELECT count(*) FROM customers
[1] ROWS: 1 (SELECT 1)
```

To use your own database, pass the address to listen on and the address of the database. The
[README](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-proto/examples/sql_logging_proxy/README.md)
of the example has the command.

The example accepts any user without a password and connects to the database without encryption. Read
[Security choices](../proto/security.md) before you use it for anything but a test.

Parameters aren't printed, because drivers send them in a separate `Bind` message. If you add them, remember
that they often contain personal data.
