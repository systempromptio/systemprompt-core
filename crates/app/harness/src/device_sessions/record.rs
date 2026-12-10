//! The forward of one engine session to its publisher: the
//! `session_opened` event a new record needs, then the session projection
//! of the engine's changes and events for that session alone, and the
//! committed changes of that session and every session below it.
//!
//! Only the projection's AG-UI events are published. A held call is not:
//! the instance records approvals itself and refuses an `approval_requested`
//! event from a device for a call it does not hold. The turn counts the
//! session's own prompts, so it carries on across a restart.
//!
//! The record also carries the engine's committed changes
//! (`command::engine_record`): a baseline of the session when the forward
//! starts, each recorded change of the session or a descendant session
//! (`command::engine_lineage`) before the lines projected from it, and a fresh
//! baseline when the change feed lagged, since changes were missed. A part a
//! run of text deltas grew is recorded whole before the next change that is not
//! one of its deltas.
//!
//! A feed that lags is recovered the way the run pump recovers it: a lagged
//! change feed re-reads the session's unsettled text through
//! [`SessionProjection::recover`], which emits only what the follower has not
//! been sent; a lagged event feed that finds the session idle does the same
//! and then ends the open text, so the follower sees the whole text once. A
//! lagged event feed also projects the session's pending permission and
//! question asks again. A prompt is counted toward the turn once, by its
//! message id, however a lag replays it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;
use std::sync::Arc;

use systemprompt_engine::run::publish::{PublishError, Publisher};
use systemprompt_engine::run::{Engine, EngineEvent, RunStatus};
use systemprompt_engine::store::{Change, SessionId};
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::session::{Message, MessageId, MessageWithParts};
use systemprompt_models::sessions::{
    RemoteRoleLine, SessionCustomEvent, SessionOpenedPayload, TurnIndex,
};
use systemprompt_traits::CancellationToken;
use tokio::sync::broadcast::error::RecvError;

use crate::command::engine_lineage::Lineage;
use crate::command::engine_record::{self, Streamed};
use crate::command::{Feed, RunEvent, SessionProjection};

pub(super) fn opened_event(opened: SessionOpenedPayload) -> Result<AgUiEvent, serde_json::Error> {
    engine_record::custom_event(&SessionCustomEvent::SessionOpened(opened))
}

pub(super) async fn prompts_of(engine: &Engine, session: &SessionId) -> u32 {
    engine
        .messages(session)
        .await
        .map_or(0, |messages| prompts_in(&messages))
}

const fn is_prompt(message: &Message) -> bool {
    matches!(message, Message::User(user) if !user.system)
}

