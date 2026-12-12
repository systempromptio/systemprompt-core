//! A hook grant handed to [`Governance`] from outside (a remote role's, minted
//! by the instance for its session): every applied instance uses it for its
//! plugin, so the role never provisions a hook client of its own.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::client::HookGrant;
use systemprompt_identifiers::PluginId;

use super::Governance;

impl Governance {
    pub fn preset_hook(&self, plugin: PluginId, grant: HookGrant) {
        if let Some(instance) = self.shared.instance.load_full() {
            instance.keep_grant(&plugin, grant.clone());
        }
        *self.shared.preset_hook.lock() = Some((plugin, grant));
    }
}
