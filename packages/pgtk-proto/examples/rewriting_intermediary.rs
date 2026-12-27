//! Wire-visible SQL and result-column rewriting at the intermediary boundary.

use std::convert::Infallible;

use bytes::Bytes;
use pgtk_proto::{
    BackendMessage, CancellationPolicy, Client, ClientConnectionContext, ClientTlsPolicy,
    ConnectTarget, FrontendMessage, InitialServerContext, Intermediary, IntermediaryMiddleware,
    Server, ServerConnectionContext, ServerTlsPolicy, StartupParameters, StartupRouteResolver,
    TrustClientAuthentication, TrustIdentity, TrustServerAuthentication,
};

// ANCHOR: route
struct Route;
impl<Peer: Sync> StartupRouteResolver<Peer> for Route {
    type Error = Infallible;
    async fn resolve(
        &self,
        _: StartupParameters,
        _: InitialServerContext<'_, Peer>,
    ) -> Result<ConnectTarget, Self::Error> {
        Ok(ConnectTarget::new("postgres"))
    }
}

// ANCHOR_END: route

#[derive(Clone, Copy)]
struct Rewrite;
impl
    IntermediaryMiddleware<
        (),
        ServerConnectionContext<(), TrustIdentity>,
        ClientConnectionContext<()>,
    > for Rewrite
{
    type Error = std::convert::Infallible;

    // ANCHOR: frontend
    async fn frontend(
        &mut self,
        _: &ServerConnectionContext<(), TrustIdentity>,
        _: &ClientConnectionContext<()>,
        (): &mut (),
        message: FrontendMessage,
    ) -> Result<pgtk_proto::FrontendMiddlewareOutput, Self::Error> {
        Ok(pgtk_proto::FrontendMiddlewareOutput::Forward(
            match message {
                FrontendMessage::Query(_) => FrontendMessage::Query(Bytes::from_static(
                    b"select amount from ledger where visible = true",
                )),
                FrontendMessage::Parse(mut parse) => {
                    parse.query =
                        Bytes::from_static(b"select amount from ledger where visible = true");
                    FrontendMessage::Parse(parse)
                }
                other => other,
            },
        ))
    }
    // ANCHOR_END: frontend
    async fn backend(
        &mut self,
        _: &ServerConnectionContext<(), TrustIdentity>,
        _: &ClientConnectionContext<()>,
        (): &mut (),
        message: BackendMessage,
    ) -> Result<pgtk_proto::BackendMiddlewareOutput, Self::Error> {
        Ok(pgtk_proto::BackendMiddlewareOutput::Forward(
            match message {
                BackendMessage::RowDescription(mut rows) if !rows.fields.is_empty() => {
                    rows.fields[0].name = Bytes::from_static(b"visible_amount");
                    BackendMessage::RowDescription(rows)
                }
                other => other,
            },
        ))
    }
}

#[tokio::main]
async fn main() {
    let upstream: std::net::SocketAddr = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "127.0.0.1:5432".into())
        .parse()
        .unwrap();
    // ANCHOR: build
    let server = Server::builder()
        .tls(ServerTlsPolicy::Disabled)
        .authentication(TrustServerAuthentication)
        .build()
        .unwrap();
    let client = Client::builder()
        .connector(move |_| tokio::net::TcpStream::connect(upstream))
        .tls(ClientTlsPolicy::Disabled)
        .authentication(TrustClientAuthentication)
        .build()
        .unwrap();
    let intermediary = Intermediary::builder()
        .server(server)
        .client(client)
        .startup_resolver(Route)
        .cancellation(CancellationPolicy::Reject)
        .middleware(
            |_: &ServerConnectionContext<(), TrustIdentity>, _: &ClientConnectionContext<()>| {
                Rewrite
            },
        )
        .build()
        .unwrap();
    // ANCHOR_END: build
    let listen = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:6432".into());
    let listener = tokio::net::TcpListener::bind(&listen).await.unwrap();
    let (transport, _) = listener.accept().await.unwrap();
    // ANCHOR: forward
    let mut session = Box::pin(intermediary.accept(transport, (), ()))
        .await
        .unwrap()
        .into_session();
    loop {
        let forwarded = session.forward_next().await.unwrap();
        println!("forwarded rewritten message: {forwarded:?}");
        if matches!(
            forwarded,
            pgtk_proto::ForwardedMessage::Frontend(FrontendMessage::Terminate)
        ) {
            break;
        }
    }
    // ANCHOR_END: forward
}
