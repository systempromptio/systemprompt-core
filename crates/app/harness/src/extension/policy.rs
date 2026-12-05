//! Which extensions an instance enabled for this host, read from the signed
//! manifest.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::protocol::manifest::Manifest;
use systemprompt_device::protocol::targets::enables_host;
use systemprompt_engine::run::extension::EnabledExtensions;
use systemprompt_identifiers::HostId;

/// The enablement policy: the manifest's `host_extensions` entry for a host.
///
/// It fails closed. A manifest that does not enable the host, or has no
/// `host_extensions` entry for it, enables nothing (`None`), so only required
/// extensions run. Every listed id is a slug: the manifest read refuses or
/// drops any other.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExtensionPolicy;

impl ExtensionPolicy {
    pub fn enabled_for(manifest: &Manifest, host: &HostId) -> Option<EnabledExtensions> {
        if !enables_host(&manifest.enabled_hosts, host) {
            return None;
        }
        let listed = manifest.extensions_for(host)?;
        Some(listed.iter().cloned().collect())
    }
}
