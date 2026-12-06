//! [`RemoteControl`]: the phone's session to its paired desktop.
//!
//! It pairs from a code, connects and reconnects, keeps the desktop's
//! sessions in a [`PairedModel`], and sends what the person does: open a
//! session, prompt, answer a question, decide a permission, stop a run, and
//! unpair. Every change reaches the app through [`RemoteListener`], on a
//! runtime worker thread.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use systemprompt_identifiers::engine::{PermissionId, QuestionId, SessionId};
use systemprompt_traits::OwnedTask;

use super::connection::{RemoteConnection, RemoteSignal};
use super::link::{DesktopLink, LinkEvent, RemoteAnswer, RemoteRequest};
use super::pairing::DesktopPairing;
use super::surface::{RemoteFault, RemoteListener, RemoteSnapshot};
use crate::model::{PairedModel, PairedReply, PairedSession};
use crate::runtime;

struct Inner {
    link: Arc<dyn DesktopLink>,
    model: Mutex<PairedModel>,
    connection: Mutex<RemoteConnection>,
    listener: Mutex<Option<Arc<dyn RemoteListener>>>,
    follower: Mutex<Option<OwnedTask<()>>>,
}

/// The phone's session to its paired desktop.
#[derive(uniffi::Object)]
pub struct RemoteControl {
    inner: Arc<Inner>,
}

impl fmt::Debug for RemoteControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RemoteControl")
            .field("link", &self.inner.link)
            .finish_non_exhaustive()
    }
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drop for RemoteControl {
    fn drop(&mut self) {
        drop(held(&self.inner.follower).take());
    }
}

impl RemoteControl {
    #[must_use]
    pub fn new(link: Arc<dyn DesktopLink>, paired: bool) -> Arc<Self> {
        let connection = if paired {
            RemoteConnection::paired()
        } else {
            RemoteConnection::default()
        };
        Arc::new(Self {
            inner: Arc::new(Inner {
                link,
                model: Mutex::new(PairedModel::default()),
                connection: Mutex::new(connection),
                listener: Mutex::new(None),
                follower: Mutex::new(None),
            }),
        })
    }

    pub async fn pump(&self) -> bool {
        self.inner.pump().await
    }

    async fn send(&self, request: RemoteRequest) -> Result<(), RemoteFault> {
        let inner = Arc::clone(&self.inner);
        run(async move { inner.send(request).await }).await
    }
}

async fn run<T: Send + 'static>(
    work: impl Future<Output = Result<T, RemoteFault>> + Send + 'static,
) -> Result<T, RemoteFault> {
    runtime::run(async move { Ok(work.await) })
        .await
        .map_err(|_gone| RemoteFault::Internal)?
}

impl Inner {
    fn snapshot(&self) -> RemoteSnapshot {
        let phase = *held(&self.connection).phase();
        let model = held(&self.model);
        RemoteSnapshot {
            phase,
            desktop: model.desktop().to_owned(),
            sessions: model.sessions(),
        }
    }

    fn tell(&self) {
        let listener = held(&self.listener).clone();
        if let Some(listener) = listener {
            listener.changed(self.snapshot());
        }
    }

    fn signal(&self, signal: RemoteSignal) {
        held(&self.connection).step(signal);
        self.tell();
    }

    async fn send(&self, request: RemoteRequest) -> Result<(), RemoteFault> {
        if !held(&self.connection).is_paired() {
            return Err(RemoteFault::NotPaired);
        }
        match self.link.call(request).await? {
            RemoteAnswer::Done => Ok(()),
            RemoteAnswer::Refused { reason } => Err(RemoteFault::Refused { reason }),
        }
    }

    async fn connect(&self) -> Result<(), RemoteFault> {
        self.signal(RemoteSignal::ConnectStarted);
        match self.link.connect().await {
            Ok(()) => {
                self.signal(RemoteSignal::Connected);
                self.send(RemoteRequest::Sync).await
            },
            Err(fault) => {
                self.signal(RemoteSignal::Failed { fault });
                Err(fault.into())
            },
        }
    }

