//! A scripted stand-in for a systemprompt instance and for the model
//! behind it.
//!
//! A test builds a `ScriptedInstance` from fixtures, starts it in-process
//! on an ephemeral loopback port, points a device at `base_url()`, and
//! afterwards asserts on `requests()`. The same crate ships a binary so a
//! product outside the test process can be pointed at it.
//!
//! It serves discovery and health, the sign-in exchanges, identity, the
//! signed manifest and its key, the model list and profile, both model
//! protocols as scripted streams, the hook client, hook token, telemetry
//! and verdict routes, the heartbeat, device enrolment, plugin bundle
//! files, installation plans, receipts, session bindings and the Drive sync
//! feed. For a phone it serves sessions (their redacted client stream and
//! detail), approvals, schedules, documents with their folders, bodies, people
//! and comments, the notifications feed with read and seen, push tokens,
//! agents, opening an attachment upload, and the Android package. For a
//! desktop harness it serves a scripted release on the harness feed and its
//! download route. Every request
//! is recorded, the ones no route answers included, and a request naming a
//! session, approval, document or schedule no fixture holds is flagged
//! unscripted.
//!
//! Routes and header names are taken from the linked core crates
//! (`systemprompt_models::ApiPaths`, `systemprompt_identifiers::headers`)
//! and are never spelled in this crate.

mod access;
mod encode;
mod error;
mod event;
mod file;
mod guard;
mod harness;
mod instance;
mod manifest;
mod mobile;
mod model;
mod phone;
mod plugin;
mod record;
mod redact;
mod router;
mod routes;
mod script;
mod state;
mod token;
mod user;
mod verdict;

pub use access::{AppearanceScript, PairingRefusal, RefusedPairingCode};
pub use error::ScriptedInstanceError;
pub use event::Event;
pub use harness::HarnessScript;
pub use instance::{ScriptedInstance, ScriptedInstanceBuilder};
pub use manifest::{ManifestFault, ManifestFixture};
pub use mobile::{
    AndroidPackage, ApprovalScript, DocumentScript, LivePushToken, ReceivedDecision,
    RecordedControl, ScriptedEvent, SessionScript,
};
pub use model::ModelFixture;
pub use phone::{AndroidPackageFile, PhoneScript};
pub use plugin::PluginFixture;
pub use record::{RecordedBody, RequestRecord, Route};
pub use redact::ScriptedRedaction;
pub use routes::release::HarnessRelease;
pub use script::{
    Aside, Expect, ModelScript, Respond, StopReason, ToolCall, Turn, TurnFault, Usage,
};
pub use user::{TestPat, TestUser};
pub use verdict::{Verdict, VerdictScript};
