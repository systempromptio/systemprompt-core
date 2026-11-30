//! The composer's submission: a prompt, its attachments and the delivery it
//! asks for. Classifying it and routing it stay in
//! `systemprompt_harness::client::screen::composer`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::run::{AttachmentInput, Delivery};

/// A prompt as the composer submits it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submission {
    pub text: String,
    pub attachments: Vec<AttachmentInput>,
    pub delivery: Delivery,
}

impl Submission {
    pub fn text(text: impl Into<String>, delivery: Delivery) -> Self {
        Self {
            text: text.into(),
            attachments: Vec::new(),
            delivery,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.attachments.is_empty()
    }
}
