//! [`ProposalDesk`]: where a chat tool's request waits for the person's answer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{broadcast, oneshot};

use crate::model::{
    ChatAnswer, ChatAnswerAccepted, ChatPending, ChatRequest, ChatRequestId, ChatWithdraw,
};

const EVENTS: usize = 64;

/// What the desk tells the window: a request to show, or one taken back.
#[derive(Debug, Clone, PartialEq)]
pub enum DeskEvent {
    Request(Box<ChatRequest>),
    Withdraw(ChatWithdraw),
}

/// Why a request got no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProposalError {
    #[error("the request was withdrawn before the person answered")]
    Withdrawn,
    #[error("a request with this id is already waiting")]
    Duplicate,
}

/// The requests waiting for an answer, shared by the chat tools and the window.
/// Cheap to clone.
#[derive(Debug, Clone)]
pub struct ProposalDesk {
    waiting: Arc<Mutex<HashMap<ChatRequestId, DeskWaiting>>>,
    events: broadcast::Sender<DeskEvent>,
}

#[derive(Debug)]
struct DeskWaiting {
    request: ChatRequest,
    reply: oneshot::Sender<ChatAnswer>,
}

struct Withdraw<'a> {
    desk: &'a ProposalDesk,
    id: ChatRequestId,
}

impl Drop for Withdraw<'_> {
    fn drop(&mut self) {
        if self.desk.waiting().remove(&self.id).is_some() {
            // Why: discard-ok: no window listening means no card to drop.
            let _sent = self.desk.events.send(DeskEvent::Withdraw(ChatWithdraw {
                id: self.id.clone(),
            }));
        }
    }
}

impl Default for ProposalDesk {
    fn default() -> Self {
        Self::new()
    }
}

impl ProposalDesk {
    pub fn new() -> Self {
        Self {
            waiting: Arc::new(Mutex::new(HashMap::new())),
            events: broadcast::channel(EVENTS).0,
        }
    }

    fn waiting(&self) -> MutexGuard<'_, HashMap<ChatRequestId, DeskWaiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DeskEvent> {
        self.events.subscribe()
    }

    pub async fn ask(&self, request: ChatRequest) -> Result<ChatAnswer, ProposalError> {
        let (reply, answered) = oneshot::channel();
        let id = request.id.clone();
        {
            let mut waiting = self.waiting();
            if waiting.contains_key(&id) {
                return Err(ProposalError::Duplicate);
            }
            waiting.insert(
                id.clone(),
                DeskWaiting {
                    request: request.clone(),
                    reply,
                },
            );
        }
        let _guard = Withdraw { desk: self, id };
        // Why: discard-ok: a window that connects later reads the request from
        // `pending`.
        let _sent = self.events.send(DeskEvent::Request(Box::new(request)));
        answered.await.map_err(|_dropped| ProposalError::Withdrawn)
    }

    pub fn answer(&self, answer: ChatAnswer) -> ChatAnswerAccepted {
        let found = self.waiting().remove(&answer.id);
        ChatAnswerAccepted {
            accepted: found.is_some_and(|waiting| waiting.reply.send(answer).is_ok()),
        }
    }

    pub fn accept(&self, id: ChatRequestId, text: impl Into<String>) -> ChatAnswerAccepted {
        self.answer(ChatAnswer {
            id,
            text: text.into(),
            error: false,
        })
    }

    pub fn reject(&self, id: ChatRequestId, text: impl Into<String>) -> ChatAnswerAccepted {
        self.answer(ChatAnswer {
            id,
            text: text.into(),
            error: true,
        })
    }

    pub fn pending(&self) -> ChatPending {
        let mut requests: Vec<ChatRequest> = self
            .waiting()
            .values()
            .map(|waiting| waiting.request.clone())
            .collect();
        requests.sort_by(|a, b| a.id.cmp(&b.id));
        ChatPending { requests }
    }
}
