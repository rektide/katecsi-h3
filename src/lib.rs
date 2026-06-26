//! # katecsi-h3
//!
//! Experimental HTTP/3 (QUIC) transport for CSI services built on
//! [`katecsi`](../katecsi/index.html).
//!
//! **This is not the CSI kubelet transport.** The CSI spec mandates gRPC over a
//! UNIX domain socket; kubelet and the storage sidecars dial that socket and do
//! not speak HTTP/3. This crate is for a driver's *own* networked RPC — for
//! example a node-local component talking to a remote controller or peer over
//! QUIC across a cluster. The generated `katecsi::csi::v1` service traits and
//! clients ride h3 unchanged, because [`tonic_h3`] adapts tonic at the
//! transport layer, below codegen.
//!
//! What this crate adds over using `tonic-h3` directly is a small set of QUIC
//! endpoint + rustls helpers wired for the CSI use case, so a driver can stand
//! up an h3 endpoint without re-deriving the TLS boilerplate.
//!
//! See `tests/smoke.rs` for an end-to-end round trip of the CSI `Identity`
//! service over h3.

use std::net::SocketAddr;
use std::sync::Arc;

use rustls::pki_types::{CertificateDer, PrivateKeyDer};

/// ALPN protocol identifier for HTTP/3.
const ALPN_H3: &[u8] = b"h3";

/// Generate a self-signed certificate and key for the given subject alt names.
///
/// Dev/test convenience only — production drivers should mount real
/// credentials. Mirrors the cert flow tonic-h3's own tests use.
pub fn self_signed(
    subject_alt_names: Vec<String>,
) -> (CertificateDer<'static>, PrivateKeyDer<'static>) {
    use rustls::pki_types::pem::PemObject;

    let key = rcgen::generate_simple_self_signed(subject_alt_names)
        .expect("self-signed cert generation");
    let cert = CertificateDer::from(key.cert);
    let private = PrivateKeyDer::from_pem(
        rustls::pki_types::pem::SectionKind::PrivateKey,
        key.signing_key.serialize_der(),
    )
    .expect("private key encode");
    (cert, private)
}

/// Build a rustls server config for h3 from a single cert/key, advertising the
/// `h3` ALPN.
pub fn server_tls(
    cert: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
) -> rustls::ServerConfig {
    let mut tls = rustls::ServerConfig::builder_with_provider(
        rustls::crypto::aws_lc_rs::default_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .expect("rustls protocol versions")
    .with_no_client_auth()
    .with_single_cert(vec![cert], key)
    .expect("rustls server cert");
    tls.alpn_protocols = vec![ALPN_H3.to_vec()];
    tls.max_early_data_size = u32::MAX;
    tls
}

/// Build a rustls client config that trusts `roots`, advertising the `h3` ALPN.
pub fn client_tls(roots: rustls::RootCertStore) -> rustls::ClientConfig {
    let mut tls = rustls::ClientConfig::builder_with_provider(
        rustls::crypto::aws_lc_rs::default_provider().into(),
    )
    .with_safe_default_protocol_versions()
    .expect("rustls protocol versions")
    .with_root_certificates(roots)
    .with_no_client_auth();
    tls.alpn_protocols = vec![ALPN_H3.to_vec()];
    tls
}

/// Bind a QUIC server endpoint at `addr` using the given rustls config.
pub fn server_endpoint(addr: SocketAddr, tls: rustls::ServerConfig) -> quinn::Endpoint {
    let crypto = quinn::crypto::rustls::QuicServerConfig::try_from(Arc::new(tls))
        .expect("quic server crypto");
    let config = quinn::ServerConfig::with_crypto(Arc::new(crypto));
    quinn::Endpoint::server(config, addr).expect("bind quic server endpoint")
}

/// Create a QUIC client endpoint (bound to an ephemeral local port) using the
/// given rustls config as the default for outbound connections.
pub fn client_endpoint(tls: rustls::ClientConfig) -> quinn::Endpoint {
    let crypto =
        quinn::crypto::rustls::QuicClientConfig::try_from(tls).expect("quic client crypto");
    let mut endpoint =
        quinn::Endpoint::client("0.0.0.0:0".parse().unwrap()).expect("bind quic client endpoint");
    endpoint.set_default_client_config(quinn::ClientConfig::new(Arc::new(crypto)));
    endpoint
}
