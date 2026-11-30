//! A provider's refusal of the instance's own upstream credential.
//!
//! An upstream 401 or 403 means the provider refused the credential the
//! instance holds for it, never the caller's systemprompt credential, so the
//! gateway never answers with it as its own status: a client reading 401 from
//! the gateway discards its session and signs the user out over a fault only
//! an operator can fix. [`UpstreamCredentialRefused`] carries the provider, the
//! requested model and the upstream status; the provider's body stays with the
//! source for the log and the audit row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::protocol::outbound::UpstreamError;
use crate::service::GatewayError;

pub const UPSTREAM_CREDENTIAL_REFUSED: &str = "upstream_credential_refused";

/// A provider refused the credential the instance presented for it; answered
/// as a 502 typed [`UPSTREAM_CREDENTIAL_REFUSED`].
#[derive(Debug, thiserror::Error)]
#[error(
    "{provider} refused the instance's credential for model '{model}' (upstream {upstream_status})"
)]
pub struct UpstreamCredentialRefused {
    pub provider: String,
    pub model: String,
    pub upstream_status: u16,
    #[source]
    pub source: Box<UpstreamError>,
}

#[must_use]
pub const fn credential_refusal_status(error: &UpstreamError) -> Option<u16> {
    match error {
        UpstreamError::Status { status, .. }
        | UpstreamError::Relayed { status, .. }
        | UpstreamError::UnreadableBody { status, .. }
            if matches!(*status, 401 | 403) =>
        {
            Some(*status)
        },
        UpstreamError::Status { .. }
        | UpstreamError::Relayed { .. }
        | UpstreamError::UnreadableBody { .. }
        | UpstreamError::Transport { .. }
        | UpstreamError::Timeout { .. } => None,
    }
}

impl GatewayError {
    #[must_use]
    pub fn at_provider(self, provider: &str, model: &str) -> Self {
        let Self::Upstream(source) = self else {
            return self;
        };
        match credential_refusal_status(&source) {
            Some(upstream_status) => Self::UpstreamCredentialRefused(UpstreamCredentialRefused {
                provider: provider.to_owned(),
                model: model.to_owned(),
                upstream_status,
                source: Box::new(source),
            }),
            None => Self::Upstream(source),
        }
    }
}