fn prompts_in(messages: &[MessageWithParts]) -> u32 {
    let count = messages
        .iter()
        .filter(|entry| is_prompt(&entry.message))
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

struct Step {
    change: Option<Change>,
    run: Option<RunEvent>,
}

struct Following {
    projection: SessionProjection,
    counted: HashSet<MessageId>,
    streamed: Streamed,
    lineage: Lineage,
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
        let mut following = Following {
            projection: SessionProjection::new(),
            counted: HashSet::new(),
            streamed: Streamed::new(),
            lineage: Lineage::new(),
        };
        let mut step = self.baseline(&mut following.lineage).await;
        while step.is_ok() {
            let (change, run) = tokio::select! {
                () = cancel.cancelled() => return,
                change = changes.recv() => match change {
                    Ok(change) if change.session_id() == Some(&self.session) => {
                        (Some(change.clone()), RunEvent::of_change(change))
                    },
                    Ok(change) => (Some(change), None),
                    Err(RecvError::Lagged(missed)) => (None, Some(RunEvent::Lagged { feed: Feed::Store, missed })),
                    Err(RecvError::Closed) => return,
                },
                event = events.recv() => (None, match event {
                    Ok(event) if engine_session(&event) == Some(&self.session) => RunEvent::of_engine(event),
                    Ok(_) => None,
                    Err(RecvError::Lagged(missed)) => Some(RunEvent::Lagged { feed: Feed::Engine, missed }),
                    Err(RecvError::Closed) => return,
                }),
            };
            step = self.forward(Step { change, run }, &mut following).await;
        }
        if let Err(error) = step {
            tracing::warn!(session = %self.session, %error, "the session journal failed; publishing stops");
        }
    }

    async fn forward(&mut self, step: Step, following: &mut Following) -> Result<(), PublishError> {
        if let Some(RunEvent::Message { message }) = &step.run
            && is_prompt(message)
            && following.counted.insert(message.id().clone())
        {
            self.turn = self.turn.saturating_add(1);
        }
        if let Some(change) = &step.change
            && following
                .lineage
                .admits(self.engine.store(), &self.session, change)
        {
            self.changed(change, &mut following.streamed).await?;
        }
        let lines = match step.run {
            None => return Ok(()),
            Some(RunEvent::Lagged { feed, missed }) => {
                if matches!(feed, Feed::Store) {
                    following.streamed = Streamed::new();
                    self.baseline(&mut following.lineage).await?;
                }
                self.recovered(
                    &mut following.projection,
                    &mut following.counted,
                    feed,
                    missed,
                )
                .await
            },
            Some(run) => following.projection.project(&run),
        };
        for line in lines {
            self.record(line).await?;
        }
        Ok(())
    }

    async fn changed(&self, change: &Change, streamed: &mut Streamed) -> Result<(), PublishError> {
        if let Some(part) = streamed.settles(change)
            && let Some(whole) =
                engine_record::settled_read(self.engine.store().clone(), part).await
        {
            self.journal_change(&whole, false).await?;
        }
        if change.is_recorded() {
            self.journal_change(change, false).await?;
        }
        Ok(())
    }

    async fn baseline(&self, lineage: &mut Lineage) -> Result<(), PublishError> {
        let store = self.engine.store().clone();
        let changes = engine_record::baseline_read(store, self.session.clone()).await;
        *lineage = Lineage::of(&self.session, &changes);
        for (index, change) in changes.iter().enumerate() {
            self.journal_change(change, index == 0).await?;
        }
        Ok(())
    }

    async fn journal_change(&self, change: &Change, baseline: bool) -> Result<(), PublishError> {
        match engine_record::changed_event(change, baseline) {
            Ok(event) => self.journal(event).await,
            Err(error) => {
                tracing::warn!(session = %self.session, %error, "an engine change could not be encoded");
                Ok(())
            },
        }
    }

    async fn journal(&self, event: AgUiEvent) -> Result<(), PublishError> {
        self.publisher
            .record(TurnIndex(self.turn), event)
            .await
            .map(|_| ())
    }

    async fn recovered(
        &mut self,
        projection: &mut SessionProjection,
        counted: &mut HashSet<MessageId>,
        feed: Feed,
        missed: u64,
    ) -> Vec<RemoteRoleLine> {
        tracing::warn!(
            session = %self.session,
            ?feed,
            missed,
            "a session feed lagged; the unsettled text is read again"
        );
        let idle = self.engine.status(&self.session) == RunStatus::Idle;
        let mut lines = Vec::new();
        if matches!(feed, Feed::Engine) {
            lines.extend(self.pending_asks(projection));
            if !idle {
                return lines;
            }
        }
        lines.extend(match self.engine.messages(&self.session).await {
            Ok(messages) => {
                counted.extend(
                    messages
                        .iter()
                        .filter(|entry| is_prompt(&entry.message))
                        .map(|entry| entry.message.id().clone()),
                );
                self.turn = self.turn.max(prompts_in(&messages));
                projection.recover(&messages)
            },
            Err(error) => {
                tracing::warn!(
                    session = %self.session,
                    %error,
                    "the unsettled text could not be read again"
                );
                Vec::new()
            },
        });
        if idle {
            lines.extend(projection.project(&RunEvent::Status {
                session_id: self.session.clone(),
                status: RunStatus::Idle,
            }));
        }
        lines
    }

    fn pending_asks(&self, projection: &mut SessionProjection) -> Vec<RemoteRoleLine> {
        let permissions = self
            .engine
            .pending_permissions()
            .into_iter()
            .filter(|ask| ask.session == self.session)
            .map(|ask| RunEvent::PermissionAsked { ask: Box::new(ask) });
        let questions = self
            .engine
            .pending_questions()
            .into_iter()
            .filter(|ask| ask.session == self.session)
            .map(|ask| RunEvent::QuestionAsked { ask });
        permissions
            .chain(questions)
            .flat_map(|run| projection.project(&run))
            .collect()
    }

    async fn record(&self, line: RemoteRoleLine) -> Result<(), PublishError> {
        match line {
            RemoteRoleLine::Event { event } => self.journal(event).await,
            RemoteRoleLine::ApprovalAsked { .. }
            | RemoteRoleLine::TurnEnded { .. }
            | RemoteRoleLine::Finished { .. }
            | RemoteRoleLine::Refused { .. }
            | RemoteRoleLine::Status { .. }
            | RemoteRoleLine::Child { .. } => Ok(()),
        }
    }
}
