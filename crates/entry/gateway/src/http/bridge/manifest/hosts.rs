//! The host fields of the signed manifest: the hosts a user's manifest
//! enables, the protocol filters and extensions it carries for them, and the
//! hosts it names when the bridge floor is computed.
//!
//! Every projection is over the hosts the instance serves. A host the
//! instance withholds is absent from all three fields whatever the user's
//! stored preferences say, so a stale preference row never names a host an
//! older bridge cannot parse.
//!
//! A host that configures itself asks for its manifest with
//! `x-systemprompt-client: <host id>`. When the manifest would not enable it,
//! the request is refused with a typed error naming the host and why (the
//! instance does not serve it, or this account is not enabled for it) instead
//! of a manifest the host could only read as empty.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use axum::http::HeaderMap;
use systemprompt_identifiers::{HostId, headers};
use systemprompt_manifest::services::ServicesConfig;
use systemprompt_models::bridge::host::InstanceHosts;
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_oauth::repository::EnabledHostPrefs;

use super::super::error::BridgeError;

#[must_use]
pub fn calling_host(request: &HeaderMap) -> Option<HostId> {
    let raw = request.get(headers::CLIENT_KIND)?.to_str().ok()?.trim();
    HostId::try_new(raw).ok()
}

pub fn require_served(
    caller: Option<&HostId>,
    instance: &InstanceHosts,
    enabled_hosts: &[HostId],
) -> Result<(), BridgeError> {
    let Some(host) = caller.filter(|host| instance.configures_itself(host)) else {
        return Ok(());
    };
    if enabled_hosts.contains(host) {
        return Ok(());
    }
    if instance.serves(host) {
        Err(BridgeError::HostNotEnabledForUser(host.clone()))
    } else {
        Err(BridgeError::HostWithheld(host.clone()))
    }
}

#[must_use]
pub fn user_enabled_hosts(prefs: &EnabledHostPrefs, instance: &InstanceHosts) -> Vec<HostId> {
    instance
        .enabled
        .iter()
        .filter(|host| prefs.admits(host, instance))
        .cloned()
        .collect()
}

#[must_use]
pub fn host_model_protocols_for(
    rows: Vec<(HostId, Vec<String>)>,
    instance: &InstanceHosts,
) -> BTreeMap<HostId, Vec<String>> {
    rows.into_iter()
        .filter(|(host, _)| instance.serves(host))
        .collect()
}

#[must_use]
// Why: a host that configures itself and is enabled for the user always gets
// an entry, empty when the instance admits none of its extensions, so a client
// tells "this instance admits none" (an empty list) from "not stated" (no
// entry, which is also what an older instance sends) and can show a
// destination as disabled with its reason instead of hiding it.
pub fn host_extensions_for(
    services: &ServicesConfig,
    instance: &InstanceHosts,
    enabled_hosts: &[HostId],
) -> BTreeMap<HostId, Vec<HostExtensionId>> {
    let mut declared = services.instance_host_extensions();
    enabled_hosts
        .iter()
        .filter(|host| instance.configures_itself(host))
        .map(|host| (host.clone(), declared.remove(host).unwrap_or_default()))
        .collect()
}

pub fn named<'a>(
    enabled_hosts: &'a [HostId],
    host_model_protocols: &'a BTreeMap<HostId, Vec<String>>,
    host_extensions: &'a BTreeMap<HostId, Vec<HostExtensionId>>,
) -> impl Iterator<Item = &'a HostId> + 'a {
    enabled_hosts
        .iter()
        .chain(host_model_protocols.keys())
        .chain(host_extensions.keys())
}
