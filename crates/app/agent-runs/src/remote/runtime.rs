//! [`RemoteSessions`]: the `Remote` sessions running on this node, and the
//! [`SessionRuntime`] that reaches them.
//!
//! Each running session registers the sender of its pump's control channel;
//! the session service hands it the owner's steering and cancel and every
//! decision the approval store recorded. A message for a released session
//! that another message is already re-launching is parked under the session
//! and handed to the new pump when it registers, so it is neither lost nor
//! re-launched twice. A node slot is taken before a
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
enum Entry {
    Running(ControlSender),
    Parked(Vec<DeviceControl>),
}

#[derive(Debug)]
struct Inner {
    running: Mutex<HashMap<ContextId, Entry>>,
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
        let parked = self
            .inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(context_id.clone(), Entry::Running(sender.clone()));
        let Some(Entry::Parked(commands)) = parked else {
            return;
        };
        for command in commands {
            if sender.send(command).is_err() {
                tracing::warn!(%context_id, "a parked command did not reach the re-launched role");
            }
        }
    }

    pub(crate) fn deliver_or_park(&self, context_id: &ContextId, command: DeviceControl) {
        let mut running = self
            .inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match running.get_mut(context_id) {
            Some(Entry::Running(sender)) => {
                if sender.send(command).is_err() {
                    tracing::warn!(%context_id, "a command for a re-launched role was not taken");
                }
            },
            Some(Entry::Parked(commands)) => commands.push(command),
            None => {
                running.insert(context_id.clone(), Entry::Parked(vec![command]));
            },
        }
    }

    pub(crate) fn drop_parked(&self, context_id: &ContextId) {
        let mut running = self
            .inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if matches!(running.get(context_id), Some(Entry::Parked(_))) {
            running.remove(context_id);
        }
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
            .values()
            .filter(|entry| matches!(entry, Entry::Running(_)))
            .count()
    }

    fn sender(&self, context_id: &ContextId) -> Option<ControlSender> {
        self.inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(context_id)
            .and_then(|entry| match entry {
                Entry::Running(sender) => Some(sender.clone()),
                Entry::Parked(_) => None,
            })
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
