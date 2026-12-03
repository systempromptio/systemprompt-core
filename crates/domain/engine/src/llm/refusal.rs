//! The instance's typed refusals of a model call, read from the gateway's
//! error body.
//!
//! The gateway marks its own refusal of the session token with
//! [`SESSION_REFUSED_KEY`] on a 401, and answers a provider's refusal of the
//! instance's upstream credential with a 502 typed
//! [`UPSTREAM_CREDENTIAL_REFUSED`]. Any other 401 is not the instance refusing
//! the session, so it is read as a provider's refusal relayed by a gateway
//! that predates the typed answer: it fails the run and never costs the user
//! their sign-in.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Deserialize;

pub(crate) const SESSION_REFUSED_KEY: &str = "gateway_authentication_refused";
pub(crate) const UPSTREAM_CREDENTIAL_REFUSED: &str = "upstream_credential_refused";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    Session,
    ProviderCredential {
        provider: Option<String>,
        model: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
struct ErrorEnvelope {
    error: Option<ErrorBody>,
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    error_key: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    provider: Option<String>,
    model: Option<String>,
}

pub(crate) fn classify(status: u16, body: &str) -> Option<Refusal> {
    // Why: discard-ok: a body that is not the gateway's JSON error carries no typed
    // refusal
    let envelope = serde_json::from_str::<ErrorEnvelope>(body).ok();
    let error = envelope.and_then(|envelope| envelope.error);
    let key = error
        .as_ref()
        .and_then(|error| error.error_key.as_deref().or(error.kind.as_deref()));
    match key {
        Some(SESSION_REFUSED_KEY) if status == 401 => Some(Refusal::Session),
        Some(UPSTREAM_CREDENTIAL_REFUSED) => {
            let (provider, model) =
                error.map_or((None, None), |error| (error.provider, error.model));
            Some(Refusal::ProviderCredential { provider, model })
        },
        _ if status == 401 => Some(Refusal::ProviderCredential {
            provider: None,
            model: None,
        }),
        _ => None,
    }
}
