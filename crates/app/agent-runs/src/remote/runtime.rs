//! [`RemoteSessions`]: the `Remote` sessions running on this node, and the
//! [`SessionRuntime`] that reaches them.
//!
//! Each running session registers the sender of its pump's control channel;
//! the session service hands it the owner's steering and cancel and every
//! decision the approval store recorded. A re-launch reserves a released
//! session's channel before it claims the record, and only while no other
//! channel is registered for it, so a message sent once the claim commits
//! waits for the new pump. Each session has a re-launch gate
//! (`RelaunchGate`): a re-launch holds it until its pump is registered or
//! the re-launch has failed, so a second message for the same released
//! session waits and then finds the session live; dropping the held gate
//! lets the next waiter in. A node slot is taken
//! before a session starts and released when its pump ends, so the per-node
//! cap holds however many sessions start at once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::sessions::DeviceControl;
use tokio::sync::{OwnedMutexGuard, OwnedSemaphorePermit, Semaphore, mpsc};

use super::error::RemoteStartError;
use crate::sessions::{SessionRuntime, SessionRuntimeError};

pub(crate) type ControlSender = mpsc::UnboundedSender<DeviceControl>;
pub(crate) type ControlReceiver = mpsc::UnboundedReceiver<DeviceControl>;

type Gate = Arc<tokio::sync::Mutex<()>>;

#[derive(Debug)]
struct Inner {
    running: Mutex<HashMap<ContextId, ControlSender>>,
    gates: Mutex<HashMap<ContextId, Gate>>,
    slots: Arc<Semaphore>,
    limit: u32,
}

#[derive(Debug, Clone)]
pub struct RemoteSessions {
    inner: Arc<Inner>,
}

#[derive(Debug)]
pub(crate) struct RelaunchGate {
    sessions: RemoteSessions,
    context_id: ContextId,
    held: Option<OwnedMutexGuard<()>>,
}

impl Drop for RelaunchGate {
    fn drop(&mut self) {
        drop(self.held.take());
        let mut gates = self
            .sessions
            .inner
            .gates
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if gates
            .get(&self.context_id)
            .is_some_and(|gate| Arc::strong_count(gate) == 1)
        {
            gates.remove(&self.context_id);
        }
    }
}

impl RemoteSessions {
    #[must_use]
    pub fn new(per_node: u32) -> Self {
        Self {
            inner: Arc::new(Inner {
                running: Mutex::new(HashMap::new()),
                gates: Mutex::new(HashMap::new()),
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

    pub(crate) async fn gate(&self, context_id: &ContextId) -> RelaunchGate {
        let gate = Arc::clone(
            self.inner
                .gates
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(context_id.clone())
                .or_default(),
        );
        let held = gate.lock_owned().await;
        RelaunchGate {
            sessions: self.clone(),
            context_id: context_id.clone(),
            held: Some(held),
        }
    }

    pub(crate) fn register(&self, context_id: ContextId) -> ControlReceiver {
        let (sender, control) = mpsc::unbounded_channel();
        self.inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(context_id, sender);
        control
    }

    pub(crate) fn reserve(&self, context_id: &ContextId) -> Option<ControlReceiver> {
        let mut running = self
            .inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if running.contains_key(context_id) {
            return None;
        }
        let (sender, control) = mpsc::unbounded_channel();
        running.insert(context_id.clone(), sender);
        drop(running);
        Some(control)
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
}

#[async_trait]
impl SessionRuntime for RemoteSessions {
    async fn deliver(
        &self,
        context_id: &ContextId,
        command: DeviceControl,
        _sent_by: Option<&UserId>,
    ) -> Result<(), SessionRuntimeError> {
        let running = self
            .inner
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let sender = running
            .get(context_id)
            .ok_or_else(|| SessionRuntimeError::NotRunning(context_id.clone()))?
            .clone();
        drop(running);
        sender
            .send(command)
            .map_err(|closed| SessionRuntimeError::Failed(Box::new(closed)))
    }
}
