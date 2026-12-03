//! An unpair's call to the relay: revoke the phone's own relay device.
//!
//! The relay's `DELETE /devices/{id}` takes the person's token. The call is
//! best effort: the kept pairing is forgotten whatever the relay answers, and
//! a device the relay no longer knows is already revoked.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use super::RelayDesktopLink;
use super::access::PersonToken;

impl RelayDesktopLink {
    // Why: with the person's token an unpair also revokes the phone's relay
    // device (`DELETE /devices/{id}`), not only the kept pairing.
    #[must_use]
    pub fn with_person(mut self, person: Arc<dyn PersonToken>) -> Self {
        self.person = Some(person);
        self
    }

    pub(super) async fn revoke_kept(&self) {
        let Some(bearer) = self.person.as_ref().and_then(|person| person.bearer()) else {
            return;
        };
        let kept = match self.vault.open() {
            Ok(Some(kept)) => kept,
            Ok(None) => return,
            Err(fault) => {
                tracing::debug!(%fault, "no kept desktop to revoke the device of");
                return;
            },
        };
        let Some(device) = kept.device.as_ref() else {
            return;
        };
        if let Err(fault) = self.access.revoke(&kept.instance, device, &bearer).await {
            tracing::warn!(%fault, "the relay did not revoke the phone's device on unpair");
        }
    }
}
