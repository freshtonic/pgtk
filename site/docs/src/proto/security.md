# Security choices

A builder in pgtk-proto has no default for encryption or authentication. You have to choose, and an
insecure choice is visible in the code. The examples in these pages use `Disabled` and `Trust…`, so change
both before you accept connections from a network.

## Encryption to the database

`ClientTlsPolicy::libpq` takes one of the modes that PostgreSQL's own tools use:

| Mode | Encrypted | Checks the certificate |
|---|---|---|
| `Disable` | No | No |
| `Allow` | Only if the server insists | No |
| `Prefer` | If the server offers it | No |
| `Require` | Yes | No |
| `VerifyCa` | Yes | Who issued it |
| `VerifyFull` | Yes | Who issued it, and the server's name |

Use `VerifyFull` in production. A mode that doesn't check the certificate can't tell the real server from
someone who intercepts the connection, and `VerifyCa` accepts any server with a certificate from the same
issuer. You supply the certificates through `ClientTlsProvider`, which is asked again for each
connection, so you can replace them without a restart.

## Encryption for your clients

`ServerTlsPolicy::Required` refuses a client that doesn't use TLS. Your certificate and key come from a
`ServerIdentityProvider`.

## Authentication

`TrustServerAuthentication` lets everyone in under the name they give. To check passwords, implement
`ServerAuthenticationProvider`. To log in to a database, implement `ClientAuthentication`. The protocol
supports clear text, MD5, and SCRAM-SHA-256 with or without channel binding.

pgtk-proto carries Kerberos and SSPI messages, but you have to supply the code that talks to the platform.

## Message size

A client that announces a very large message can use up your memory. The default limit is
16 MiB for a server and 1 MiB for a client. Set each one to the largest message that you expect, with
`limits` on the server's builder and `protocol_limits` on the client's.

## What stays with you

pgtk-proto doesn't store passwords, decide who may see which data, or set timeouts. It also doesn't clean
your logs, and queries often contain personal data. The
[security policy](https://github.com/freshtonic/pgtk/blob/main/packages/pgtk-proto/SECURITY.md) says how to
report a vulnerability in private.
