//! Stopping the conversation's session, answering what it waits on, and
//! resuming a stream that failed.
//!
//! An answer to a question or a desk request takes it off the list once the
//! instance accepted it (the matching event later confirms it); a refusal is
//! the `control_fault`.
//!
//! `Stop` sends the session `Cancel` once: `stopping` while it is in
//! flight, then `stopped` once the instance accepted it (the stream then
//! ends as the session does), or `control_fault` when it refused. Nothing is
//! sent before the session exists.
//!
//! A steer or an answer the instance accepted reopens the stream after the
//! last event the conversation holds when it had ended (a finished reply or a
//! failure), so the reply it asks for is followed.
//!
//! `Retry` answers the send fault first: a send the instance refused is sent
//! again from the composer it left in place, and a message whose run ended
//! in a `RUN_ERROR` is re-sent once. With no send fault it reopens a stream
//! that ended with a failure, after the last event the conversation holds,
//! so the reply continues with no duplicate and no gap; otherwise it does
//! nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::engine::QuestionId;
use systemprompt_models::sessions::ClientControl;

use super::{Conversation, SendFault};
use crate::client::core::{StreamEnd, StreamPhase};

enum Answered {
    Question(QuestionId),
    Desk(String),
    Nothing,
}

impl Conversation {
    pub(super) async fn stop(&self) {
        let mut target = None;
        self.inner.cell.update(|state| {
            if state.stopping || state.stopped {
                return;
            }
            if let Some(context_id) = &state.context_id {
                state.stopping = true;
                state.control_fault = None;
                target = Some(context_id.clone());
            }
        });
        let Some(context_id) = target else {
            return;
        };
        let context = &self.inner.context;
        let result = context
            .phone()
            .control_session(&context_id, ClientControl::Cancel)
            .await;
        let fault = result.err().map(|error| context.fault(&error));
        self.inner.cell.update(|state| {
            state.stopping = false;
            state.stopped = fault.is_none();
            state.control_fault = fault;
        });
    }

    pub(super) async fn respond(&self, command: ClientControl) {
        let Some(context_id) = self.state().context_id else {
            return;
        };
        let answered = match &command {
            ClientControl::Answer { question_id, .. } => Answered::Question(question_id.clone()),
            ClientControl::Desk { request_id, .. } => Answered::Desk(request_id.clone()),
            _ => Answered::Nothing,
        };
        let context = &self.inner.context;
        let result = context.phone().control_session(&context_id, command).await;
        let fault = result.err().map(|error| context.fault(&error));
        let accepted = fault.is_none();
        self.inner.cell.update(|state| {
            if fault.is_none() {
                match &answered {
                    Answered::Question(id) => {
                        state.questions.retain(|asked| asked.question_id != *id);
                    },
                    Answered::Desk(id) => state.desk.retain(|request| request.request_id != *id),
                    Answered::Nothing => {},
                }
            }
            state.control_fault = fault;
        });
        if accepted {
            self.ensure_following();
        }
    }

    pub(super) async fn retry(&self) {
        let state = self.state();
        match state.send_fault {
            Some(SendFault::RunFailed { .. }) => return self.resend().await,
            Some(SendFault::Refused(_)) => return self.send().await,
            _ => {},
        }
        let failed = matches!(state.stream, StreamPhase::Ended(StreamEnd::Failed(_)));
        if let (true, Some(context_id)) = (failed, state.context_id) {
            self.follow(context_id, state.cursor);
        }
    }
}
