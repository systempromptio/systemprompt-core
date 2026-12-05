//! [`ControlSource`]: where a device reads its queued control and
//! acknowledges it; [`InstanceControls`] is the instance over HTTP, with the
//! device credential a [`DeviceCredentialSource`] holds at each call.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_models::sessions::ControlBatch;

use crate::client::{ClientError, CredentialSource, SessionRefusal, SpClient, with_jwt};
use crate::protocol::DeviceCredential;

/// Why the queue could not be read or acknowledged.
#[derive(Debug, thiserror::Error)]
pub enum ControlLinkError {
    #[error("the instance could not be reached")]
    Unreachable(#[source] ClientError),
    #[error(transparent)]
    Refused(SessionRefusal),
    #[error("the instance refused the device credential")]
    DeviceRefused(DeviceCredential),
    #[error("no device is enrolled for the account's user")]
    Unenrolled,
}

/// What renewing a refused or missing device credential came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renewal {
    Renewed,
    Refused,
}

/// The control queue of one device. Held as `Arc<dyn ControlSource>` by a
/// caller that swaps the instance for a double, hence `#[async_trait]`.
#[async_trait::async_trait]
pub trait ControlSource: Send + Sync {
    async fn read(&self, after: Option<u64>) -> Result<ControlBatch, ControlLinkError>;

    async fn acknowledge(&self, through: u64) -> Result<(), ControlLinkError>;

    async fn renew(&self, _refused: Option<&DeviceCredential>) -> Renewal {
        Renewal::Refused
    }
}

/// The device credential an account holds, read at each call.
///
/// It is also the one path that renews the credential after the instance
/// refuses it. Held as `Arc<dyn DeviceCredentialSource>` by callers that swap
/// the account store for a double, hence `#[async_trait]`.
#[async_trait::async_trait]
pub trait DeviceCredentialSource: Send + Sync {
    async fn current(&self) -> Option<DeviceCredential>;

    async fn renew(&self, refused: Option<&DeviceCredential>) -> Renewal;
}

/// The instance's queue for this device: the account's JWT and the device
/// credential held now on every call.
#[derive(Clone)]
pub struct InstanceControls {
    client: SpClient,
    credentials: Arc<dyn CredentialSource>,
    device: Arc<dyn DeviceCredentialSource>,
}

impl std::fmt::Debug for InstanceControls {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstanceControls")
            .field("instance", &self.client.base())
            .finish_non_exhaustive()
    }
}

impl InstanceControls {
    #[must_use]
    pub fn new(
        client: SpClient,
        credentials: Arc<dyn CredentialSource>,
        device: Arc<dyn DeviceCredentialSource>,
    ) -> Self {
        Self {
            client,
            credentials,
            device,
        }
    }
}

#[async_trait::async_trait]
impl ControlSource for InstanceControls {
    async fn read(&self, after: Option<u64>) -> Result<ControlBatch, ControlLinkError> {
        let device = self
            .device
            .current()
            .await
            .ok_or(ControlLinkError::Unenrolled)?;
        let client = &self.client;
        let held = &device;
        let answer = with_jwt(&*self.credentials, move |jwt| async move {
            client.session_controls(&jwt, held, after).await
        })
        .await
        .map_err(ControlLinkError::Unreachable)?;
        answer.map_err(|refusal| refused(refusal, device))
    }

    async fn acknowledge(&self, through: u64) -> Result<(), ControlLinkError> {
        let device = self
            .device
            .current()
            .await
            .ok_or(ControlLinkError::Unenrolled)?;
        let client = &self.client;
        let held = &device;
        let answer = with_jwt(&*self.credentials, move |jwt| async move {
            client
                .acknowledge_session_controls(&jwt, held, through)
                .await
        })
        .await
        .map_err(ControlLinkError::Unreachable)?;
        answer.map_err(|refusal| refused(refusal, device))
    }

    async fn renew(&self, refused: Option<&DeviceCredential>) -> Renewal {
        self.device.renew(refused).await
    }
}

fn refused(refusal: SessionRefusal, device: DeviceCredential) -> ControlLinkError {
    if refusal.refuses_device() {
        ControlLinkError::DeviceRefused(device)
    } else {
        ControlLinkError::Refused(refusal)
    }
}
