# Connect to a server

A `Client` opens connections to PostgreSQL. You decide how it opens a socket, whether it uses TLS, and how it
proves who it is:

```rust,ignore
{{#include ../../../../packages/pgtk-proto/examples/administrative_client.rs:client}}
```

This is part of the
[administrative_client](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-proto/examples/administrative_client.rs)
example. It connects without encryption and without a password, which only suits a local database.
[Security choices](security.md) describes the alternatives.

pgtk-proto isn't on crates.io yet, so add it from Git:

```console
cargo add pgtk-proto --git https://github.com/freshtonic/pgtk
cargo add tokio --features full
```

## The type of a connection

`simple_query` consumes the connection and returns it with a different type, `ConnectionChanged`. The query
might have changed a setting or created a temporary table, so the connection may not be safe for someone
else to use. A connection pool can require the clean type, and the compiler then finds code that returns a
used connection by mistake. The
[connection_pooler](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-proto/examples/connection_pooler.rs)
example does this.

## Before you use it as a driver

pgtk-proto gives you the messages. Values arrive as bytes, and you convert them. If you want to run queries
in an application, a driver such as [tokio-postgres](https://docs.rs/tokio-postgres) is a better fit.
