//! Telling a refused certificate apart from an unreachable host.
//!
//! A TLS handshake the verifier refused surfaces from the HTTP client as a
//! connect error whose cause chain holds the `rustls` error. Only the kind of
//! refusal is read: no certificate field, name or chain is kept.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::error::Error;

use rustls::CertificateError;

/// Why the instance's certificate was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CertificateRefusal {
    #[error("the certificate is not issued by a trusted authority")]
    Untrusted,
    #[error("the certificate does not name the host")]
    HostnameMismatch,
    #[error("the certificate is expired or not yet valid")]
    Expired,
    #[error("the certificate was refused")]
    Other,
}

#[must_use]
pub fn certificate_refusal(error: &(dyn Error + 'static)) -> Option<CertificateRefusal> {
    let mut cause: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(current) = cause {
        if let Some(refusal) = refusal_of(current) {
            return Some(refusal);
        }
        cause = current.source();
    }
    None
}

fn refusal_of(error: &(dyn Error + 'static)) -> Option<CertificateRefusal> {
    let tls = error.downcast_ref::<rustls::Error>().or_else(|| {
        error
            .downcast_ref::<std::io::Error>()
            .and_then(std::io::Error::get_ref)
            .and_then(|inner| inner.downcast_ref::<rustls::Error>())
    })?;
    match tls {
        rustls::Error::InvalidCertificate(certificate) => Some(match certificate {
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
                CertificateRefusal::HostnameMismatch
            },
            CertificateError::Expired
            | CertificateError::ExpiredContext { .. }
            | CertificateError::NotValidYet
            | CertificateError::NotValidYetContext { .. } => CertificateRefusal::Expired,
            CertificateError::UnknownIssuer | CertificateError::BadSignature => {
                CertificateRefusal::Untrusted
            },
            _ => CertificateRefusal::Other,
        }),
        _ => None,
    }
}
