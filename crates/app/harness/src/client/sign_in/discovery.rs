//! Discovering an instance from its address, the update it offers a build
//! below its floor, and the fault a refused exchange reads as.
//!
//! `host_refusal` reads the sign-in fault a manifest refusal names from its
//! `error_key`, and `None` for any other refusal. Discovery reads the
//! instance's offer for the app's host id; only an app that claims its host
//! (not a phone) sends it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_client::SystempromptClient;
use systemprompt_device::client::{ClientError, HttpClient, Incompatibility, SpClient};
use systemprompt_models::bridge::clients::DiscoveryClients;
use systemprompt_models::bridge::gateway::EXCHANGE_CODE_EXPIRED;
use systemprompt_models::bridge::instance::{BridgeDiscovery, DISCOVERY_CONTRACT};
use systemprompt_models::bridge::session::{HOST_NOT_ENABLED_FOR_USER, HOST_WITHHELD};
use systemprompt_models::devices::DevicePlatform;
use url::Url;

use super::state::{AppIdentity, InstanceFacts, SignInFault, UpdateOffer};
use super::{Discovered, USER_AGENT};

pub(super) fn normalized(address: &str) -> Result<Url, SignInFault> {
    let trimmed = address.trim().trim_end_matches('/');
    let url = Url::parse(trimmed).map_err(|_unparsable| SignInFault::UnusableAddress)?;
    if url.cannot_be_a_base() || url.host().is_none() {
        return Err(SignInFault::UnusableAddress);
    }
    Ok(url)
}

pub(super) async fn discover(
    base: &Url,
    app: &AppIdentity,
    claims: bool,
) -> Result<Discovered, SignInFault> {
    if !app.cleartext.is_transport_secure(base) {
        return Err(SignInFault::UnusableAddress);
    }
    let host = &app.host;
    let address = base.as_str().trim_end_matches('/').to_owned();
    let document: BridgeDiscovery = SystempromptClient::new(&address)
        .map_err(|_unusable| SignInFault::UnusableAddress)?
        .get_bridge_discovery()
        .await
        .map_err(|error| match error {
            systemprompt_client::ClientError::HttpError(source) => {
                systemprompt_client::certificate_refusal(&source)
                    .map_or(SignInFault::Unreachable, SignInFault::Certificate)
            },
            systemprompt_client::ClientError::ApiError { status: 404, .. }
            | systemprompt_client::ClientError::JsonError(_) => SignInFault::NotAnInstance,
            _ => SignInFault::Unreachable,
        })?;
    if document.contract != DISCOVERY_CONTRACT {
        return Err(SignInFault::Incompatible);
    }
    let device_link = base
        .join(&document.device_link_path)
        .map_err(|_foreign| SignInFault::NotAnInstance)?;
    if device_link.origin() != base.origin() {
        return Err(SignInFault::NotAnInstance);
    }
    let http = HttpClient::new(USER_AGENT, host.clone())
        .map_err(|_no_client| SignInFault::Unreachable)?
        .with_debug_cleartext(app.cleartext.clone());
    let instance =
        SpClient::new(&address, http).map_err(|_refused| SignInFault::UnusableAddress)?;
    let instance = if claims {
        instance
    } else {
        instance.without_host_claim()
    };
    let floors = document.clients.version_floors();
    Ok(Discovered {
        facts: InstanceFacts {
            address,
            display_name: document.branding.display_name,
            sign_in_hint: document.branding.sign_in_hint,
            attachments: document.clients.attachments.clone(),
            floors,
            host_offer: document.host_offers.get(host).cloned(),
        },
        clients: document.clients,
        base: base.clone(),
        device_link,
        instance,
    })
}

#[cfg(feature = "client-instances")]
pub(crate) async fn discover_facts(
    address: &str,
    app: &AppIdentity,
    claims: bool,
) -> Result<InstanceFacts, SignInFault> {
    let base = normalized(address)?;
    discover(&base, app, claims)
        .await
        .map(|discovered| discovered.facts)
}

pub(super) fn update_offer(
    document_clients: &DiscoveryClients,
    platform: DevicePlatform,
    address: &str,
) -> Option<UpdateOffer> {
    match platform {
        DevicePlatform::Android => document_clients.android.as_ref().map(|client| UpdateOffer {
            app_id: client.app_id.as_str().to_owned(),
            location: format!("{address}{}", client.download_path),
        }),
        DevicePlatform::Ios => document_clients.ios.as_ref().map(|client| UpdateOffer {
            app_id: client.app_id.as_str().to_owned(),
            location: client.link.clone(),
        }),
        DevicePlatform::Macos | DevicePlatform::Windows | DevicePlatform::Linux => document_clients
            .desktop(platform)
            .map(|client| UpdateOffer {
                app_id: client.app_id.as_str().to_owned(),
                location: format!("{address}{}", client.download_path),
            }),
        DevicePlatform::Unknown => None,
    }
}

pub(super) fn exchange_fault(error: &ClientError) -> SignInFault {
    match error {
        ClientError::Unauthorized { error_key, .. } => {
            if error_key.as_deref() == Some(EXCHANGE_CODE_EXPIRED) {
                SignInFault::CodeExpired
            } else {
                SignInFault::CodeRejected
            }
        },
        other => fault_of(other),
    }
}

#[must_use]
pub fn host_refusal(error: &ClientError) -> Option<SignInFault> {
    let ClientError::Forbidden {
        error_key: Some(key),
        ..
    } = error
    else {
        return None;
    };
    match key.as_str() {
        HOST_WITHHELD => Some(SignInFault::HostWithheld),
        HOST_NOT_ENABLED_FOR_USER => Some(SignInFault::HostNotEnabledForUser),
        _ => None,
    }
}

pub(super) fn fault_of(error: &ClientError) -> SignInFault {
    if let Some(fault) = host_refusal(error) {
        return fault;
    }
    match error {
        ClientError::Unauthorized { .. }
        | ClientError::RouteRefused { .. }
        | ClientError::SessionMismatch { .. }
        | ClientError::Forbidden { .. }
        | ClientError::SignatureInvalid { .. }
        | ClientError::KeyChanged { .. }
        | ClientError::Protocol { .. }
        | ClientError::Credential(_) => SignInFault::Refused,
        ClientError::RateLimited { retry_after, .. } => SignInFault::RateLimited {
            retry_after: *retry_after,
        },
        ClientError::Unreachable { .. } => SignInFault::Unreachable,
        ClientError::Incompatible {
            what: Incompatibility::NotAnInstance,
            ..
        } => SignInFault::NotAnInstance,
        ClientError::Incompatible {
            what: Incompatibility::NoBridgeDiscovery,
            ..
        } => SignInFault::HostWithheld,
        ClientError::Incompatible { .. } => SignInFault::Incompatible,
        ClientError::Origin(_) | ClientError::InvalidInput { .. } => SignInFault::UnusableAddress,
    }
}
