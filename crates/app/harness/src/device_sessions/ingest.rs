//! [`InstanceIngest`]: the engine's [`Ingest`] over the instance's
//! `/v1/bridge/sessions/{context_id}/events`, with the account's JWT and the
//! device credential its [`DeviceCredentialSource`] holds at each call, and
//! the read back of a session's engine changes from
//! `/v1/bridge/sessions/{context_id}/engine` and of the index of the device's
//! own sessions from `/v1/bridge/sessions/engine`, refused and failed the
//! same way.
//!
//! A refusal the instance names comes back as the engine's
//! [`PublishRefusal`]: `publish_not_admitted`, `publish_not_owner`,
//! `publish_gap` and `publish_unopened` by their key, any other refusal as
//! [`PublishRefusal::Stalled`] (the instance acknowledged nothing), and so is
//! an upload while no device is enrolled. A failure
//! to get an answer is [`IngestError::Unreachable`], which the publisher
//! reads as offline and retries.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_device::client::{
    ClientError, CredentialSource, SessionAnswer, SessionRefusal, SpClient, with_jwt,
};
use systemprompt_device::control::DeviceCredentialSource;
use systemprompt_engine::run::publish::{Ingest, IngestError, PublishRefusal};
use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::{DeviceEngineIndex, EngineChanges, PublishAck, PublishBatch};

const NOT_ADMITTED: &str = "publish_not_admitted";
const NOT_OWNER: &str = "publish_not_owner";
const GAP: &str = "publish_gap";
const UNOPENED: &str = "publish_unopened";

#[derive(Clone)]
pub struct InstanceIngest {
    client: SpClient,
    credentials: Arc<dyn CredentialSource>,
    device: Arc<dyn DeviceCredentialSource>,
}

impl std::fmt::Debug for InstanceIngest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstanceIngest")
            .field("instance", &self.client.base())
            .finish_non_exhaustive()
    }
}

impl InstanceIngest {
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
impl Ingest for InstanceIngest {
    async fn publish(
        &self,
        context_id: &ContextId,
        batch: &PublishBatch,
    ) -> Result<PublishAck, IngestError> {
        let Some(device) = self.device.current().await else {
            return Err(IngestError::Refused(PublishRefusal::Stalled));
        };
        let client = &self.client;
        let device = &device;
        let answer = with_jwt(&*self.credentials, move |jwt| async move {
            client
                .publish_session(&jwt, device, context_id, batch)
                .await
        })
        .await;
        ingest_error(answer)
    }

    async fn engine_changes(&self, context_id: &ContextId) -> Result<EngineChanges, IngestError> {
        let Some(device) = self.device.current().await else {
            return Err(IngestError::Refused(PublishRefusal::Stalled));
        };
        let client = &self.client;
        let device = &device;
        let answer = with_jwt(&*self.credentials, move |jwt| async move {
            client
                .session_engine_changes(&jwt, device, context_id)
                .await
        })
        .await;
        read_back(answer)
    }

    async fn engine_index(&self) -> Result<DeviceEngineIndex, IngestError> {
        let Some(device) = self.device.current().await else {
            return Err(IngestError::Refused(PublishRefusal::Stalled));
        };
        let client = &self.client;
        let device = &device;
        let answer = with_jwt(&*self.credentials, move |jwt| async move {
            client.session_engine_index(&jwt, device).await
        })
        .await;
        read_back(answer)
    }
}

fn read_back<T>(answer: Result<SessionAnswer<T>, ClientError>) -> Result<T, IngestError> {
    match answer {
        Ok(Ok(read)) => Ok(read),
        Ok(Err(refusal)) => Err(IngestError::Refused(refusal_of(&refusal))),
        Err(error) => Err(IngestError::Unreachable {
            source: Box::new(error),
        }),
    }
}

#[must_use]
pub fn refusal_of(refusal: &SessionRefusal) -> PublishRefusal {
    match refusal.error_key.as_deref() {
        Some(NOT_ADMITTED) => PublishRefusal::NotAdmitted,
        Some(NOT_OWNER) => PublishRefusal::NotOwner,
        Some(GAP) => PublishRefusal::Gap { acknowledged: None },
        Some(UNOPENED) => PublishRefusal::Unopened,
        _ => PublishRefusal::Stalled,
    }
}

pub fn ingest_error(
    answer: Result<SessionAnswer<PublishAck>, ClientError>,
) -> Result<PublishAck, IngestError> {
    match answer {
        Ok(Ok(ack)) => Ok(ack),
        Ok(Err(refusal)) => Err(IngestError::Refused(refusal_of(&refusal))),
        Err(error) => Err(IngestError::Unreachable {
            source: Box::new(error),
        }),
    }
}
