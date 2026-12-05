//! The device credential an account holds: read from the account store at
//! each use, never a copy kept from start-up, and renewed along one path the
//! sync loop and the control channel share.
//!
//! [`device_for`] is the one reading of the enrolled device: a device enrolled
//! for another user than the account's is not this account's. [`DeviceRenewal`]
//! forgets a refused credential only while the store still holds that very
//! credential, and enrols only while the store holds no device for the user,
//! both behind the account store's one gate; refusals seen at once by the sync
//! loop and the control channel therefore enrol once, and whoever comes second
//! reads the credential the first one kept. [`AccountDevice`] is the
//! [`DeviceCredentialSource`] the control channel and the session upload read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_device::accounts::{AccountsError, DeviceEntry};
use systemprompt_device::client::{ClientError, with_jwt};
use systemprompt_device::control::{DeviceCredentialSource, Renewal};
use systemprompt_device::protocol::DeviceCredential;
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::protocol::names::device_fingerprint;
use systemprompt_identifiers::UserId;
use systemprompt_models::bridge::gateway::SelfEnrollRequest;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::sync::ports::{Instance, Store};

pub fn device_for<S: Store>(
    store: &S,
    account: &AccountId,
    user: &UserId,
) -> Result<Option<DeviceEntry>, AccountsError> {
    Ok(store.device(account)?.filter(|entry| &entry.user == user))
}

/// Why an enrolment left no device for the user.
#[derive(Debug, thiserror::Error)]
pub enum EnrolError {
    #[error("the instance did not enrol the device")]
    Instance(#[source] ClientError),
    #[error("the instance enrolled the device for another user")]
    OtherUser,
    #[error("the enrolled device could not be read or kept")]
    Accounts(#[source] AccountsError),
}

/// What one enrolment runs over: the account's store and instance, the
/// account's user and the label the device is enrolled under.
pub struct EnrolScope<'a, S: Store> {
    pub store: &'a S,
    pub instance: &'a S::Instance,
    pub account: &'a AccountId,
    pub user: &'a UserId,
    pub label: &'a str,
}

impl<S: Store> std::fmt::Debug for EnrolScope<'_, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnrolScope")
            .field("account", self.account)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

/// The device renewal of an account store, behind the store's one gate
/// ([`Store::renewal_gate`]); a host cannot build a second gate.
#[derive(Debug, Clone)]
pub struct DeviceRenewal {
    gate: Arc<Mutex<()>>,
}

impl DeviceRenewal {
    #[must_use]
    pub fn of<S: Store>(store: &S) -> Self {
        Self {
            gate: store.renewal_gate(),
        }
    }

    pub async fn forget_refused<S: Store>(
        &self,
        store: &S,
        account: &AccountId,
        refused: &DeviceCredential,
    ) -> Result<bool, AccountsError> {
        let _held = self.gate.lock().await;
        let stored = store.device(account)?;
        if !stored.is_some_and(|entry| entry.credential.expose() == refused.expose()) {
            return Ok(false);
        }
        tracing::warn!(
            account = %account,
            "the instance refused the device credential; forgetting the device"
        );
        store.forget_device(account)?;
        Ok(true)
    }

    pub async fn enrol<S: Store>(
        &self,
        scope: EnrolScope<'_, S>,
    ) -> Result<DeviceEntry, EnrolError> {
        let _held = self.gate.lock().await;
        if let Some(entry) =
            device_for(scope.store, scope.account, scope.user).map_err(EnrolError::Accounts)?
        {
            return Ok(entry);
        }
        let request = SelfEnrollRequest {
            fingerprint: device_fingerprint(&scope.store.install_id(), scope.user),
            label: scope.label.to_owned(),
        };
        let source = scope.store.credentials(scope.account);
        let instance = scope.instance;
        let body = &request;
        let enrolment = with_jwt(&*source, move |jwt| async move {
            instance.enrol_device(&jwt, body).await
        })
        .await
        .map_err(EnrolError::Instance)?;
        if &enrolment.consumer_id != scope.user {
            return Err(EnrolError::OtherUser);
        }
        let entry = DeviceEntry {
            device_id: enrolment.device_id,
            user: enrolment.consumer_id,
            installation: Some(Uuid::new_v4().hyphenated().to_string()),
            credential: enrolment.credential,
        };
        scope
            .store
            .set_device(scope.account, &entry)
            .map_err(EnrolError::Accounts)?;
        tracing::info!(account = %scope.account, device = %entry.device_id, "device enrolled");
        Ok(entry)
    }
}

/// One account's device credential as the control channel and the session
/// upload read it: from the store at each call, renewed through the store's
/// [`DeviceRenewal`].
#[derive(Clone)]
pub struct AccountDevice<S: Store> {
    pub store: S,
    pub instance: S::Instance,
    pub account: AccountId,
    pub user: UserId,
    pub label: String,
}

impl<S: Store> std::fmt::Debug for AccountDevice<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountDevice")
            .field("account", &self.account)
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

#[async_trait::async_trait]
impl<S: Store> DeviceCredentialSource for AccountDevice<S> {
    async fn current(&self) -> Option<DeviceCredential> {
        match device_for(&self.store, &self.account, &self.user) {
            Ok(entry) => entry.map(|entry| entry.credential),
            Err(error) => {
                tracing::warn!(account = %self.account, error = %error, "the enrolled device could not be read");
                None
            },
        }
    }

    async fn renew(&self, refused: Option<&DeviceCredential>) -> Renewal {
        let renewal = DeviceRenewal::of(&self.store);
        if let Some(refused) = refused
            && let Err(error) = renewal
                .forget_refused(&self.store, &self.account, refused)
                .await
        {
            tracing::warn!(account = %self.account, error = %error, "forgetting the refused device failed");
            return Renewal::Refused;
        }
        let scope = EnrolScope {
            store: &self.store,
            instance: &self.instance,
            account: &self.account,
            user: &self.user,
            label: &self.label,
        };
        match renewal.enrol(scope).await {
            Ok(_) => Renewal::Renewed,
            Err(error) => {
                tracing::warn!(account = %self.account, error = %error, "the device could not be enrolled again");
                Renewal::Refused
            },
        }
    }
}
