//! The forward of one engine session to its publisher: the
//! `session_opened` event a new record needs, then the session projection
//! of the engine's changes and events for that session alone.
//!
//! Only the projection's AG-UI events are published. A held call is not:
//! the instance records approvals itself and refuses an `approval_requested`
//! event from a device for a call it does not hold. The turn counts the
//! session's own prompts, so it carries on across a restart.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::Utc;
use systemprompt_engine::run::publish::{PublishError, Publisher};
use systemprompt_engine::run::{Engine, EngineEvent};
use systemprompt_engine::store::SessionId;
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};
use systemprompt_models::session::Message;
use systemprompt_models::sessions::{
    RemoteRoleLine, SessionCustomEvent, SessionOpenedPayload, TurnIndex,
};
use systemprompt_traits::CancellationToken;
use tokio::sync::broadcast::error::RecvError;

use crate::command::{RunEvent, SessionProjection};

pub(super) fn opened_event(opened: SessionOpenedPayload) -> Result<AgUiEvent, serde_json::Error> {
    let custom = SessionCustomEvent::SessionOpened(opened);
    let payload: GenericCustomPayload = serde_json::from_value(serde_json::to_value(&custom)?)?;
    Ok(AgUiEvent::Custom {
        timestamp: Utc::now(),
        payload: Box::new(CustomPayload::Generic(payload)),
    })
}

pub(super) async fn prompts_of(engine: &Engine, session: &SessionId) -> u32 {
    let Ok(messages) = engine.messages(session).await else {
        return 0;
    };
    let count = messages
        .iter()
        .filter(|entry| matches!(&entry.message, Message::User(user) if !user.system))
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn engine_session(event: &EngineEvent) -> Option<&SessionId> {
    match event {
        EngineEvent::Status { session, .. } | EngineEvent::SessionError { session, .. } => {
            Some(session)
        },
        EngineEvent::PermissionAsked(ask) => Some(&ask.session),
        EngineEvent::QuestionAsked(ask) => Some(&ask.session),
        EngineEvent::PermissionResolved { .. }
        | EngineEvent::QuestionResolved { .. }
        | EngineEvent::McpChanged { .. }
        | EngineEvent::ModelsChanged => None,
    }
}

pub(super) struct Forward {
    pub(super) engine: Engine,
    pub(super) session: SessionId,
    pub(super) publisher: Arc<Publisher>,
    pub(super) turn: u32,
}

impl Forward {
    pub(super) async fn run(mut self, cancel: CancellationToken) {
        let mut changes = self.engine.store().subscribe();
        let mut events = self.engine.subscribe();
        let mut projection = SessionProjection::new();
        loop {
            let run = tokio::select! {
                () = cancel.cancelled() => return,
                change = changes.recv() => match change {
                    Ok(change) if change.session_id() == Some(&self.session) => RunEvent::of_change(change),
                    Ok(_) => None,
                    Err(RecvError::Lagged(skipped)) => {
                        tracing::warn!(session = %self.session, skipped, "session changes lagged; the record misses them");
                        None
                    },
                    Err(RecvError::Closed) => return,
                },
                event = events.recv() => match event {
                    Ok(event) if engine_session(&event) == Some(&self.session) => RunEvent::of_engine(event),
                    Ok(_) => None,
                    Err(RecvError::Lagged(skipped)) => {
                        tracing::warn!(session = %self.session, skipped, "engine events lagged; the record misses them");
                        None
                    },
                    Err(RecvError::Closed) => return,
                },
            };
            let Some(run) = run else {
                continue;
            };
            if let RunEvent::Message { message } = &run
                && matches!(&**message, Message::User(user) if !user.system)
            {
                self.turn = self.turn.saturating_add(1);
            }
            for line in projection.project(&run) {
                if let Err(error) = self.record(line).await {
                    tracing::warn!(session = %self.session, %error, "the session journal failed; publishing stops");
                    return;
                }
            }
        }
    }

    async fn record(&self, line: RemoteRoleLine) -> Result<(), PublishError> {
        match line {
            RemoteRoleLine::Event { event } => self
                .publisher
                .record(TurnIndex(self.turn), event)
                .await
                .map(|_| ()),
            RemoteRoleLine::ApprovalAsked { .. }
            | RemoteRoleLine::TurnEnded { .. }
            | RemoteRoleLine::Finished { .. }
            | RemoteRoleLine::Refused { .. } => Ok(()),
        }
    }
}
