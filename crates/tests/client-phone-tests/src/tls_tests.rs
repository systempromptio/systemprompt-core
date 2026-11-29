//! A refused certificate is told apart from an unreachable host, from the
//! rustls error wherever it sits in the cause chain.

use rustls::CertificateError;
use systemprompt_client::{CertificateRefusal, certificate_refusal};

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
