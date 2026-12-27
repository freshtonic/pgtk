# Accept clients

A `Server` speaks the server side of the protocol, so psql and any PostgreSQL driver can connect to your
program. This helps when you test an application without a database, or put a PostgreSQL interface on
another system.

You open the listener and pass each connection to `accept`. It handles TLS, the startup messages and
authentication, and returns when the client is ready to send queries:

```rust,ignore
{{#include ../../../../packages/pgtk-site/src/bin/proto_connect.rs:sample}}
```

`accept` can also return a `Cancellation`. PostgreSQL clients cancel a query by opening a second connection
that carries only that request.

## Answer a query

`receive_wire` waits for the next message, and `send_wire` sends one back. A result needs a description of
its columns, then the rows, then two messages that end it:

```rust,ignore
{{#include ../../../../packages/pgtk-proto/examples/mock_postgres_server.rs:serve}}
```

This is the
[mock_postgres_server](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-proto/examples/mock_postgres_server.rs)
example. Run it from a copy of the repository, then connect with psql:

```console
cargo run -p pgtk-proto --example mock_postgres_server
psql "host=127.0.0.1 port=55432 user=ada dbname=shop sslmode=disable" -c "SELECT 42"
```

It understands only the simple protocol, which psql uses. Most drivers use the extended protocol, with
`Parse`, `Bind` and `Execute` messages, so a server for them has to answer those as well.
