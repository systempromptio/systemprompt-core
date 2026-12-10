//! The session record: a session is a context with a mode, and the instance
//! keeps its record whatever the mode.
//!
//! [`SessionService`] creates and reads `session_records` rows for their
//! owner, appends to the durable per-turn log (`session_events`, keyed
//! `(context_id, seq)` so an append resent after a disconnect records nothing
//! twice), derives the transcript (`session_transcript`) as events complete,
//! writing each part's redacted `client_part` beside the raw one, and serves
//! the client view: [`SessionDetail`] on open and
//! [`ClientSessionEvent`]s after it. The raw log never leaves this module:
//! every event a client is given goes through
//! [`ClientSessionEvent::project`] with [`AuditRedaction`].
//!
//! Control a client sends a running session is addressed by provenance: a
//! session a device reported is controlled through `session_control_queue`,
//! whose foreign key names that session's own device; a session the instance
//! runs is handed to the [`SessionRuntime`] the runtime member provides.
//!
//! A device publishes a local session's log itself
//! ([`SessionService::ingest`]), only when the instance admits device
//! sessions, and reads and acknowledges the control queued for it
//! ([`SessionService::device_controls`]). Both record the device as heard
//! from; a live device-reported session whose device has gone quiet is read
//! as `Offline`.
//!
//! A `Remote` session takes its title from its first prompt
//! ([`opening_title`]) until its owner names it. An owner names a session,
//! archives or restores it, and deletes it once it is no longer live; an
//! archived session leaves the list unless the list asks for the archived
//! ones.
//!
//! [`SessionDetail`]: systemprompt_models::sessions::SessionDetail
//! [`ClientSessionEvent`]: systemprompt_models::sessions::ClientSessionEvent
//! [`ClientSessionEvent::project`]: systemprompt_models::sessions::ClientSessionEvent::project
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod error;
mod notify;
mod redaction;
pub mod repository;
mod runtime;
pub(crate) mod service;
mod title;
mod transcript;

pub use error::{MAX_SESSION_TITLE_LEN, PolicyRefusal, SessionsError, SessionsResult};
pub use notify::{SESSION_EVENTS_CHANNEL, SessionEventNotifier};
pub use redaction::AuditRedaction;
pub(crate) use repository::records::ClaimedRecord;
pub use repository::{NewSessionRecord, SessionRepository, SessionRow};
pub use runtime::{DynSessionRuntime, SessionRuntime, SessionRuntimeError};
pub use service::{
    ARTIFACT_REPLAY_LIMIT, ARTIFACT_REPLAY_SCAN, CONTROL_TTL, CappedStart, ControlDelivery,
    DEVICE_INDEX_RECORDS, DEVICE_INDEX_ROWS, ENGINE_CHANGES_CAP, MessageStanding, NewSession,
    Opening, PublishingDevice, REFERENCE_SCAN, SESSION_EVENT_PAGE, SessionOwner, SessionService,
    WaitingMessage, instance_only,
};
pub(crate) use service::{RelaunchClaim, ReleaseDecision};
pub use title::{OPENING_TITLE_LEN, opening_title};
pub use transcript::{PartKind, TranscriptMessage, TranscriptPart};
