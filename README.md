# katecsi-h3

> Experimental gRPC-over-HTTP/3 (QUIC) transport for [Container Storage
> Interface][csi] services built on [katecsi].

[csi]: https://github.com/container-storage-interface/spec
[katecsi]: https://github.com/rektide/katecsi
[tonic-h3]: https://github.com/youyuanwu/tonic-h3
[tonic]: https://github.com/grpc/grpc-rust

## What this is

[katecsi] gives you the CSI proto compiled to idiomatic tonic server traits and
clients. `tonic-h3` runs tonic gRPC over [HTTP/3][h3]. **katecsi-h3** wires the
two together so a CSI service can be served and dialed over QUIC — plus a few
QUIC-endpoint and rustls helpers so you don't re-derive the TLS boilerplate.

[h3]: https://github.com/grpc/proposal/blob/master/G2-http3-protocol.md

Because `tonic-h3` adapts tonic at the transport layer — *below* codegen —
katecsi's generated `csi.v1` service traits and clients ride h3 **unchanged**.
There is nothing CSI-specific to regenerate.

## ⚠️ This is not the CSI kubelet transport

The CSI spec mandates that a driver serves gRPC over a **UNIX domain socket**.
kubelet and the storage sidecars (`node-driver-registrar`,
`external-provisioner`, …) dial that socket and **do not speak HTTP/3**. QUIC is
UDP-based and cannot run over a UNIX socket, so h3 can never replace the CSI
socket.

This crate is for a driver's **own networked RPC** — for example a node-local
component talking to a remote controller or peer over QUIC across a cluster
(the motivating case is [Scion]'s workspace-as-volume drivers spanning remote
Kubernetes nodes). The CSI *types* are a convenient, already-generated gRPC
surface to reuse for that traffic; the *transport* here is deliberately not the
kubelet contract.

[Scion]: https://github.com/GoogleCloudPlatform/scion

## Status

Experimental (`v0.0.0`, `publish = false`). It depends on [tonic-h3], which is
itself an experimental `v0.0.x` crate tracking the gRPC [G2 HTTP/3 proposal][h3].
Pinned to a local checkout of tonic-h3 for now (features ahead of the published
release). Treat APIs here as unstable.

## What's in the box

| Path | Purpose |
|------|---------|
| `src/lib.rs` | QUIC `quinn` endpoint + `rustls` (aws-lc-rs) helpers configured for the `h3` ALPN, and a self-signed-cert convenience for dev/test. |
| `tests/smoke.rs` | End-to-end proof: serves CSI `Identity` over h3 and round-trips a `GetPluginInfo` call through a tonic client. |

## Example

Serve a katecsi `Identity` service over HTTP/3 and call it — see
[`tests/smoke.rs`](tests/smoke.rs) for the full, compiling version. The shape:

```rust,ignore
// server: bind a QUIC endpoint and serve a tonic router over h3
let endpoint = katecsi_h3::server_endpoint(addr, katecsi_h3::server_tls(cert, key));
let acceptor = tonic_h3::quinn::H3QuinnAcceptor::new(endpoint);
let routes = tonic::service::Routes::builder()
    .add_service(IdentityServer::new(MyDriver))
    .clone()
    .routes();
tonic_h3::server::H3Router::new(routes).serve(acceptor).await?;

// client: dial that endpoint with a normal tonic-generated client
let connector = tonic_h3::quinn::H3QuinnConnector::new(uri.clone(), "localhost".into(), client_endpoint);
let channel = tonic_h3::H3Channel::new(connector, uri, None);
let mut client = IdentityClient::new(channel);
let info = client.get_plugin_info(GetPluginInfoRequest {}).await?;
```

## Relationship to katecsi

katecsi-h3 is a **standalone sibling crate**, not a feature or workspace member
of [katecsi]. That keeps katecsi's core a light, pure-codegen crate while the
heavy QUIC/TLS dependency tree lives only here. If a `server` scaffold lands in
katecsi and an h3 acceptor becomes a first-class option alongside the UNIX
socket, this may be folded into a katecsi workspace — until then it ships on its
own cadence.

## Building

Requires `protoc` (for katecsi's codegen), a Rust toolchain ≥ **1.88**, and a C
toolchain (`cc`, `cmake`, `nasm`) for `aws-lc-rs`.

```sh
cargo test   # builds the crate and runs the h3 Identity round-trip
```

## License

MIT OR Apache-2.0.

## References

- [katecsi] — the CSI proto + tonic codegen this builds on
- [tonic-h3] — gRPC over HTTP/3 for Rust (the transport adapter)
- [G2: gRPC over HTTP/3 proposal][h3]
- [tonic / grpc-rust][tonic] — the Rust gRPC implementation underneath
