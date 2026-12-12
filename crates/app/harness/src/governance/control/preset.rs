//! What [`Governance`] is handed from outside for a remote role: the hook
//! grant the instance minted for its session, which every applied instance
//! uses for its plugin, so the role never provisions a hook client of its
//! own; and that the role's pages are fetched by the instance, since its
//! sandbox lets it reach no other host.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::atomic::Ordering;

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

    pub fn relay_fetch_through_instance(&self) {
        self.shared.relay_fetch.store(true, Ordering::SeqCst);
    }

    pub(crate) fn relays_fetch(&self) -> bool {
        self.shared.relay_fetch.load(Ordering::SeqCst)
    }
}
