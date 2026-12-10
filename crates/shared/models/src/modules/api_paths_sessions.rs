//! [`ApiPaths`] constants for sessions in every execution mode, their
//! control, the approvals a person answers, schedules, and the device-side
//! ingest and control routes of a local session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContextId;

use super::ApiPaths;

impl ApiPaths {
    pub const SESSIONS: &'static str = "/api/v1/sessions";
    pub const SESSION_ROUTE: &'static str = "/api/v1/sessions/{context_id}";
    pub const SESSION_STREAM_ROUTE: &'static str = "/api/v1/sessions/{context_id}/stream";
    pub const SESSION_CONTROL_ROUTE: &'static str = "/api/v1/sessions/{context_id}/control";
    pub const SESSION_TITLE_ROUTE: &'static str = "/api/v1/sessions/{context_id}/title";
    pub const SESSION_ARCHIVE_ROUTE: &'static str = "/api/v1/sessions/{context_id}/archive";
    pub const SESSION_CONNECTIONS_ROUTE: &'static str = "/api/v1/sessions/{context_id}/connections";
    pub const SESSION_REFERENCES_ROUTE: &'static str = "/api/v1/sessions/{context_id}/references";
    pub const SESSIONS_REMOTE: &'static str = "/api/v1/sessions/remote";
    pub const SESSION_MODES: &'static str = "/api/v1/sessions/modes";

    pub const SESSION_SCHEDULES: &'static str = "/api/v1/sessions/schedules";
    pub const SESSION_SCHEDULE_ROUTE: &'static str = "/api/v1/sessions/schedules/{schedule_id}";
    pub const SESSION_SCHEDULE_PAUSE_ROUTE: &'static str =
        "/api/v1/sessions/schedules/{schedule_id}/pause";
    pub const SESSION_SCHEDULE_RUN_ROUTE: &'static str =
        "/api/v1/sessions/schedules/{schedule_id}/run";

    pub const APPROVALS: &'static str = "/api/v1/approvals";
    pub const APPROVAL_ROUTE: &'static str = "/api/v1/approvals/{call_id}";
    pub const APPROVAL_DECISION_ROUTE: &'static str = "/api/v1/approvals/{call_id}/decision";

    pub const BRIDGE_SESSIONS: &'static str = "/v1/bridge/sessions";
    pub const BRIDGE_SESSION_EVENTS_ROUTE: &'static str = "/v1/bridge/sessions/{context_id}/events";
    pub const BRIDGE_SESSION_ENGINE_ROUTE: &'static str = "/v1/bridge/sessions/{context_id}/engine";
    pub const BRIDGE_SESSION_ENGINE_INDEX: &'static str = "/v1/bridge/sessions/engine";
    pub const BRIDGE_SESSION_CONTROL: &'static str = "/v1/bridge/sessions/control";
    pub const BRIDGE_SESSION_CONTROL_ACK: &'static str = "/v1/bridge/sessions/control/ack";

    #[must_use]
    pub fn bridge_session_events(context_id: &ContextId) -> String {
        format!("{}/{context_id}/events", Self::BRIDGE_SESSIONS)
    }

    #[must_use]
    pub fn bridge_session_engine(context_id: &ContextId) -> String {
        format!("{}/{context_id}/engine", Self::BRIDGE_SESSIONS)
    }
}
