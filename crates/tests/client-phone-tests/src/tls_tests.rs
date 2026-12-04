//! A refused certificate is told apart from an unreachable host, from the
//! rustls error wherever it sits in the cause chain.

use std::sync::Arc;

use rustls::CertificateError;
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use systemprompt_client::{
    CertificateRefusal, PhoneClient, PhoneError, TransportFailure, certificate_refusal,
};
use systemprompt_identifiers::SessionToken;
use tokio::net::TcpListener;

// Why: a leaf for 127.0.0.1 issued by a CA no trust store holds, shared with
// the vault TLS tests rather than committing a second private key.
const UNTRUSTED_LEAF: &[u8] = include_bytes!("../../unit/infra/config/fixtures/vault_tls/leaf.pem");
const UNTRUSTED_KEY: &[u8] =
    include_bytes!("../../unit/infra/config/fixtures/vault_tls/leaf_key.pem");

fn wrapped(error: CertificateError) -> std::io::Error {
    std::io::Error::other(rustls::Error::InvalidCertificate(error))
}

#[test]
fn each_certificate_error_names_its_refusal() {
    for (error, refusal) in [
        (
            CertificateError::UnknownIssuer,
            CertificateRefusal::Untrusted,
        ),
        (
            CertificateError::NotValidForName,
            CertificateRefusal::HostnameMismatch,
        ),
        (CertificateError::Expired, CertificateRefusal::Expired),
        (CertificateError::Revoked, CertificateRefusal::Other),
    ] {
        assert_eq!(certificate_refusal(&wrapped(error)), Some(refusal));
    }
}

#[test]
fn a_connection_failure_is_no_certificate_refusal() {
    let refused = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
    assert_eq!(certificate_refusal(&refused), None);
}

#[test]
fn a_refusal_behind_nested_io_errors_is_found() {
    let nested = std::io::Error::other(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        rustls::Error::InvalidCertificate(CertificateError::UnknownIssuer),
    ));
    assert_eq!(
        certificate_refusal(&nested),
        Some(CertificateRefusal::Untrusted)
    );
}

#[derive(Debug)]
struct Wrapper(std::io::Error);

impl std::fmt::Display for Wrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("client error (Connect)")
    }
}

impl std::error::Error for Wrapper {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

#[test]
fn a_refusal_behind_a_transport_wrapper_and_a_boxed_io_error_is_found() {
    let boxed: Box<dyn std::error::Error + Send + Sync> = Box::new(
        rustls::Error::InvalidCertificate(CertificateError::NotValidForNameContext {
            expected: rustls::pki_types::ServerName::try_from("instance.example")
                .unwrap()
                .to_owned(),
            presented: Vec::new(),
        }),
    );
    let wrapped = Wrapper(std::io::Error::other(boxed));
    assert_eq!(
        certificate_refusal(&wrapped),
        Some(CertificateRefusal::HostnameMismatch)
    );
}

#[tokio::test]
async fn a_handshake_the_verifier_refuses_is_a_certificate_failure_not_a_connect_failure() {
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(UNTRUSTED_LEAF)
        .collect::<Result<_, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_slice(UNTRUSTED_KEY).unwrap();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(certs, key)
    .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        if let Ok((stream, _peer)) = listener.accept().await {
            // Why: discard-ok: the client refuses the certificate, so this
            // handshake fails by design.
            let _refused = acceptor.accept(stream).await;
        }
    });

    let client = PhoneClient::new(
        &format!("https://127.0.0.1:{port}"),
        SessionToken::new("token".to_owned()),
    )
    .unwrap();
    let failure = client.list_agents().await.unwrap_err();
    server.abort();

    match failure {
        PhoneError::Transport {
            kind: TransportFailure::Certificate { refusal },
            ..
        } => assert_eq!(refusal, CertificateRefusal::Untrusted),
        other => panic!("expected a certificate refusal, got {other:?}"),
    }
}
