//! [`SessionService`]: the session record's read and write API.
//!
//! The service is the only place a session event becomes a client event:
//! every [`ClientSessionEvent`] it returns is built by
//! [`ClientSessionEvent::project`] over the raw log with [`AuditRedaction`].
//!
//! Appends come in two forms. [`SessionService::append`] records events at
//! the positions they carry and is idempotent on `(context_id, seq)`: a
//! device's upload or a runtime's resend records nothing twice.
//! [`SessionService::append_next`] numbers events after the last recorded
//! one, under the record's row lock, and is only for a session the instance
//! runs: a device-reported log holds only what its device reported.
//!
//! The snapshot a client opens a session with covers the log up to its
//! `cursor` exactly. The cursor stops before the first text message or tool
//! call that has started and not ended, and before the first state delta
//! after the state snapshot it serves, so resuming the stream after the
//! cursor shows the client every event the snapshot does not hold, and none
//! that it does.
//!
//! A session's context is registered to its owner in the transaction that
//! creates its record (kind `session`, named for the agent until a start's
//! title or a rename names it), so every surface that asks whose a context
//! is answers for a session as it does for any conversation. A start whose
//! context cannot be registered fails with its record unwritten.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Duration, Utc};
use systemprompt_identifiers::{AgentName, ContextId, InstanceId, MessageId, ModelId, UserId};
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::ai::EffortLevel;
use systemprompt_models::sessions::{
    DeviceControl, ExecutionMode, RemoteIsolation, SessionProvenance, SessionSummary, TurnIndex,
    WorkspaceSource,
};

use super::error::{SessionsError, SessionsResult};
use super::redaction::AuditRedaction;
use super::repository::SessionRepository;
use super::runtime::DynSessionRuntime;

mod convert;
pub use convert::instance_only;
pub(crate) use convert::{custom_event, state_str, summary_of};

mod create;
mod marks;
mod read;

mod manage;

mod events;

mod standing;
pub use standing::{MessageStanding, WaitingMessage};

mod control;

mod lifecycle;
pub(crate) use lifecycle::{RelaunchClaim, ReleaseDecision};

mod device;
pub use device::PublishingDevice;

mod ingest;

mod replay;
pub use replay::{ARTIFACT_REPLAY_LIMIT, ARTIFACT_REPLAY_SCAN};
mod engine;
pub use engine::ENGINE_CHANGES_CAP;

mod references;
pub use references::REFERENCE_SCAN;

pub const SESSION_EVENT_PAGE: i64 = 500;
const DEFAULT_LIST_LIMIT: u32 = 50;
const MAX_LIST_LIMIT: u32 = 200;
pub const CONTROL_TTL: Duration = Duration::minutes(15);

/// A session to create. `node_id` names the node a `Remote` session runs
/// on, and `model` and `effort` the model and effort level its start chose,
/// which every re-launch runs on.
#[derive(Debug, Clone, Copy)]
pub struct NewSession<'a> {
    pub context_id: &'a ContextId,
    pub owner: &'a UserId,
    pub agent: &'a AgentName,
    pub mode: ExecutionMode,
    pub provenance: &'a SessionProvenance,
    pub isolation: Option<RemoteIsolation>,
    pub workspace: &'a WorkspaceSource,
    pub node_id: Option<&'a InstanceId>,
    pub model: Option<&'a ModelId>,
    pub effort: Option<&'a EffortLevel>,
}

/// What a capped start did.
///
/// It created the record, found it already there, found the session the owner
/// already started under the same key, or refused because the owner already
/// holds `active` sessions at the cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CappedStart {
    Created,
    Exists,
    Retried(ContextId),
    AtLimit { active: i64 },
}

/// The opening prompt a capped start records with its record, under the
/// client's key for the start, and the title the record takes from it.
#[derive(Debug, Clone)]
pub struct Opening<'a> {
    pub key: &'a MessageId,
    pub turn: TurnIndex,
    pub events: Vec<AgUiEvent>,
    pub title: Option<String>,
}

/// A session's record with the user who owns it.
#[derive(Debug, Clone)]
pub struct SessionOwner {
    pub owner: UserId,
    pub summary: SessionSummary,
}

/// Where a control command went.
///
/// `Released` took it nowhere: the session's
/// turn has ended and its caller re-launches or ends it. `AlreadyQueued`
/// queued nothing: the device's queue holds a steer under the same message id
/// that has not expired or that a read of the device returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlDelivery {
    Queued { seq: u64, expires_at: DateTime<Utc> },
    AlreadyQueued,
    HandedToRuntime,
    Released,
}

#[derive(Debug, Clone)]
pub(crate) struct Handoff {
    pub(crate) context_id: ContextId,
    pub(crate) command: DeviceControl,
    pub(crate) sent_by: Option<UserId>,
}

#[derive(Clone)]
pub struct SessionService {
    repo: SessionRepository,
    runtime: Option<DynSessionRuntime>,
    redaction: AuditRedaction,
    admits_device_sessions: bool,
}

impl std::fmt::Debug for SessionService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionService")
            .field("runtime", &self.runtime.is_some())
            .field("admits_device_sessions", &self.admits_device_sessions)
            .finish_non_exhaustive()
    }
}

impl SessionService {
    #[must_use]
    pub const fn new(repo: SessionRepository, runtime: Option<DynSessionRuntime>) -> Self {
        Self {
            repo,
            runtime,
            redaction: AuditRedaction,
            admits_device_sessions: false,
        }
    }

    #[must_use]
    pub const fn admitting_device_sessions(mut self, admit: bool) -> Self {
        self.admits_device_sessions = admit;
        self
    }

    #[must_use]
    pub const fn repository(&self) -> &SessionRepository {
        &self.repo
    }

    #[must_use]
    pub const fn redaction(&self) -> &AuditRedaction {
        &self.redaction
    }

    pub async fn owned(
        &self,
        owner: &UserId,
        context_id: &ContextId,
    ) -> SessionsResult<SessionOwner> {
        let row = self
            .repo
            .find_owned_session(context_id, owner)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        Ok(SessionOwner {
            owner: row.user_id.clone(),
            summary: summary_of(&row)?,
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Routed {
    Queued(ControlDelivery),
    Handoff(Handoff),
}
