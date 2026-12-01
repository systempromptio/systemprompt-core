//! [`ControlSource`]: where a device reads its queued control and
//! acknowledges it; [`InstanceControls`] is the instance over HTTP.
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
}

/// The control queue of one device. Held as `Arc<dyn ControlSource>` by a
/// caller that swaps the instance for a double, hence `#[async_trait]`.
#[async_trait::async_trait]
pub trait ControlSource: Send + Sync {
    async fn read(&self, after: Option<u64>) -> Result<ControlBatch, ControlLinkError>;

    async fn acknowledge(&self, through: u64) -> Result<(), ControlLinkError>;
}

/// The instance's queue for this device: the account's JWT and the enrolled
/// device credential on every call.
#[derive(Clone)]
pub struct InstanceControls {
    client: SpClient,
    credentials: Arc<dyn CredentialSource>,
    device: DeviceCredential,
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
        device: DeviceCredential,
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
        let client = &self.client;
        let device = &self.device;
        let answer = with_jwt(&*self.credentials, move |jwt| async move {
            client.session_controls(&jwt, device, after).await
        })
        .await
        .map_err(ControlLinkError::Unreachable)?;
        answer.map_err(ControlLinkError::Refused)
    }

    async fn acknowledge(&self, through: u64) -> Result<(), ControlLinkError> {
        let client = &self.client;
        let device = &self.device;
        let answer = with_jwt(&*self.credentials, move |jwt| async move {
            client
                .acknowledge_session_controls(&jwt, device, through)
                .await
        })
        .await
        .map_err(ControlLinkError::Unreachable)?;
        answer.map_err(ControlLinkError::Refused)
    }
}
