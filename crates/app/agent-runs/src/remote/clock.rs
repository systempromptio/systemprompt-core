//! The wall clock of one launch of a `Remote` role, which stands still while
//! the role waits on its owner.
//!
//! A role that asked the person a question (`question_asked`, until its
//! `question_answered`) or holds a call for the owner's decision is waiting,
//! not working: the clock is paused and no deadline runs, so an unanswered
//! question leaves the session waiting rather than timing it out as a
//! failure. The time the role spent working before and after the wait is
//! counted against the same budget.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;
use std::time::Duration;

use systemprompt_identifiers::engine::QuestionId;
use systemprompt_models::agui::{AgUiEvent, CustomPayload};
use systemprompt_models::sessions::SessionCustomEvent;
use tokio::time::Instant;

#[derive(Debug, Clone)]
pub struct RoleClock {
    remaining: Duration,
    since: Option<Instant>,
    questions: HashSet<QuestionId>,
    held: usize,
}

impl RoleClock {
    #[must_use]
    pub fn start(budget: Duration, now: Instant) -> Self {
        Self {
            remaining: budget,
            since: Some(now),
            questions: HashSet::new(),
            held: 0,
        }
    }

    pub fn observe(&mut self, event: &AgUiEvent, now: Instant) {
        match session_custom(event) {
            Some(SessionCustomEvent::QuestionAsked(payload)) => {
                self.questions.insert(payload.question_id);
            },
            Some(SessionCustomEvent::QuestionAnswered(payload)) => {
                self.questions.remove(&payload.question_id);
            },
            _ => return,
        }
        self.settle(now);
    }

    pub fn set_held(&mut self, held: usize, now: Instant) {
        self.held = held;
        self.settle(now);
    }

    #[must_use]
    pub fn waiting(&self) -> bool {
        self.held > 0 || !self.questions.is_empty()
    }

    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.since.map(|since| since + self.remaining)
    }

    fn settle(&mut self, now: Instant) {
        if self.waiting() {
            if let Some(since) = self.since.take() {
                self.remaining = self
                    .remaining
                    .saturating_sub(now.saturating_duration_since(since));
            }
        } else if self.since.is_none() {
            self.since = Some(now);
        }
    }
}

fn session_custom(event: &AgUiEvent) -> Option<SessionCustomEvent> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    let CustomPayload::Generic(generic) = payload.as_ref() else {
        return None;
    };
    serde_json::to_value(generic)
        .and_then(serde_json::from_value::<SessionCustomEvent>)
        .ok()
}
