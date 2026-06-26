//! End-to-end proof: serve the CSI `Identity` service over HTTP/3 and round-trip
//! a `GetPluginInfo` call from a tonic client — all using katecsi's generated
//! `csi.v1` types over a QUIC transport.

use katecsi::csi::v1::identity_client::IdentityClient;
use katecsi::csi::v1::identity_server::{Identity, IdentityServer};
use katecsi::csi::v1::{
    GetPluginCapabilitiesRequest, GetPluginCapabilitiesResponse, GetPluginInfoRequest,
    GetPluginInfoResponse, ProbeRequest, ProbeResponse,
};
use tokio_util::sync::CancellationToken;

const DRIVER_NAME: &str = "katecsi.h3.example";

struct Driver;

#[tonic::async_trait]
impl Identity for Driver {
    async fn get_plugin_info(
        &self,
        _: tonic::Request<GetPluginInfoRequest>,
    ) -> Result<tonic::Response<GetPluginInfoResponse>, tonic::Status> {
        Ok(tonic::Response::new(GetPluginInfoResponse {
            name: DRIVER_NAME.into(),
            vendor_version: env!("CARGO_PKG_VERSION").into(),
            ..Default::default()
        }))
    }

    async fn get_plugin_capabilities(
        &self,
        _: tonic::Request<GetPluginCapabilitiesRequest>,
    ) -> Result<tonic::Response<GetPluginCapabilitiesResponse>, tonic::Status> {
        Ok(tonic::Response::new(GetPluginCapabilitiesResponse::default()))
    }

    async fn probe(
        &self,
        _: tonic::Request<ProbeRequest>,
    ) -> Result<tonic::Response<ProbeResponse>, tonic::Status> {
        Ok(tonic::Response::new(ProbeResponse::default()))
    }
}

#[tokio::test]
async fn identity_round_trips_over_h3() {
    // Self-signed cert valid for "localhost"; client trusts it explicitly.
    let (cert, key) = katecsi_h3::self_signed(vec!["localhost".into()]);

    // --- server ---
    let endpoint = katecsi_h3::server_endpoint(
        "127.0.0.1:0".parse().unwrap(),
        katecsi_h3::server_tls(cert.clone(), key),
    );
    let addr = endpoint.local_addr().unwrap();
    let acceptor = tonic_h3::quinn::H3QuinnAcceptor::new(endpoint.clone());

    let routes = tonic::service::Routes::builder()
        .add_service(IdentityServer::new(Driver))
        .clone()
        .routes();

    let token = CancellationToken::new();
    let server = tokio::spawn({
        let token = token.clone();
        async move {
            tonic_h3::server::H3Router::new(routes)
                .serve_with_shutdown(acceptor, async move { token.cancelled().await })
                .await
        }
    });

    // --- client ---
    let mut roots = rustls::RootCertStore::empty();
    roots.add(cert).unwrap();
    let client_endpoint = katecsi_h3::client_endpoint(katecsi_h3::client_tls(roots));

    // Dial the server's IP:port, but verify TLS against the cert's "localhost" SAN.
    let uri: http::Uri = format!("https://127.0.0.1:{}", addr.port())
        .parse()
        .unwrap();
    let connector =
        tonic_h3::quinn::H3QuinnConnector::new(uri.clone(), "localhost".into(), client_endpoint);
    let channel = tonic_h3::H3Channel::new(connector, uri, None);

    let mut client = IdentityClient::new(channel);
    let resp = client
        .get_plugin_info(GetPluginInfoRequest {})
        .await
        .expect("get_plugin_info over h3");

    assert_eq!(resp.into_inner().name, DRIVER_NAME);

    token.cancel();
    let _ = server.await;
}
