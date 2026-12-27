//! A client and a server of pgtk-proto in one process, on the pgtk-proto page.
use pgtk_proto::{
    Client, ClientTlsPolicy, ConnectTarget, Server, ServerAccept, ServerTlsPolicy,
    StartupParameters, TrustClientAuthentication, TrustServerAuthentication,
};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (near, far) = tokio::io::duplex(4096);
    let near = std::sync::Mutex::new(Some(near));
    let client = Client::builder()
        .connector(move |_| {
            let stream = near.lock().unwrap().take().expect("one connection");
            async move { Ok::<_, std::io::Error>(stream) }
        })
        .tls(ClientTlsPolicy::Disabled)
        .authentication(TrustClientAuthentication)
        .startup_parameters(StartupParameters::new("ada"))
        .build()?;
    let connect = client.connect(
        ConnectTarget::new("in-process"),
        StartupParameters::default().database("shop"),
        (),
    );
    let accept = async {
        let stream = far;
        // ANCHOR: sample
        let server = Server::builder()
            .tls(ServerTlsPolicy::Disabled)
            .authentication(TrustServerAuthentication)
            .build()?;

        match server.accept(stream, "peer", ()).await? {
            ServerAccept::Session(connection) => {
                for (name, value) in &connection.startup().parameters {
                    println!("{} = {}", name.escape_ascii(), value.escape_ascii());
                }
                let _ = connection.teardown();
            }
            ServerAccept::Cancellation(_) => println!("a request to cancel a query"),
        }
        // ANCHOR_END: sample
        Ok::<_, Box<dyn std::error::Error>>(())
    };
    let (accepted, connected) = tokio::join!(accept, connect);
    let _parts = connected?.into_parts();
    accepted
}
