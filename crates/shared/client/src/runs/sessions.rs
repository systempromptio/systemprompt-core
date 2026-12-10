//! Sessions: the filtered, paged list; one session read as a
//! [`SessionDetail`]; the state of one session's MCP connections; renaming,
//! archiving and deleting one; starting a `Remote` session; the modes a surface
//! may start; and steering or cancelling a running session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use systemprompt_identifiers::ContextId;
use systemprompt_models::ApiPaths;
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{
    ArgumentRedaction, ClientControl, ClientEvent, ClientSessionEvent, ClientSurface,
    ConnectionStatus, ControlSendRequest, ModeAvailabilityReport, RenameSessionRequest,
    SessionConnections, SessionCursor, SessionDetail, SessionEvent, SessionListQuery, SessionPage,
    SessionReference, SessionSummary, SetSessionArchivedRequest, StartRemoteSessionRequest,
    StartRemoteSessionResponse, TurnIndex,
};

use crate::phone::{PhoneClient, PhoneError, PhoneResult, ProtocolFailure};

const CONTEXT_ID: &str = "context_id";
const SURFACE: &str = "surface";

pub(crate) struct Verbatim;

impl ArgumentRedaction for Verbatim {
    fn redact_arguments(&self, raw: &str) -> String {
        raw.to_owned()
    }

    // JSON: the trait's free-form AG-UI message, passed through unchanged.
    fn redact_message(&self, raw: &Value) -> Value {
        raw.clone()
    }
}

pub(crate) fn served(seq: SessionCursor, turn: TurnIndex, event: AgUiEvent) -> ClientSessionEvent {
    ClientSessionEvent::project(SessionEvent { seq, turn, event }, &Verbatim)
}

fn served_event(event: AgUiEvent) -> ClientEvent {
    served(SessionCursor::default(), TurnIndex::default(), event).event
}

#[derive(Deserialize)]
struct DetailWire {
    summary: SessionSummary,
    messages: AgUiEvent,
    #[serde(default)]
    state: Option<AgUiEvent>,
    #[serde(default)]
    cursor: Option<SessionCursor>,
    #[serde(default)]
    references: Vec<SessionReference>,
}

fn wire_name(value: &impl Serialize) -> PhoneResult<String> {
    match serde_json::to_value(value) {
        Ok(Value::String(name)) => Ok(name),
        Ok(_) | Err(_) => Err(PhoneError::Protocol(ProtocolFailure::Unencodable)),
    }
}

fn list_pairs(query: &SessionListQuery) -> PhoneResult<Vec<(&'static str, String)>> {
    let mut pairs = Vec::new();
    for state in &query.states {
        pairs.push(("states", wire_name(state)?));
    }
    for mode in &query.modes {
        pairs.push(("modes", mode.as_str().to_owned()));
    }
    if query.archived {
        pairs.push(("archived", "true".to_owned()));
    }
    if let Some(cursor) = &query.cursor {
        pairs.push(("cursor", cursor.clone()));
    }
    if let Some(limit) = query.limit {
        pairs.push(("limit", limit.to_string()));
    }
    if let Some(schedule) = &query.schedule {
        pairs.push(("schedule", schedule.as_str().to_owned()));
    }
    if let Some(origin) = query.origin {
        pairs.push(("origin", origin.as_str().to_owned()));
    }
    Ok(pairs)
}

impl PhoneClient {
    pub async fn list_sessions(&self, query: &SessionListQuery) -> PhoneResult<SessionPage> {
        let url = self.url(ApiPaths::SESSIONS, &[])?;
        let pairs = list_pairs(query)?;
        self.call(self.request(Method::GET, url).query(&pairs))
            .await
    }

    pub async fn read_session(&self, context_id: &ContextId) -> PhoneResult<SessionDetail> {
        let url = self.url(
            ApiPaths::SESSION_ROUTE,
            &[(CONTEXT_ID, context_id.as_str())],
        )?;
        let wire: DetailWire = self.call(self.request(Method::GET, url)).await?;
        Ok(SessionDetail {
            summary: wire.summary,
            messages: served_event(wire.messages),
            state: wire.state.map(served_event),
            cursor: wire.cursor,
            references: wire.references,
        })
    }

    pub async fn rename_session(
        &self,
        context_id: &ContextId,
        title: &str,
    ) -> PhoneResult<SessionSummary> {
        let url = self.url(
            ApiPaths::SESSION_TITLE_ROUTE,
            &[(CONTEXT_ID, context_id.as_str())],
        )?;
        let body = RenameSessionRequest {
            title: title.to_owned(),
        };
        self.call(self.request(Method::PUT, url).json(&body)).await
    }

    pub async fn set_session_archived(
        &self,
        context_id: &ContextId,
        archived: bool,
    ) -> PhoneResult<SessionSummary> {
        let url = self.url(
            ApiPaths::SESSION_ARCHIVE_ROUTE,
            &[(CONTEXT_ID, context_id.as_str())],
        )?;
        self.call(
            self.request(Method::PUT, url)
                .json(&SetSessionArchivedRequest { archived }),
        )
        .await
    }

    pub async fn session_connections(
        &self,
        context_id: &ContextId,
    ) -> PhoneResult<Vec<ConnectionStatus>> {
        let url = self.url(
            ApiPaths::SESSION_CONNECTIONS_ROUTE,
            &[(CONTEXT_ID, context_id.as_str())],
        )?;
        let wire: SessionConnections = self.call(self.request(Method::GET, url)).await?;
        Ok(wire.connections)
    }

    pub async fn delete_session(&self, context_id: &ContextId) -> PhoneResult<()> {
        let url = self.url(
            ApiPaths::SESSION_ROUTE,
            &[(CONTEXT_ID, context_id.as_str())],
        )?;
        self.call_empty(self.request(Method::DELETE, url)).await
    }

    pub async fn start_remote_session(
        &self,
        request: &StartRemoteSessionRequest,
    ) -> PhoneResult<StartRemoteSessionResponse> {
        let url = self.url(ApiPaths::SESSIONS_REMOTE, &[])?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    pub async fn session_modes(
        &self,
        surface: ClientSurface,
    ) -> PhoneResult<ModeAvailabilityReport> {
        let url = self.url(ApiPaths::SESSION_MODES, &[])?;
        let surface = wire_name(&surface)?;
        self.call(self.request(Method::GET, url).query(&[(SURFACE, surface)]))
            .await
    }

    pub async fn control_session(
        &self,
        context_id: &ContextId,
        command: ClientControl,
    ) -> PhoneResult<()> {
        let url = self.url(
            ApiPaths::SESSION_CONTROL_ROUTE,
            &[(CONTEXT_ID, context_id.as_str())],
        )?;
        self.call_empty(
            self.request(Method::POST, url)
                .json(&ControlSendRequest { command }),
        )
        .await
    }
}
