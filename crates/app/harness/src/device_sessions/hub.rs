//! [`DeviceSessions`]: the device's publishing and control for the local
//! sessions a host runs on its own engine.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_device::accounts::Accounts;
use systemprompt_device::client::with_jwt;
use systemprompt_device::control::{
    ControlConsumer, ControlCursor, ControlSource, InstanceControls,
};
use systemprompt_engine::run::Engine;
use systemprompt_engine::run::publish::{DynIngest, Journal, PublishState, Publisher};
use systemprompt_engine::store::SessionId;
use systemprompt_identifiers::{AgentName, ContextId, DeviceId};
use systemprompt_models::sessions::{
    ExecutionMode, SessionCursor, SessionOpenedPayload, SessionProvenance, TurnIndex,
};
use systemprompt_traits::{CancellationToken, OwnedTask};
use tokio::sync::watch;

use super::apply::{Target, apply};
use super::command::control_command;
use super::error::DeviceSessionError;
use super::ingest::InstanceIngest;
use super::record::{Forward, opened_event, prompts_of};

const JOURNAL_DIR: &str = "journal";
const RECORDS_DIR: &str = "records";
const CONTROL_CURSOR: &str = "control.cursor";

type Targets = Arc<Mutex<HashMap<ContextId, Target>>>;

/// What the host already holds: its engine, its accounts, the directory the
/// device keeps its session journals and control cursor in, and the
/// cancellation of its services.
#[derive(Clone)]
pub struct DeviceSessionsParts {
    pub engine: Engine,
    pub accounts: Accounts,
    pub dir: PathBuf,
    pub cancel: CancellationToken,
}

impl std::fmt::Debug for DeviceSessionsParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceSessionsParts")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

/// One engine session the host publishes, in a local mode, with the agent
/// it runs.
#[derive(Debug, Clone)]
pub struct LocalSession {
    pub session_id: SessionId,
    pub directory: PathBuf,
    pub mode: ExecutionMode,
    pub agent: AgentName,
}

pub struct DeviceSessions {
    engine: Engine,
    ingest: DynIngest,
    device_id: DeviceId,
    dir: PathBuf,
    targets: Targets,
    cancel: CancellationToken,
    _controls: OwnedTask<()>,
}

impl std::fmt::Debug for DeviceSessions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceSessions")
            .field("device_id", &self.device_id)
            .finish_non_exhaustive()
    }
}

/// The publishing of one session while it is held.
///
/// It holds the session's record id on the instance and where its upload
/// stands. Dropping it stops the publishing; what is journaled is sent when
/// the session is attached again.
pub struct SessionPublishing {
    context_id: ContextId,
    state: watch::Receiver<PublishState>,
    targets: Targets,
    _tasks: [OwnedTask<()>; 2],
}

impl std::fmt::Debug for SessionPublishing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionPublishing")
            .field("context_id", &self.context_id)
            .finish_non_exhaustive()
    }
}

impl SessionPublishing {
    #[must_use]
    pub const fn context_id(&self) -> &ContextId {
        &self.context_id
    }

    #[must_use]
    pub fn state(&self) -> watch::Receiver<PublishState> {
        self.state.clone()
    }
}

impl Drop for SessionPublishing {
    fn drop(&mut self) {
        self.targets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.context_id);
    }
}

impl DeviceSessions {
    pub async fn start(parts: DeviceSessionsParts) -> Result<Option<Self>, DeviceSessionError> {
        let accounts = &parts.accounts;
        let Some(account) = accounts.active_id() else {
            return Ok(None);
        };
        let Some(device) = accounts.device(&account)? else {
            return Ok(None);
        };
        let client = accounts.client(&account)?;
        let credentials = accounts.credentials(&account);
        let profile = {
            let client = &client;
            with_jwt(&*credentials, move |jwt| async move {
                client.profile(&jwt).await
            })
            .await?
        };
        let ingest: DynIngest = Arc::new(InstanceIngest::new(
            client.clone(),
            Arc::clone(&credentials),
            device.credential.clone(),
        ));
        let controls: Arc<dyn ControlSource> = Arc::new(InstanceControls::new(
            client,
            credentials,
            device.credential,
        ));
        Self::over(
            parts,
            profile.device_sessions,
            ingest,
            controls,
            device.device_id,
        )
        .await
    }

