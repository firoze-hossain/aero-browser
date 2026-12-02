//! # Pure-Rust HTTP/3 (QUIC) Client (`quinn` + `h3` + `h3-quinn`)
//!
//! Provides native Rust HTTP/3 over QUIC + TLS 1.3 (`rustls` + `webpki-roots`)
//! with automatic HTTP/2 fallback when a host or network blocks UDP/443.

use std::net::ToSocketAddrs;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use bytes::{Buf, Bytes};

fn shared_rt() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime for http3")
    })
}

fn build_h3_client_config() -> Option<quinn::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .ok()?
    .with_root_certificates(roots)
    .with_no_client_auth();
    tls.alpn_protocols = vec![b"h3".to_vec()];
    let quic_tls = quinn::crypto::rustls::QuicClientConfig::try_from(tls).ok()?;
    Some(quinn::ClientConfig::new(Arc::new(quic_tls)))
}

/// Performs an HTTP/3 (`h3` over `quinn` QUIC) request and returns `(status, headers, body_bytes)`.
pub type Http3Response = (u16, Vec<(String, String)>, Vec<u8>);

pub fn request_h3(
    method: &str,
    url_str: &str,
    body: Option<&[u8]>,
    headers: &[(String, String)],
    timeout_secs: u64,
) -> Option<Http3Response> {
    let parsed = aero_engine::net::Url::parse(url_str)?;
    if parsed.scheme != "https" || parsed.host.is_empty() {
        return None;
    }
    let port = if parsed.port == 0 { 443 } else { parsed.port };
    let addr = format!("{}:{}", parsed.host, port)
        .to_socket_addrs()
        .ok()?
        .next()?;
    let client_cfg = build_h3_client_config()?;
    let uri: http::Uri = url_str.parse().ok()?;
    let m: http::Method = method.parse().ok()?;

    let mut req_builder = http::Request::builder().method(m).uri(uri);
    let mut has_ua = false;
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("user-agent") {
            has_ua = true;
        }
        req_builder = req_builder.header(k.as_str(), v.as_str());
    }
    if !has_ua {
        req_builder = req_builder.header(
            "user-agent",
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        );
    }
    let req = req_builder.body(()).ok()?;
    let body_vec = body.map(|b| b.to_vec());
    let host = parsed.host;

    shared_rt().block_on(async move {
        let fut = async move {
            let bind_addr: std::net::SocketAddr = if addr.is_ipv6() {
                "[::]:0".parse().ok()?
            } else {
                "0.0.0.0:0".parse().ok()?
            };
            let mut endpoint = quinn::Endpoint::client(bind_addr).ok()?;
            endpoint.set_default_client_config(client_cfg);
            let conn = endpoint.connect(addr, &host).ok()?.await.ok()?;
            let quinn_conn = h3_quinn::Connection::new(conn);
            let (mut driver, mut send_req) = h3::client::new(quinn_conn).await.ok()?;
            tokio::spawn(async move {
                let _ = std::future::poll_fn(|cx| driver.poll_close(cx)).await;
            });

            let mut stream = send_req.send_request(req).await.ok()?;
            if let Some(b) = body_vec {
                stream.send_data(Bytes::from(b)).await.ok()?;
            }
            stream.finish().await.ok()?;

            let resp = stream.recv_response().await.ok()?;
            let status = resp.status().as_u16();
            let hdrs: Vec<(String, String)> = resp
                .headers()
                .iter()
                .map(|(k, v)| {
                    (
                        k.as_str().to_ascii_lowercase(),
                        v.to_str().unwrap_or("").to_owned(),
                    )
                })
                .collect();

            let mut out = Vec::new();
            while let Ok(Some(mut chunk)) = stream.recv_data().await {
                let rem = chunk.remaining();
                let mut tmp = vec![0u8; rem];
                chunk.copy_to_slice(&mut tmp);
                out.extend_from_slice(&tmp);
            }
            endpoint.wait_idle().await;
            Some((status, hdrs, out))
        };
        tokio::time::timeout(Duration::from_secs(timeout_secs.max(1)), fut)
            .await
            .ok()
            .flatten()
    })
}
