//! How a [`Conversation`] applies one [`ConversationAction`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::sessions::ClientControl;

use super::{Conversation, ConversationAction};
use crate::client::core::{Fault, Phase};

impl Conversation {
    pub async fn act(&self, action: ConversationAction) {
        if self.inner.context.is_revoked() {
            return self
                .inner
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            ConversationAction::Edit(text) => self.edit_composer(text),
            ConversationAction::Dictated(text) => {
                self.inner
                    .cell
                    .update(|state| state.composer.dictate(&text));
            },
            ConversationAction::Attach(file) => self.attach(file).await,
            ConversationAction::Detach { index } => self.detach_attachment(index),
            ConversationAction::Send => self.send().await,
            ConversationAction::Stop => self.stop().await,
            ConversationAction::Retry => self.retry().await,
            ConversationAction::Context(context) => {
                self.inner.cell.update(|state| state.context = context);
            },
            ConversationAction::Agent(agent) => {
                self.inner.cell.update(|state| state.agent = agent);
            },
            ConversationAction::ResumeAgent(agent) => {
                self.inner.cell.update(|state| state.resume_agent = agent);
            },
            ConversationAction::Model(model) => {
                self.inner.cell.update(|state| state.model = model);
            },
            ConversationAction::Effort(effort) => {
                self.inner.cell.update(|state| state.effort = effort);
            },
            ConversationAction::Approval(approval) => {
                self.inner.cell.update(|state| state.approval = approval);
            },
            ConversationAction::Activate(tools) => {
                self.inner.cell.update(|state| state.activate = tools);
            },
            ConversationAction::Answer {
                question_id,
                answers,
            } => {
                self.respond(ClientControl::Answer {
                    question_id,
                    answers,
                })
                .await;
            },
            ConversationAction::Permit {
                permission_id,
                reply,
            } => {
                self.respond(ClientControl::Permit {
                    permission_id,
                    reply,
                })
                .await;
            },
            ConversationAction::Desk {
                request_id,
                decision,
                text,
            } => {
                self.respond(ClientControl::Desk {
                    request_id,
                    decision,
                    text,
                })
                .await;
            },
        }
    }

    fn edit_composer(&self, text: String) {
        self.inner.cell.update(|state| {
            if text.is_empty() {
                state.composer.dictated = false;
            }
            if state.composer.text != text {
                state.composer.message_id = None;
            }
            state.composer.text = text;
        });
    }

    fn detach_attachment(&self, index: usize) {
        self.inner.cell.update(|state| {
            if index < state.composer.attachments.len() {
                state.composer.attachments.remove(index);
            }
        });
    }
}
