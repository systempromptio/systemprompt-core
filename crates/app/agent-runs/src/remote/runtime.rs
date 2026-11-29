//! [`RemoteSessions`]: the `Remote` sessions running on this node, and the
//! [`SessionRuntime`] that reaches them.
//!
//! Each running session registers the sender of its pump's control channel;
//! the session service hands it the owner's steering and cancel and every
//! decision the approval store recorded. A node slot is taken before a
//! session starts and released when its pump ends, so the per-node cap holds
//! however many sessions start at once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::sessions::DeviceControl;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};

use super::error::RemoteStartError;
use crate::sessions::{SessionRuntime, SessionRuntimeError};

pub(crate) type ControlSender = mpsc::UnboundedSender<DeviceControl>;

#[derive(Debug)]
struct Inner {
    running: Mutex<HashMap<ContextId, ControlSender>>,
    slots: Arc<Semaphore>,
    limit: u32,
}

#[derive(Debug, Clone)]
pub struct RemoteSessions {
    inner: Arc<Inner>,
}

impl RemoteSessions {
    #[must_use]
    pub fn new(per_node: u32) -> Self {
        Self {
            inner: Arc::new(Inner {
                running: Mutex::new(HashMap::new()),
                slots: Arc::new(Semaphore::new(
                    usize::try_from(per_node).unwrap_or(usize::MAX),
                )),
                limit: per_node,
            }),
        }
    }

    pub(crate) fn take_slot(&self) -> Result<OwnedSemaphorePermit, RemoteStartError> {
        Arc::clone(&self.inner.slots)
            .try_acquire_owned()
            .map_err(|_full| RemoteStartError::NodeAtLimit {
                limit: self.inner.limit,
            })
    }

    pub(crate) fn register(&self, context_id: ContextId, sender: ControlSender) {
        self.inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(context_id, sender);
    }

    pub(crate) fn unregister(&self, context_id: &ContextId) {
        self.inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(context_id);
    }

    #[must_use]
    pub fn running(&self) -> usize {
        self.inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    fn sender(&self, context_id: &ContextId) -> Option<ControlSender> {
        self.inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(context_id)
            .cloned()
    }
}

#[async_trait]
impl SessionRuntime for RemoteSessions {
    async fn deliver(
        &self,
        context_id: &ContextId,
        command: DeviceControl,
        _sent_by: Option<&UserId>,
    ) -> Result<(), SessionRuntimeError> {
        let sender = self
            .sender(context_id)
            .ok_or_else(|| SessionRuntimeError::NotRunning(context_id.clone()))?;
        sender
            .send(command)
            .map_err(|closed| SessionRuntimeError::Failed(Box::new(closed)))
    }
}
