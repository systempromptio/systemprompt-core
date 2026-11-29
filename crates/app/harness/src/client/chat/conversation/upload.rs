//! Attaching a file: checking it against the instance's limits, opening its
//! upload, sending its parts in order with the stored byte count reported
//! after each, and completing it into a blob. Detaching an attachment stops
//! its upload after the part in flight.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::atomic::Ordering;

use systemprompt_client::PhoneError;
use systemprompt_models::documents::client::OpenUploadRequest;
use systemprompt_models::documents::content_hash;

use super::{Conversation, SendFault};
use crate::client::chat::composer::{Attachment, AttachmentFile, AttachmentSpec, AttachmentState};

impl Conversation {
    pub(super) async fn attach(&self, file: AttachmentFile) {
        let spec = AttachmentSpec {
            name: file.name,
            mime: file.mime,
            size: u64::try_from(file.content.len()).unwrap_or(u64::MAX),
            sha256: content_hash(&file.content).as_str().to_owned(),
        };
        let started = self.state().context_id.is_some();
        let key = self.inner.attachments.fetch_add(1, Ordering::Relaxed);
        self.inner.cell.update(|state| {
            state.composer.attachments.push(Attachment {
                key,
                spec: spec.clone(),
                state: AttachmentState::Opening,
            });
            state.send_fault = started.then_some(SendFault::AttachmentsAfterStart);
        });
        let outcome = self.upload(key, &spec, &file.content).await;
        if let Some(outcome) = outcome {
            self.place(key, outcome);
        }
    }

    /// The upload's final state, or `None` once the attachment was removed.
    async fn upload(
        &self,
        key: u64,
        spec: &AttachmentSpec,
        content: &[u8],
    ) -> Option<AttachmentState> {
        let context = &self.inner.context;
        let phone = context.phone();
        let request = OpenUploadRequest {
            name: spec.name.clone(),
            mime: spec.mime.clone(),
            size: spec.size,
            sha256: spec.sha256.clone(),
        };
        let upload = match phone
            .open_attachment_upload(context.attachment_limits(), &request)
            .await
        {
            Ok(upload) => upload,
            Err(PhoneError::LimitRefused(limit)) => return Some(AttachmentState::Refused(limit)),
            Err(error) => return Some(AttachmentState::Failed(context.fault(&error))),
        };
        let upload_id = upload.upload_id.clone();
        let mut sent_bytes = 0;
        if !self.place(
            key,
            AttachmentState::Uploading {
                upload_id: upload_id.clone(),
                sent_bytes,
            },
        ) {
            return None;
        }
        for part in 1..=upload.part_count {
            let Some(range) = upload.part_range(part) else {
                break;
            };
            let bytes = usize::try_from(range.start)
                .ok()
                .zip(usize::try_from(range.end).ok())
                .and_then(|(start, end)| content.get(start..end))
                .unwrap_or_default();
            if let Err(error) = phone
                .put_attachment_part(&upload_id, part, bytes.to_vec())
                .await
            {
                return Some(AttachmentState::Failed(context.fault(&error)));
            }
            sent_bytes = range.end;
            if !self.place(
                key,
                AttachmentState::Uploading {
                    upload_id: upload_id.clone(),
                    sent_bytes,
                },
            ) {
                return None;
            }
        }
        Some(match phone.complete_attachment_upload(&upload_id).await {
            Ok(blob) => AttachmentState::Uploaded {
                upload_id,
                blob_ref: blob.blob_ref,
            },
            Err(error) => AttachmentState::Failed(context.fault(&error)),
        })
    }

    /// Sets the state of the attachment `key` names; false once it is gone.
    fn place(&self, key: u64, outcome: AttachmentState) -> bool {
        let mut present = false;
        self.inner.cell.update(|state| {
            if let Some(attachment) = state
                .composer
                .attachments
                .iter_mut()
                .find(|attachment| attachment.key == key)
            {
                attachment.state = outcome;
                present = true;
            }
        });
        present
    }
}
