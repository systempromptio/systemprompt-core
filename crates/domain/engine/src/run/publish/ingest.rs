//! The instance's ingest as the publisher reaches it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::error::Error as StdError;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::{PublishAck, PublishBatch, SessionCursor};

/// The upload of one batch of a session's log to the instance.
///
/// The implementation posts the batch to
/// `ApiPaths::BRIDGE_SESSION_EVENTS_ROUTE` with the device's credential and
/// returns the instance's [`PublishAck`]. A transport failure, or an answer
/// that never arrives, is [`IngestError::Unreachable`]: the batch may or may
/// not have been recorded, and sending it again records nothing twice.
///
/// The publisher holds it as `dyn Ingest` ([`DynIngest`]) so the device and
/// the tests each supply their own transport.
#[async_trait::async_trait]
pub trait Ingest: Send + Sync {
    async fn publish(
        &self,
        context_id: &ContextId,
        batch: &PublishBatch,
    ) -> Result<PublishAck, IngestError>;
}

pub type DynIngest = Arc<dyn Ingest>;

/// Why the instance would not take an upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[serde(tag = "reason", rename_all = "snake_case")]
pub enum PublishRefusal {
    #[error("the instance does not admit sessions published by a device")]
    NotAdmitted,
    #[error("the session is not this device's to publish")]
    NotOwner,
    #[error("the upload would leave a gap after the instance's cursor {acknowledged:?}")]
    Gap {
        acknowledged: Option<SessionCursor>,
    },
    #[error("the instance has no record of the session and the upload does not open one")]
    Unopened,
    #[error("the instance holds a different event at {seq:?}")]
    Conflict { seq: SessionCursor },
    #[error("the instance acknowledged nothing of the upload")]
    Stalled,
}

/// Why an upload did not complete.
#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    #[error("the instance could not be reached")]
    Unreachable {
        #[source]
        source: Box<dyn StdError + Send + Sync>,
    },
    #[error("the instance refused the upload: {0}")]
    Refused(PublishRefusal),
}
