# Build a proxy

An `Intermediary` joins a server and a client. Your users connect to the server side, and the client side
connects to the real database. The two sides have separate TLS settings and separate authentication.

## Choose the database

A resolver receives what the user sent at startup, including the user and database names, and returns where
to connect:

```rust,ignore
{{#include ../../../../packages/pgtk-proto/examples/rewriting_intermediary.rs:route}}
```

## Look at each message

Middleware sees every message in both directions. This `frontend` method replaces the SQL of a query, in the
simple protocol and in the extended one:

```rust,ignore
{{#include ../../../../packages/pgtk-proto/examples/rewriting_intermediary.rs:frontend}}
```

`Forward` passes a message on, changed or not. The method can also drop the message, or answer it without the
database. A second method, `backend`, does the same for the messages that come back.

## Put it together

```rust,ignore
{{#include ../../../../packages/pgtk-proto/examples/rewriting_intermediary.rs:build}}
```

`forward_next` moves one message in either direction, so a proxy is a loop:

```rust,ignore
{{#include ../../../../packages/pgtk-proto/examples/rewriting_intermediary.rs:forward}}
```

The complete program is the
[rewriting_intermediary](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-proto/examples/rewriting_intermediary.rs)
example. To see a proxy that encrypts connections and handles many at once,
read [sql_logging_proxy](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-proto/examples/sql_logging_proxy/main.rs).

## Cancelled queries

`CancellationPolicy::Reject` ignores a request to cancel a query, so Ctrl+C in psql does nothing. To support
it, use `Forward` and a registry that remembers which database connection belongs to each user.

## Changing the SQL safely

Don't search and replace in the text of a query. Parse it with [pgtk-sql](../sql/parse.md) first, so that you
don't change a string or a comment that looks like a table name. A query that you make longer also moves
the position in any error that the database returns.
