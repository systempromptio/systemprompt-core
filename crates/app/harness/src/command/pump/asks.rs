//! What the pump does with a request the engine or a chat tool puts to the
//! person: a permission request or a question is written and held under a
//! control feed or answered at once by the decider, and a desk request is
//! written as it arrives. What still waits decides whether a one-turn run
//! may end with its turn.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::Write;

use systemprompt_engine::run::{PermissionAsk, RunStatus};
use systemprompt_engine::store::SessionId;
use systemprompt_identifiers::engine::{PermissionId, QuestionId};
use systemprompt_models::session::run::QuestionAsk;
use systemprompt_routines::proposals::DeskEvent;
use tokio::sync::broadcast::error::RecvError;

use super::{Pump, PumpError};
use crate::command::event::RunEvent;

/// What a one-turn run reads once its turn has been followed to idle.
///
/// The run ends with its turn only when the engine is idle and no
/// permission or question request, no desk request and no control command
/// still waits; otherwise it stays open for them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TurnEnd {
    pub idle: bool,
    pub asks_open: bool,
    pub desk_open: bool,
    pub queued: bool,
}

impl TurnEnd {
    pub const fn releases(self) -> bool {
        self.idle && !self.asks_open && !self.desk_open && !self.queued
    }
}

impl<W: Write + Send> Pump<'_, W> {
    pub(crate) fn turn_end(&self) -> TurnEnd {
        let held = self
            .waiting
            .as_ref()
            .is_some_and(|waiting| !waiting.holds_nothing());
        TurnEnd {
            idle: self.interrupted.is_none() && self.engine.status(&self.root) == RunStatus::Idle,
            asks_open: held
                || !self.engine.pending_permissions().is_empty()
                || !self.engine.pending_questions().is_empty(),
            desk_open: self
                .feeds
                .desk
                .as_ref()
                .is_some_and(|(desk, _)| !desk.pending().requests.is_empty()),
            queued: self
                .feeds
                .controls
                .as_ref()
                .is_some_and(|feed| !feed.is_empty()),
        }
    }

    pub(super) fn permission(&mut self, ask: &PermissionAsk) -> Result<(), PumpError> {
        let held = self
            .waiting
            .as_mut()
            .map(|waiting| waiting.hold(&ask.id, &ask.session));
        if held == Some(false) {
            return Ok(());
        }
        self.emit(&RunEvent::PermissionAsked {
            ask: Box::new(ask.clone()),
        })?;
        if held.is_some() {
            return Ok(());
        }
        self.answer(&ask.id, &ask.session)
    }

    pub(crate) fn answer(
        &mut self,
        id: &PermissionId,
        session: &SessionId,
    ) -> Result<(), PumpError> {
        let (reply, source) = self.decider.permission();
        if !self.engine.reply_permission(id, reply.clone()) {
            return Ok(());
        }
        self.emit(&RunEvent::PermissionReplied {
            id: id.clone(),
            session_id: session.clone(),
            reply,
            source,
        })
    }

    pub(crate) fn on_desk(&mut self, event: Result<DeskEvent, RecvError>) -> Result<(), PumpError> {
        match event {
            Ok(DeskEvent::Request(request)) => self.emit(&RunEvent::DeskRequested { request }),
            Ok(DeskEvent::Withdraw(withdraw)) => {
                self.emit(&RunEvent::DeskWithdrawn { id: withdraw.id })
            },
            Err(RecvError::Lagged(_)) => self.desk_pending(),
            Err(RecvError::Closed) => {
                self.feeds.desk = None;
                Ok(())
            },
        }
    }

    pub(crate) fn desk_pending(&mut self) -> Result<(), PumpError> {
        let pending = self
            .feeds
            .desk
            .as_ref()
            .map(|(desk, _)| desk.pending().requests)
            .unwrap_or_default();
        for request in pending {
            self.emit(&RunEvent::DeskRequested {
                request: Box::new(request),
            })?;
        }
        Ok(())
    }

    pub(super) fn question(&mut self, ask: &QuestionAsk) -> Result<(), PumpError> {
        let held = self
            .waiting
            .as_mut()
            .map(|waiting| waiting.hold_question(&ask.id, &ask.session));
        if held == Some(false) {
            return Ok(());
        }
        self.emit(&RunEvent::QuestionAsked { ask: ask.clone() })?;
        if held.is_some() {
            return Ok(());
        }
        self.settle_question(&ask.id, &ask.session)
    }

    pub(crate) fn settle_question(
        &mut self,
        id: &QuestionId,
        session: &SessionId,
    ) -> Result<(), PumpError> {
        let (answers, source) = self.decider.question();
        if !self.engine.answer_question(id, answers.clone()) {
            return Ok(());
        }
        self.emit(&RunEvent::QuestionAnswered {
            id: id.clone(),
            session_id: session.clone(),
            answers,
            source,
        })
    }
}
