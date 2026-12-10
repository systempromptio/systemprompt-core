//! Claiming the composer, delivering a message (starting the session or
//! steering it), re-sending the last message after its run failed, and
//! following the session's stream.
//!
//! A start and a steer carry the conversation's activation list (the deferred
//! tools the session loads, such as the section the chat was moved to) and
//! the composer's message id, and the conversation's agent and resume agent
//! while they are set,
//! so a send repeated
//! after it failed is the same start or message to the instance. A re-send
//! delivers the text of the last sent message once, under that message's id,
//! without adding it to `sent` again; the run's fault is cleared when the
//! instance accepts it, and kept beside the refusal in `control_fault` when it
//! does not.
//!
//! An accepted steer, sent or re-sent, follows the session again from the
//! last event the conversation holds, whatever the stream's phase: the
//! session may have been released and re-launched for that steer before the
//! open stream read its `end` frame. The new follower replaces the old one,
//! and an event at or before the cursor is not taken twice.
//!
//! A send is refused while an attachment is still uploading, and while one
//! the instance refused or whose upload failed is still in the composer:
//! the user removes it first, so nothing is sent without what they attached.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_client::PhoneError;
use systemprompt_identifiers::{ContextId, MessageId};
use systemprompt_models::sessions::{
    ClientControl, SessionCursor, StartRemoteSessionRequest, WorkspaceSource,
};

use super::events::absorb;
use super::{Conversation, ConversationState, SendFault, SentMessage, TranscriptEntry};
use crate::client::chat::composer::Composer;
use crate::client::core::{FollowUpdate, Phase, StreamPhase, follow};

impl Conversation {
    pub(super) fn claim(&self) -> Option<Composer> {
        let mut claimed: Option<Composer> = None;
        self.inner.cell.update(|state| {
            if state.sending {
                return;
            }
            let composer = &state.composer;
            let fault = if composer.uploading() {
                Some(SendFault::AttachmentsUploading)
            } else if composer.unsent() {
                Some(SendFault::AttachmentsRefused)
            } else if state.context_id.is_some() && !composer.attachments.is_empty() {
                Some(SendFault::AttachmentsAfterStart)
            } else if composer.text.trim().is_empty() && composer.upload_ids().is_empty() {
                Some(SendFault::Empty)
            } else {
                None
            };
            state.send_fault = fault;
            if state.send_fault.is_none() {
                state.sending = true;
                state.phase = Phase::Waiting;
                if state.composer.message_id.is_none() {
                    state.composer.message_id = Some(MessageId::generate());
                }
                claimed = Some(state.composer.clone());
            }
        });
        claimed
    }

    pub(super) async fn deliver(
        &self,
        state: &ConversationState,
        composer: &Composer,
    ) -> Result<Option<ContextId>, PhoneError> {
        let phone = self.inner.context.phone();
        if let Some(context_id) = &state.context_id {
            return phone
                .control_session(
                    context_id,
                    ClientControl::Steer {
                        message_id: composer
                            .message_id
                            .clone()
                            .unwrap_or_else(MessageId::generate),
                        text: composer.text.clone(),
                        context: state.context.clone(),
                        activate: state.activate.clone(),
                        agent: state.agent.clone(),
                        resume_agent: state.resume_agent.clone(),
                    },
                )
                .await
                .map(|()| None);
        }
        let upload_ids = composer.upload_ids();
        let workspace = if upload_ids.is_empty() {
            WorkspaceSource::None
        } else {
            WorkspaceSource::UploadedBundle {
                upload_ids: upload_ids.iter().map(|id| id.as_str().to_owned()).collect(),
            }
        };
        phone
            .start_remote_session(&StartRemoteSessionRequest {
                model: state.model.clone(),
                effort: state.effort.clone(),
                approval: state.approval,
                message_id: composer
                    .message_id
                    .clone()
                    .unwrap_or_else(MessageId::generate),
                agent: state.agent.clone(),
                resume_agent: state.resume_agent.clone(),
                prompt: composer.text.clone(),
                workspace,
                context: state.context.clone(),
                activate: state.activate.clone(),
            })
            .await
            .map(|started| Some(started.context_id))
    }

