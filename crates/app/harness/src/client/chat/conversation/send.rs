//! Composing and sending: attaching a file, claiming the composer, delivering
//! a message (starting the session or steering it) and following its stream.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.


use systemprompt_client::PhoneError;
use systemprompt_identifiers::ContextId;
use systemprompt_models::documents::client::OpenUploadRequest;
use systemprompt_models::sessions::{ClientControl, StartRemoteSessionRequest, WorkspaceSource};

use super::events::absorb;
use super::{Conversation, ConversationState, SendFault, SentMessage};
use crate::client::chat::composer::{Attachment, AttachmentSpec, AttachmentState, Composer};
use crate::client::core::{Phase, StreamPhase, follow};

impl Conversation {
    pub(super) async fn attach(&self, spec: AttachmentSpec) {
        let started = self.state().context_id.is_some();
        let index = {
            let mut index = 0;
            self.inner.cell.update(|state| {
                index = state.composer.attachments.len();
                state.composer.attachments.push(Attachment {
                    spec: spec.clone(),
                    state: AttachmentState::Opening,
                });
                state.send_fault = started.then_some(SendFault::AttachmentsAfterStart);
            });
            index
        };
        let context = &self.inner.context;
        let request = OpenUploadRequest {
            name: spec.name,
            mime: spec.mime,
            size: spec.size,
            sha256: spec.sha256,
        };
        let opened = context
            .phone()
            .open_attachment_upload(context.attachment_limits(), &request)
            .await;
        let outcome = match opened {
            Ok(upload) => AttachmentState::Opened {
                upload_id: upload.upload_id,
            },
            Err(PhoneError::LimitRefused(limit)) => AttachmentState::Refused(limit),
            Err(error) => AttachmentState::Failed(context.fault(&error)),
        };
        self.inner.cell.update(|state| {
            if let Some(attachment) = state.composer.attachments.get_mut(index) {
                attachment.state = outcome;
            }
        });
    }

    pub(super) fn claim(&self) -> Option<Composer> {
        let mut claimed: Option<Composer> = None;
        self.inner.cell.update(|state| {
            if state.sending {
                return;
            }
            let composer = &state.composer;
            let fault = if composer.opening() {
                Some(SendFault::AttachmentsOpening)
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
                        text: composer.text.clone(),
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
                agent: state.agent.clone(),
                prompt: composer.text.clone(),
                workspace,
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
                    state.sent.push(SentMessage {
                        text: composer.text.clone(),
                        attachments: composer
                            .attachments
                            .iter()
                            .map(|attachment| attachment.spec.clone())
                            .collect(),
                        at: now,
                    });
                    state.composer = Composer::default();
                    if let Some(context_id) = &started {
                        state.context_id = Some(context_id.clone());
                    }
                    state.phase = Phase::Content;
                });
                if let Some(context_id) = started {
                    self.follow(context_id);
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

    pub(super) fn follow(&self, context_id: ContextId) {
        let cell = self.inner.cell.clone();
        let follower = follow(
            self.inner.context.clone(),
            context_id,
            None,
            move |update| {
                cell.update(|state| {
                    state.stream = StreamPhase::after(&update);
                    if let crate::client::core::FollowUpdate::Event(event) = &update {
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
