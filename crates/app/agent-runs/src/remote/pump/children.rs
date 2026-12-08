//! A sub-task's child session, kept as its own record: a `subtask_started`
//! event opens the child's record under the context derived from this
//! session and the child's engine session, and is recorded naming that
//! context (`child_context`); a `child` line's event is appended to the
//! child's record, which is opened first when the line arrives before the
//! sub-task's start was seen. An event only the instance writes is dropped
//! from a child's line as from the session's own.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::ContextId;
use systemprompt_identifiers::engine::SessionId as EngineSessionId;
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};
use systemprompt_models::sessions::{SessionCustomEvent, SubtaskStartedPayload};

use super::Pump;
use crate::remote::error::RemoteRunError;
use crate::sessions::{SessionsError, instance_only};

fn subtask_started(event: &AgUiEvent) -> Option<(DateTime<Utc>, SubtaskStartedPayload)> {
    let AgUiEvent::Custom { timestamp, payload } = event else {
        return None;
    };
    let CustomPayload::Generic(generic) = payload.as_ref() else {
        return None;
    };
    let decoded =
        serde_json::to_value(generic).and_then(serde_json::from_value::<SessionCustomEvent>);
    match decoded {
        Ok(SessionCustomEvent::SubtaskStarted(started)) => Some((*timestamp, started)),
        _ => None,
    }
}

fn encoded(
    timestamp: DateTime<Utc>,
    started: SubtaskStartedPayload,
) -> Result<AgUiEvent, serde_json::Error> {
    let custom = SessionCustomEvent::SubtaskStarted(started);
    let payload: GenericCustomPayload = serde_json::from_value(serde_json::to_value(&custom)?)?;
    Ok(AgUiEvent::Custom {
        timestamp,
        payload: Box::new(CustomPayload::Generic(payload)),
    })
}

impl Pump {
    fn child_context(&self, child: &EngineSessionId) -> ContextId {
        ContextId::derived_from_child_session(&self.context_id, child)
    }

    pub(super) async fn subtask_marked(
        &self,
        event: AgUiEvent,
    ) -> Result<AgUiEvent, RemoteRunError> {
        let Some((timestamp, mut started)) = subtask_started(&event) else {
            return Ok(event);
        };
        let child = self.child_context(&started.child_session);
        if let Err(error) = self.sessions.open_child(&self.context_id, &child).await {
            tracing::warn!(context_id = %self.context_id, child_context = %child, %error, "a child session's record could not be opened");
            return Ok(event);
        }
        started.child_context = Some(child);
        Ok(encoded(timestamp, started)?)
    }

    pub(super) async fn child_event(
        &self,
        child_session: &EngineSessionId,
        event: AgUiEvent,
    ) -> Result<(), RemoteRunError> {
        if instance_only(&event) {
            tracing::warn!(context_id = %self.context_id, %child_session, event_type = ?event.event_type(), "a reserved event of a child session was dropped");
            return Ok(());
        }
        let child = self.child_context(child_session);
        match self
            .sessions
            .append_next(&child, self.turn, vec![event.clone()])
            .await
        {
            Err(SessionsError::SessionNotFound(_)) => {
                let opened = self.sessions.open_child(&self.context_id, &child).await;
                let retried = match opened {
                    Ok(_) => self
                        .sessions
                        .append_next(&child, self.turn, vec![event])
                        .await
                        .map(|_| ()),
                    Err(error) => Err(error),
                };
                if let Err(error) = retried {
                    tracing::warn!(context_id = %self.context_id, child_context = %child, %error, "a child session's line was dropped");
                }
            },
            Err(error) => {
                tracing::warn!(context_id = %self.context_id, child_context = %child, %error, "a child session's line was dropped");
            },
            Ok(_) => {},
        }
        Ok(())
    }
}
