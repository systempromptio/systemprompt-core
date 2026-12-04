//! Whether the instance serves a host-owned host (the harness unless a test
//! names another): the discovery document's `host_offers` entry for it, and
//! the manifest route's refusal of a caller that names itself that host, as
//! core's gateway refuses one (a 403 whose `error_key` says why).

use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use systemprompt_identifiers::{HostId, headers};
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_models::bridge::instance::HostOffer;
use systemprompt_models::bridge::session::{HOST_NOT_ENABLED_FOR_USER, HOST_WITHHELD};

use crate::routes::refuse_as;

/// The harness as this instance serves it. By default it is served, with
/// Drive, Brain and Governance admitted, so a headless run sees every
/// destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessScript {
    host: HostId,
    offer: HostOffer,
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
            host: HostId::new("harness"),
            offer: HostOffer::Served {
                admitted_extensions: extensions
                    .into_iter()
                    .filter_map(|id| HostExtensionId::try_new(id).ok())
                    .collect(),
            },
            enabled_for_user: true,
        }
    }

    /// No harness host on this instance: discovery says so and the manifest
    /// refuses a harness with `host_withheld`.
    #[must_use]
    pub fn withheld() -> Self {
        Self {
            host: HostId::new("harness"),
            offer: HostOffer::Withheld,
            enabled_for_user: false,
        }
    }

    /// Served, but not for the signed-in user: the manifest refuses a
    /// harness with `host_not_enabled_for_user`.
    #[must_use]
    pub fn not_enabled_for_user(mut self) -> Self {
        self.enabled_for_user = false;
        self
    }

    /// The host-owned host this script stands for, in place of the harness.
    #[must_use]
    pub fn for_host(mut self, host: HostId) -> Self {
        self.host = host;
        self
    }

    pub(crate) const fn host(&self) -> &HostId {
        &self.host
    }

    pub(crate) fn offer(&self) -> HostOffer {
        self.offer.clone()
    }

    pub(crate) fn refusal(&self, request: &HeaderMap) -> Option<Response> {
        let caller = request
            .get(headers::CLIENT_KIND)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| HostId::try_new(value.trim()).ok());
        if caller.as_ref() != Some(&self.host) || self.enabled_for_user {
            return None;
        }
        let key = match self.offer {
            HostOffer::Withheld => HOST_WITHHELD,
            HostOffer::Served { .. } => HOST_NOT_ENABLED_FOR_USER,
        };
        Some(refuse_as(
            StatusCode::FORBIDDEN,
            Some(key),
            "the instance does not serve this host to this caller",
        ))
    }
}
