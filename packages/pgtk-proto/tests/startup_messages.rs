//! The messages that a client receives during startup.

use std::convert::Infallible;

use bytes::Bytes;
use pgtk_proto::{
    CancellationPolicy, Client, ClientTlsPolicy, ConnectTarget, InitialServerContext, Intermediary,
    Server, ServerAccept, ServerTlsPolicy, StartupParameters, StartupRouteResolver,
    TrustClientAuthentication, TrustServerAuthentication,
};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};

const OPTION: &str = "_pq_.test_protocol_negotiation";

fn startup(minor: u16, options: &[&str]) -> Vec<u8> {
    let mut body = vec![0, 3];
    body.extend(minor.to_be_bytes());
    body.extend(b"user\0alice\0");
    for option in options {
        body.extend(option.as_bytes());
        body.extend(b"\0\0");
    }
    body.push(0);
    let mut packet = u32::try_from(body.len() + 4)
        .unwrap()
        .to_be_bytes()
        .to_vec();
    packet.extend(body);
    packet
}

fn message(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![tag];
    bytes.extend(u32::try_from(body.len() + 4).unwrap().to_be_bytes());
    bytes.extend(body);
    bytes
}

fn negotiation(minor: u16, options: &[&str]) -> (u8, Vec<u8>) {
    let mut body = vec![0, 3];
    body.extend(minor.to_be_bytes());
    body.extend(u32::try_from(options.len()).unwrap().to_be_bytes());
    for option in options {
        body.extend(option.as_bytes());
        body.push(0);
    }
    (b'v', body)
}

/// Reads the messages up to and including `ReadyForQuery`.
async fn read_startup(stream: &mut DuplexStream) -> Vec<(u8, Vec<u8>)> {
    let mut messages = Vec::new();
    loop {
        let tag = stream.read_u8().await.unwrap();
        let length = stream.read_u32().await.unwrap();
        let mut body = vec![0; length as usize - 4];
        stream.read_exact(&mut body).await.unwrap();
        messages.push((tag, body));
        if tag == b'Z' {
            return messages;
        }
    }
}

async fn accept(minor: u16, options: &[&str]) -> Vec<(u8, Vec<u8>)> {
    let server = Server::builder()
        .tls(ServerTlsPolicy::Disabled)
        .authentication(TrustServerAuthentication)
        .build()
        .unwrap();
    let (mut peer, transport) = tokio::io::duplex(4096);
    peer.write_all(&startup(minor, options)).await.unwrap();
    let ServerAccept::Session(connection) = server.accept(transport, (), ()).await.unwrap() else {
        panic!("startup was not accepted")
    };
    let messages = read_startup(&mut peer).await;
    let _ = connection.teardown();
    messages
}

#[tokio::test]
async fn server_negotiates_a_newer_minor_version_and_protocol_options() {
    let authenticated = (b'R', vec![0, 0, 0, 0]);

    // A supported version with no options needs no negotiation.
    for minor in [0, 2] {
        assert_eq!(accept(minor, &[]).await[0], authenticated);
    }
    // The reply comes before the first authentication message.
    let messages = accept(9999, &[OPTION]).await;
    assert_eq!(
        messages[..2],
        [negotiation(2, &[OPTION]), authenticated.clone()]
    );
    let messages = accept(9999, &[]).await;
    assert_eq!(messages[..2], [negotiation(2, &[]), authenticated.clone()]);
    // An unsupported option does not raise the version that the client asked for.
    let messages = accept(0, &[OPTION]).await;
    assert_eq!(messages[..2], [negotiation(0, &[OPTION]), authenticated]);
}

struct Route;

impl StartupRouteResolver<()> for Route {
    type Error = Infallible;

    async fn resolve(
        &self,
        _: StartupParameters,
        _: InitialServerContext<'_, ()>,
    ) -> Result<ConnectTarget, Self::Error> {
        Ok(ConnectTarget::new("upstream"))
    }
}

#[tokio::test]
async fn intermediary_relays_startup_notices_in_order_and_keeps_protocol_options() {
    let notice = b"SWARNING\0C01000\0Mauthenticated with an MD5-encrypted password\0\0";
    let (upstream, mut upstream_peer) = tokio::io::duplex(4096);
    let upstream = std::sync::Mutex::new(Some(upstream));
    let server = Server::builder()
        .tls(ServerTlsPolicy::Disabled)
        .authentication(TrustServerAuthentication)
        .build()
        .unwrap();
    let client = Client::builder()
        .connector(move |_| {
            let transport = upstream.lock().unwrap().take().unwrap();
            async move { Ok::<_, Infallible>(transport) }
        })
        .tls(ClientTlsPolicy::Disabled)
        .authentication(TrustClientAuthentication)
        .build()
        .unwrap();
    let intermediary = Intermediary::builder()
        .server(server)
        .client(client)
        .startup_resolver(Route)
        .cancellation(CancellationPolicy::Reject)
        .build()
        .unwrap();

    let upstream_task = tokio::spawn(async move {
        let length = upstream_peer.read_u32().await.unwrap();
        let mut packet = vec![0; length as usize - 4];
        upstream_peer.read_exact(&mut packet).await.unwrap();
        for (tag, body) in [
            (b'R', [0, 0, 0, 0].as_slice()),
            (b'S', b"TimeZone\0UTC\0"),
            (b'N', notice),
            (b'S', b"is_superuser\0off\0"),
            (b'Z', b"I"),
        ] {
            upstream_peer.write_all(&message(tag, body)).await.unwrap();
        }
        (upstream_peer, Bytes::from(packet))
    });

    let (mut peer, transport) = tokio::io::duplex(4096);
    peer.write_all(&startup(2, &[OPTION])).await.unwrap();
    let session = Box::pin(intermediary.accept(transport, (), ()))
        .await
        .unwrap()
        .into_session();
    assert_eq!(
        read_startup(&mut peer).await,
        [
            negotiation(2, &[OPTION]),
            (b'R', vec![0, 0, 0, 0]),
            (b'S', b"TimeZone\0UTC\0".to_vec()),
            (b'N', notice.to_vec()),
            (b'S', b"is_superuser\0off\0".to_vec()),
            (b'Z', b"I".to_vec()),
        ]
    );
    let _ = session.teardown();

    // The option belongs to the connection of the client, so PostgreSQL does not see it.
    let (_upstream_peer, packet) = upstream_task.await.unwrap();
    assert!(!packet.windows(5).any(|window| window == b"_pq_."));
}
