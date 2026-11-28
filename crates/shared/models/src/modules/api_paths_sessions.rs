//! [`ApiPaths`] constants for sessions in every execution mode, their
//! control, the approvals a person answers, schedules, and the device-side
//! ingest and control routes of a local session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::ApiPaths;

impl ApiPaths {
    /// The caller's sessions in every mode, newest first, filtered by state
    /// and mode ([`crate::sessions::SessionListQuery`]).
    pub const SESSIONS: &'static str = "/api/v1/sessions";
    /// One of the caller's sessions: its summary plus the messages and state
    /// snapshot a client renders on open.
    pub const SESSION_ROUTE: &'static str = "/api/v1/sessions/{context_id}";
    /// The session's log as SSE of [`crate::sessions::ClientSessionEvent`]s
    /// (tool-call arguments redacted; the raw log is never served), resumed after `Last-Event-ID` (a
    /// [`crate::sessions::SessionCursor`]) with no gap and no duplicate.
    pub const SESSION_STREAM_ROUTE: &'static str = "/api/v1/sessions/{context_id}/stream";
    /// Steer or cancel a running session; owner only. A held call is decided
    /// on [`Self::APPROVAL_DECISION_ROUTE`], never here.
    pub const SESSION_CONTROL_ROUTE: &'static str = "/api/v1/sessions/{context_id}/control";
    /// Start a `Remote` session as the caller.
    pub const SESSIONS_REMOTE: &'static str = "/api/v1/sessions/remote";
    /// Every mode with its availability for the calling surface.
    pub const SESSION_MODES: &'static str = "/api/v1/sessions/modes";

    /// The caller's schedules: `GET` lists, `POST` creates.
    pub const SESSION_SCHEDULES: &'static str = "/api/v1/sessions/schedules";
    pub const SESSION_SCHEDULE_ROUTE: &'static str = "/api/v1/sessions/schedules/{schedule_id}";
    /// Pause or resume one schedule.
    pub const SESSION_SCHEDULE_PAUSE_ROUTE: &'static str =
        "/api/v1/sessions/schedules/{schedule_id}/pause";
    /// Fire one schedule now, starting a `Remote` session.
    pub const SESSION_SCHEDULE_RUN_ROUTE: &'static str =
        "/api/v1/sessions/schedules/{schedule_id}/run";

    /// The caller's pending approvals, in every mode.
    pub const APPROVALS: &'static str = "/api/v1/approvals";
    /// One held call, as its owner sees it.
    pub const APPROVAL_ROUTE: &'static str = "/api/v1/approvals/{call_id}";
    /// Decide a held call; owner only; the first decision wins.
    pub const APPROVAL_DECISION_ROUTE: &'static str = "/api/v1/approvals/{call_id}/decision";

    /// A device uploads its own local session's raw events, in order; the
    /// session is the one `{context_id}` names.
    pub const BRIDGE_SESSION_EVENTS_ROUTE: &'static str = "/v1/bridge/sessions/{context_id}/events";
    /// A device reads the control queued for it after a cursor.
    pub const BRIDGE_SESSION_CONTROL: &'static str = "/v1/bridge/sessions/control";
    /// A device acknowledges the control it has taken.
    pub const BRIDGE_SESSION_CONTROL_ACK: &'static str = "/v1/bridge/sessions/control/ack";
}
