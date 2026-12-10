//! Phone credentials, behind a verifier chain: the paired phone's
//! `sprd1_` credential and the signed-in phone's `sprm1_` credential.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt::Debug;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use systemprompt_extension::router::CredentialAccounts;
use systemprompt_identifiers::UserId;
use systemprompt_relay::RelayStore;
use systemprompt_relay::credential::CredentialHash;
use systemprompt_relay::ids::{PeerId, RelayDeviceId};
use systemprompt_traits::BoxedSource;

use super::RelayAuthError;

/// A phone whose credential checked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedDevice {
    pub user: UserId,
    pub device: RelayDeviceId,
    pub peer: PeerId,
    pub expires_at: Option<DateTime<Utc>>,
}

/// Checks a phone's bearer credential. `#[async_trait]` because the relay
/// state holds every sign-in path's verifier as an `Arc<dyn DeviceVerifier>`.
#[async_trait]
pub trait DeviceVerifier: Send + Sync + Debug {
    async fn verify(&self, token: &str) -> Result<Option<VerifiedDevice>, RelayAuthError>;
}

pub async fn verify_device(
    verifiers: &[Arc<dyn DeviceVerifier>],
    token: &str,
) -> Result<VerifiedDevice, RelayAuthError> {
    for verifier in verifiers {
        if let Some(device) = verifier.verify(token).await? {
            return Ok(device);
        }
    }
    Err(RelayAuthError::UnknownDevice)
}

async fn by_hash(
    store: &dyn RelayStore,
    hash: Option<CredentialHash>,
) -> Result<Option<VerifiedDevice>, RelayAuthError> {
    let Some(hash) = hash else {
        return Ok(None);
    };
    let device = store
        .find_phone_by_credential(&hash)
        .await?
        .ok_or(RelayAuthError::UnknownDevice)?;
    Ok(Some(VerifiedDevice {
        user: device.user,
        device: device.id,
        peer: device.peer,
        expires_at: None,
    }))
}

/// The account a phone's relay credential belongs to, for the kernel's
/// restricted-role gate.
#[derive(Debug, Clone)]
pub struct DeviceAccounts {
    verifiers: Vec<Arc<dyn DeviceVerifier>>,
}

impl DeviceAccounts {
    #[must_use]
    pub fn new(store: &Arc<dyn RelayStore>) -> Self {
        Self {
            verifiers: vec![
                Arc::new(DeviceCredentialVerifier::new(Arc::clone(store))),
                Arc::new(MobileCredentialVerifier::new(Arc::clone(store))),
            ],
        }
    }
}

#[async_trait]
impl CredentialAccounts for DeviceAccounts {
    async fn account_of(&self, credential: &str) -> Result<Option<UserId>, BoxedSource> {
        match verify_device(&self.verifiers, credential).await {
            Ok(device) => Ok(Some(device.user)),
            Err(RelayAuthError::UnknownDevice) => Ok(None),
            Err(error) => Err(Box::new(error)),
        }
    }
}

/// The `sprd1_` credentials a pairing claim issues.
#[derive(Debug, Clone)]
pub struct DeviceCredentialVerifier {
    store: Arc<dyn RelayStore>,
}

impl DeviceCredentialVerifier {
    #[must_use]
    pub fn new(store: Arc<dyn RelayStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl DeviceVerifier for DeviceCredentialVerifier {
    async fn verify(&self, token: &str) -> Result<Option<VerifiedDevice>, RelayAuthError> {
        by_hash(self.store.as_ref(), CredentialHash::of_presented(token)).await
    }
}

/// The `sprm1_` credentials the phone's sign-in issues.
#[derive(Debug, Clone)]
pub struct MobileCredentialVerifier {
    store: Arc<dyn RelayStore>,
}

impl MobileCredentialVerifier {
    #[must_use]
    pub fn new(store: Arc<dyn RelayStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl DeviceVerifier for MobileCredentialVerifier {
    async fn verify(&self, token: &str) -> Result<Option<VerifiedDevice>, RelayAuthError> {
        by_hash(
            self.store.as_ref(),
            CredentialHash::of_mobile_credential(token),
        )
        .await
    }
}
