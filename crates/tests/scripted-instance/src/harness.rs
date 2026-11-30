//! Whether the instance serves the harness host: the discovery document's
//! `harness` offer, and the manifest route's refusal of a caller that names
//! itself a harness, as core's gateway refuses one (a 403 whose `error_key`
//! says why).

use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use systemprompt_identifiers::headers;
use systemprompt_models::bridge::host::HostKind;
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_models::bridge::instance::HarnessOffer;
use systemprompt_models::bridge::session::{HARNESS_HOST_WITHHELD, HARNESS_NOT_ENABLED_FOR_USER};

use crate::routes::refuse_as;

/// The harness as this instance serves it. By default it is served, with
/// Drive, Brain and Governance admitted, so a headless run sees every
/// destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessScript {
    offer: HarnessOffer,
    enabled_for_user: bool,
}

impl Default for HarnessScript {
    fn default() -> Self {
        Self::served(["drive", "brain", "governance"])
    }
}

impl HarnessScript {
    /// Served, admitting the extensions named; a name that is not a
    /// kebab-case extension id is left out.
    pub fn served<'a>(extensions: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            offer: HarnessOffer::Served {
                admitted_extensions: extensions
                    .into_iter()
                    .filter_map(|id| HostExtensionId::try_new(id).ok())
                    .collect(),
            },
            enabled_for_user: true,
        }
    }

    /// No harness host on this instance: discovery says so and the manifest
    /// refuses a harness with `harness_host_withheld`.
    #[must_use]
    pub const fn withheld() -> Self {
        Self {
            offer: HarnessOffer::Withheld,
            enabled_for_user: false,
        }
    }

    /// Served, but not for the signed-in user: the manifest refuses a
    /// harness with `harness_not_enabled_for_user`.
    #[must_use]
    pub fn not_enabled_for_user(mut self) -> Self {
        self.enabled_for_user = false;
        self
    }

    pub(crate) fn offer(&self) -> HarnessOffer {
        self.offer.clone()
    }

    pub(crate) fn refusal(&self, request: &HeaderMap) -> Option<Response> {
        let caller = request
            .get(headers::CLIENT_KIND)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<HostKind>().ok());
        if caller != Some(HostKind::Harness) || self.enabled_for_user {
            return None;
        }
        let key = match self.offer {
            HarnessOffer::Withheld => HARNESS_HOST_WITHHELD,
            HarnessOffer::Served { .. } => HARNESS_NOT_ENABLED_FOR_USER,
        };
        Some(refuse_as(
            StatusCode::FORBIDDEN,
            Some(key),
            "the instance does not serve the harness to this caller",
        ))
    }
}