    pub async fn over(
        parts: DeviceSessionsParts,
        admitted: bool,
        ingest: DynIngest,
        controls: Arc<dyn ControlSource>,
        device_id: DeviceId,
    ) -> Result<Option<Self>, DeviceSessionError> {
        if !admitted {
            return Ok(None);
        }
        let consumer =
            ControlConsumer::open(controls, ControlCursor::at(parts.dir.join(CONTROL_CURSOR)))
                .await?;
        let targets: Targets = Arc::default();
        let task = consume(
            consumer,
            parts.engine.clone(),
            Arc::clone(&targets),
            parts.cancel.child_token(),
        );
        Ok(Some(Self {
            engine: parts.engine,
            ingest,
            device_id,
            dir: parts.dir,
            targets,
            cancel: parts.cancel,
            _controls: OwnedTask::spawn("device session controls", task),
        }))
    }

    pub async fn attach(
        &self,
        session: LocalSession,
    ) -> Result<SessionPublishing, DeviceSessionError> {
        let context_id = record_id(&self.dir.join(RECORDS_DIR), &session.session_id).await?;
        let journal = Journal::open(&self.dir.join(JOURNAL_DIR), context_id.clone()).await?;
        let fresh = journal.next_cursor() == SessionCursor(0);
        let publisher = Arc::new(Publisher::new(journal, Arc::clone(&self.ingest)));
        if fresh {
            let opened = opened_event(SessionOpenedPayload {
                mode: session.mode,
                provenance: SessionProvenance::Device {
                    device_id: self.device_id.clone(),
                },
                agent: Some(session.agent.clone()),
            })?;
            publisher.record(TurnIndex(0), opened).await?;
        }
        self.targets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                context_id.clone(),
                Target {
                    session: session.session_id.clone(),
                    directory: session.directory.clone(),
                    agent: session.agent.as_str().to_owned(),
                },
            );
        let forward = Forward {
            engine: self.engine.clone(),
            session: session.session_id.clone(),
            publisher: Arc::clone(&publisher),
            turn: prompts_of(&self.engine, &session.session_id).await,
        };
        let upload = Arc::clone(&publisher);
        let upload_cancel = self.cancel.child_token();
        Ok(SessionPublishing {
            context_id,
            state: publisher.state(),
            targets: Arc::clone(&self.targets),
            _tasks: [
                OwnedTask::spawn("device session upload", async move {
                    upload.run(upload_cancel).await;
                }),
                OwnedTask::spawn(
                    "device session record",
                    forward.run(self.cancel.child_token()),
                ),
            ],
        })
    }
}

async fn consume(
    mut consumer: ControlConsumer,
    engine: Engine,
    targets: Targets,
    cancel: CancellationToken,
) {
    while let Some(envelope) = consumer.next(&cancel).await {
        let target = targets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&envelope.context_id)
            .cloned();
        match target {
            Some(target) => {
                let pending = engine.pending_permissions();
                if let Some(command) = control_command(&envelope.command, &target.session, &pending)
                {
                    let applied = apply(&engine, &target, command).await;
                    tracing::debug!(seq = envelope.seq, applied, "device control carried out");
                }
            },
            None => tracing::info!(
                context = %envelope.context_id,
                seq = envelope.seq,
                "a control for a session this device does not run now; nothing to apply"
            ),
        }
        if let Err(error) = consumer.applied(envelope.seq).await {
            tracing::warn!(%error, "the control cursor could not be kept; controls stop");
            return;
        }
    }
}

async fn record_id(dir: &Path, session: &SessionId) -> Result<ContextId, DeviceSessionError> {
    let path = dir.join(format!("{}.context", session.as_str()));
    let io = |source| DeviceSessionError::RecordId {
        path: path.clone(),
        source,
    };
    match tokio::fs::read_to_string(&path).await {
        Ok(held) => {
            if let Ok(context_id) = ContextId::try_new(held.trim().to_owned()) {
                return Ok(context_id);
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {},
        Err(source) => return Err(io(source)),
    }
    let context_id = ContextId::generate();
    tokio::fs::create_dir_all(dir).await.map_err(io)?;
    tokio::fs::write(&path, context_id.as_str())
        .await
        .map_err(io)?;
    Ok(context_id)
}