    async fn pump(&self) -> bool {
        match self.link.next().await {
            Ok(Some(LinkEvent::Model(event))) => {
                held(&self.model).apply(*event);
                self.tell();
                true
            },
            Ok(Some(LinkEvent::Closed { code, .. })) => {
                self.signal(RemoteSignal::Closed { code });
                true
            },
            Ok(None) => false,
            Err(fault) => {
                self.signal(RemoteSignal::Failed { fault });
                true
            },
        }
    }

    // Why: one follower reads the link at a time; a second connect finds it
    // running and starts none.
    fn follow_on(self: &Arc<Self>) {
        let mut follower = held(&self.follower);
        if follower.as_ref().is_some_and(|task| !task.is_finished()) {
            return;
        }
        if let Ok(runtime) = runtime::runtime() {
            let _entered = runtime.enter();
            *follower = Some(OwnedTask::spawn(
                "remote-follower",
                Arc::clone(self).follow(),
            ));
        }
    }

    async fn follow(self: Arc<Self>) {
        while self.pump().await {
            let wait = held(&self.connection).redial_in_ms();
            if let Some(wait) = wait {
                tokio::time::sleep(Duration::from_millis(u64::from(wait))).await;
                // Why: a failed redial is reported in the phase and retried by the next close.
                if let Err(fault) = self.connect().await {
                    tracing::debug!(%fault, "the redial failed");
                }
            }
        }
    }
}

#[uniffi::export]
impl RemoteControl {
    #[must_use]
    pub fn state(&self) -> RemoteSnapshot {
        self.inner.snapshot()
    }

    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "the binding lifts an id argument by value"
    )]
    pub fn session(&self, session_id: SessionId) -> Option<PairedSession> {
        held(&self.inner.model).session(&session_id)
    }

    pub fn watch(&self, listener: Arc<dyn RemoteListener>) {
        *held(&self.inner.listener) = Some(listener);
        self.inner.tell();
    }

    pub async fn pair(
        &self,
        pairing: Arc<DesktopPairing>,
        phone_name: String,
    ) -> Result<(), RemoteFault> {
        let inner = Arc::clone(&self.inner);
        run(async move {
            inner.signal(RemoteSignal::PairStarted);
            if let Err(fault) = inner.link.pair(&pairing, &phone_name).await {
                inner.signal(RemoteSignal::Failed { fault });
                return Err(fault.into());
            }
            inner.follow_on();
            inner.connect().await
        })
        .await
    }

    pub async fn connect(&self) -> Result<(), RemoteFault> {
        let inner = Arc::clone(&self.inner);
        run(async move {
            inner.connect().await?;
            inner.follow_on();
            Ok(())
        })
        .await
    }

    pub async fn open(&self, session_id: SessionId) -> Result<(), RemoteFault> {
        self.send(RemoteRequest::Open { session_id }).await
    }

    pub async fn prompt(&self, session_id: SessionId, text: String) -> Result<(), RemoteFault> {
        self.send(RemoteRequest::Prompt { session_id, text }).await
    }

    pub async fn answer(
        &self,
        question_id: QuestionId,
        answers: Vec<Vec<String>>,
    ) -> Result<(), RemoteFault> {
        self.send(RemoteRequest::Answer {
            question_id,
            answers,
        })
        .await
    }

    pub async fn dismiss(&self, question_id: QuestionId) -> Result<(), RemoteFault> {
        self.send(RemoteRequest::Dismiss { question_id }).await
    }

    pub async fn decide(
        &self,
        permission_id: PermissionId,
        reply: PairedReply,
    ) -> Result<(), RemoteFault> {
        self.send(RemoteRequest::Decide {
            permission_id,
            reply,
        })
        .await
    }

    pub async fn stop(&self, session_id: SessionId) -> Result<(), RemoteFault> {
        self.send(RemoteRequest::Stop { session_id }).await
    }

    pub async fn unpair(&self) -> Result<(), RemoteFault> {
        let inner = Arc::clone(&self.inner);
        run(async move {
            inner.link.forget().await?;
            *held(&inner.model) = PairedModel::default();
            inner.signal(RemoteSignal::Unpaired);
            Ok(())
        })
        .await
    }
}
