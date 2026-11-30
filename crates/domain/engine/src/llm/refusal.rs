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

use serde_json::Value;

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

pub(crate) fn classify(status: u16, body: &str) -> Option<Refusal> {
    let parsed = serde_json::from_str::<Value>(body).ok();
    let error = parsed.as_ref().and_then(|value| value.get("error"));
    let key = field(error, "error_key").or_else(|| field(error, "type"));
    match key {
        Some(SESSION_REFUSED_KEY) if status == 401 => Some(Refusal::Session),
        Some(UPSTREAM_CREDENTIAL_REFUSED) => Some(Refusal::ProviderCredential {
            provider: field(error, "provider").map(str::to_owned),
            model: field(error, "model").map(str::to_owned),
        }),
        _ if status == 401 => Some(Refusal::ProviderCredential {
            provider: None,
            model: None,
        }),
        _ => None,
    }
}

fn field<'a>(error: Option<&'a Value>, name: &str) -> Option<&'a str> {
    error?.get(name)?.as_str()
}
