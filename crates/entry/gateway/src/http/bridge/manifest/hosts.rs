//! The host fields of the signed manifest: the hosts a user's manifest
//! enables, the protocol filters and extensions it carries for them, and the
//! hosts it names when the bridge floor is computed.
//!
//! Every projection is over the hosts the instance serves. A host the
//! instance withholds is absent from all three fields whatever the user's
//! stored preferences say, so a stale preference row never names a host an
//! older bridge cannot parse.
//!
//! A harness asks for its manifest with `x-systemprompt-client: harness`. When
//! the manifest would not enable it, the request is refused with a typed error
//! naming why (the instance serves no harness host, or this account is not
//! enabled for it) instead of a manifest the harness could only read as empty.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use axum::http::HeaderMap;
use systemprompt_identifiers::headers;
use systemprompt_manifest::services::ServicesConfig;
use systemprompt_models::bridge::host::{ConfigOwner, HostKind, InstanceHosts};
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_oauth::repository::EnabledHostPrefs;

use super::super::error::BridgeError;

#[must_use]
pub fn calling_host(request: &HeaderMap) -> Option<HostKind> {
    request
        .get(headers::CLIENT_KIND)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub fn require_served(
    caller: Option<HostKind>,
    instance: &InstanceHosts,
    enabled_hosts: &[HostKind],
) -> Result<(), BridgeError> {
    if caller != Some(HostKind::Harness) || enabled_hosts.contains(&HostKind::Harness) {
        return Ok(());
    }
    if instance.enabled.contains(&HostKind::Harness) {
        Err(BridgeError::HarnessNotEnabledForUser)
    } else {
        Err(BridgeError::HarnessHostWithheld)
    }
}

#[must_use]
pub fn user_enabled_hosts(prefs: &EnabledHostPrefs, instance: &InstanceHosts) -> Vec<HostKind> {
    instance
        .enabled
        .iter()
        .copied()
        .filter(|host| prefs.admits(*host, instance))
        .collect()
}

#[must_use]
pub fn host_model_protocols_for(
    rows: Vec<(HostKind, Vec<String>)>,
    instance: &InstanceHosts,
) -> BTreeMap<HostKind, Vec<String>> {
    rows.into_iter()
        .filter(|(host, _)| instance.enabled.contains(host))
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
    enabled_hosts: &[HostKind],
) -> BTreeMap<HostKind, Vec<HostExtensionId>> {
    let mut declared = services.instance_host_extensions();
    enabled_hosts
        .iter()
        .copied()
        .filter(|host| host.config_owner() == ConfigOwner::Host)
        .map(|host| (host, declared.remove(&host).unwrap_or_default()))
        .collect()
}

pub fn named<'a>(
    enabled_hosts: &'a [HostKind],
    host_model_protocols: &'a BTreeMap<HostKind, Vec<String>>,
    host_extensions: &'a BTreeMap<HostKind, Vec<HostExtensionId>>,
) -> impl Iterator<Item = HostKind> + 'a {
    enabled_hosts
        .iter()
        .chain(host_model_protocols.keys())
        .chain(host_extensions.keys())
        .copied()
}
