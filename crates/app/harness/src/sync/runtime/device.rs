//! The device this install enrolled for the account's user: enrolled on first
//! need with the install's fingerprint and the device label, kept sealed with
//! the account, handed to governance as device evidence. A refused enrolment is
//! tried again after 2 s, doubling up to an hour; a refused device credential
//! forgets the device while the store still holds that credential, so the next
//! capture enrols again. Enrolment and forgetting go through the install's one
//! [`DeviceRenewal`](crate::sync::device_credential::DeviceRenewal), which the
//! control channel shares. A device enrolled for another user is not used.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::accounts::DeviceEntry;
use systemprompt_device::protocol::DeviceCredential;
use systemprompt_identifiers::{ConsumerInstallationId, DeviceId, UserId};
use uuid::Uuid;

use super::{RuntimeFiles, WaitKey};
use crate::sync::cadence::enrol_delay;
use crate::sync::device_credential::{EnrolScope, device_for};
use crate::sync::poll::Scope;
use crate::sync::ports::Store;
use crate::sync::target::Target;

#[derive(Debug, Clone)]
pub(super) struct HeldDevice {
    pub(super) id: DeviceId,
    pub(super) installation: ConsumerInstallationId,
    pub(super) credential: DeviceCredential,
}

impl RuntimeFiles {
    pub(super) async fn device<S: Store, T: Target>(
        &mut self,
        scope: &Scope<S, T>,
        user: &UserId,
        enrol: bool,
    ) -> Option<HeldDevice> {
        let stored = match device_for(&scope.store, &scope.account, user) {
            Ok(stored) => stored,
            Err(error) => {
                tracing::warn!(account = %scope.account, error = %error, "the enrolled device could not be read");
                return None;
            },
        };
        let held = match stored {
            Some(entry) => Some(complete(scope, entry)),
            None if enrol => self.enrol(scope, user).await,
            None => None,
        }?;
        scope.target.set_device(Some(held.credential.clone()));
        Some(held)
    }

    async fn enrol<S: Store, T: Target>(
        &mut self,
        scope: &Scope<S, T>,
        user: &UserId,
    ) -> Option<HeldDevice> {
        let now = scope.clock.now();
        if !self.due(&WaitKey::Enrol, now) {
            return None;
        }
        let enrolled = self
            .renewal
            .enrol(EnrolScope {
                store: &scope.store,
                instance: &scope.instance,
                account: &scope.account,
                user,
                label: &self.device_label,
            })
            .await;
        match enrolled {
            Ok(entry) => {
                self.waits.remove(&WaitKey::Enrol);
                Some(complete(scope, entry))
            },
            Err(error) => {
                tracing::warn!(account = %scope.account, error = %error, "device enrolment failed");
                self.failed(WaitKey::Enrol, now, enrol_delay);
                None
            },
        }
    }

    pub(super) async fn forget_refused<S: Store, T: Target>(
        &self,
        scope: &Scope<S, T>,
        refused: &DeviceCredential,
    ) {
        match self
            .renewal
            .forget_refused(&scope.store, &scope.account, refused)
            .await
        {
            Ok(true) => scope.target.set_device(None),
            Ok(false) => {},
            Err(error) => {
                tracing::warn!(account = %scope.account, error = %error, "forgetting the device failed");
            },
        }
    }
}

pub(super) fn held_device<S: Store, T: Target>(scope: &Scope<S, T>) -> Option<HeldDevice> {
    let entry = scope.store.device(&scope.account).ok().flatten()?;
    let installation = ConsumerInstallationId::new(entry.installation?);
    Some(HeldDevice {
        id: entry.device_id,
        installation,
        credential: entry.credential,
    })
}

fn complete<S: Store, T: Target>(scope: &Scope<S, T>, mut entry: DeviceEntry) -> HeldDevice {
    let installation = if let Some(installation) = entry.installation.clone() {
        installation
    } else {
        let minted = Uuid::new_v4().hyphenated().to_string();
        entry.installation = Some(minted.clone());
        if let Err(error) = scope.store.set_device(&scope.account, &entry) {
            tracing::warn!(
                account = %scope.account,
                error = %error,
                "recording the installation id failed"
            );
        }
        minted
    };
    HeldDevice {
        id: entry.device_id,
        installation: ConsumerInstallationId::new(installation),
        credential: entry.credential,
    }
}