    pub(super) async fn send(&self) {
        let Some(composer) = self.claim() else {
            return;
        };
        let state = self.state();
        let context = &self.inner.context;
        let outcome = self.deliver(&state, &composer).await;
        let now = context.now();
        match outcome {
            Ok(started) => {
                self.inner.cell.update(|state| {
                    state.sending = false;
                    state.transcript.push(TranscriptEntry::Sent {
                        index: state.sent.len(),
                    });
                    state.sent.push(SentMessage {
                        message_id: composer
                            .message_id
                            .clone()
                            .unwrap_or_else(MessageId::generate),
                        text: composer.text.clone(),
                        attachments: composer.uploaded(),
                        at: now,
                    });
                    state.composer = Composer::default();
                    state.context.clear();
                    if let Some(context_id) = &started {
                        state.context_id = Some(context_id.clone());
                    }
                    state.phase = Phase::Content;
                });
                match started {
                    Some(context_id) => self.follow(context_id, None),
                    None => self.refollow(),
                }
            },
            Err(error) => {
                let fault = context.fault(&error);
                self.inner.cell.update(|state| {
                    state.sending = false;
                    state.send_fault = Some(SendFault::Refused(fault));
                    state.phase = Phase::loaded(!state.events.is_empty() || !state.sent.is_empty());
                });
            },
        }
    }

    pub(super) async fn resend(&self) {
        let mut claimed: Option<Composer> = None;
        self.inner.cell.update(|state| {
            if state.sending {
                return;
            }
            let failed = matches!(state.send_fault, Some(SendFault::RunFailed { .. }));
            if let (true, Some(last)) = (failed, state.sent.last()) {
                claimed = Some(Composer {
                    text: last.text.clone(),
                    message_id: Some(last.message_id.clone()),
                    ..Composer::default()
                });
                state.sending = true;
                state.control_fault = None;
                state.phase = Phase::Waiting;
            }
        });
        let Some(composer) = claimed else {
            return;
        };
        let state = self.state();
        let context = &self.inner.context;
        let outcome = self.deliver(&state, &composer).await;
        let fault = outcome.as_ref().err().map(|error| context.fault(error));
        self.inner.cell.update(|state| {
            state.sending = false;
            if let Ok(Some(context_id)) = &outcome {
                state.context_id = Some(context_id.clone());
            }
            if fault.is_none() {
                state.send_fault = None;
            }
            state.control_fault.clone_from(&fault);
            state.phase = Phase::loaded(!state.events.is_empty() || !state.sent.is_empty());
        });
        match outcome {
            Ok(Some(context_id)) => self.follow(context_id, None),
            Ok(None) => self.refollow(),
            Err(_) => {},
        }
    }

    pub(super) fn refollow(&self) {
        let state = self.state();
        if let Some(context_id) = state.context_id {
            self.follow(context_id, state.cursor);
        }
    }

    pub(super) fn ensure_following(&self) {
        let state = self.state();
        let stopped = matches!(state.stream, StreamPhase::Idle | StreamPhase::Ended(_));
        if let (true, Some(context_id)) = (stopped, state.context_id) {
            self.follow(context_id, state.cursor);
        }
    }

    pub(super) fn follow(&self, context_id: ContextId, after: Option<SessionCursor>) {
        let cell = self.inner.cell.clone();
        let follower = follow(
            self.inner.context.clone(),
            context_id,
            after,
            move |update| {
                cell.update(|state| {
                    state.stream = StreamPhase::after(&update);
                    if let FollowUpdate::Event(event) = &update {
                        absorb(state, event);
                    }
                    if state.phase == Phase::Loading && state.stream != StreamPhase::Connecting {
                        state.phase = Phase::loaded(!state.events.is_empty());
                    }
                });
            },
        );
        *self.inner.follower.lock() = Some(follower);
    }
}
