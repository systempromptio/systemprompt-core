//! A live-page request that does not succeed: its key and its words.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::borrow::Cow;

use systemprompt_identifiers::DocumentRevisionId;
use systemprompt_models::documents::live_pages::{LivePageCode, LivePageRefusalBody};

/// A refused live-page request.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}: {message}", code.as_str())]
pub struct LivePageRefusal {
    pub code: LivePageCode,
    pub message: Cow<'static, str>,
    pub live: Option<DocumentRevisionId>,
}

impl LivePageRefusal {
    #[must_use]
    pub const fn new(code: LivePageCode, message: &'static str) -> Self {
        Self {
            code,
            message: Cow::Borrowed(message),
            live: None,
        }
    }

    #[must_use]
    pub const fn told(code: LivePageCode, message: String) -> Self {
        Self {
            code,
            message: Cow::Owned(message),
            live: None,
        }
    }

    #[must_use]
    pub const fn conflict(live: DocumentRevisionId) -> Self {
        Self {
            code: LivePageCode::Conflict,
            message: Cow::Borrowed("a newer version of this page was published first"),
            live: Some(live),
        }
    }

    #[must_use]
    pub fn internal(error: &dyn std::error::Error) -> Self {
        tracing::error!(%error, "a live-page query failed");
        Self::new(LivePageCode::Internal, "the page's state could not be read")
    }

    #[must_use]
    pub fn body(&self) -> LivePageRefusalBody {
        LivePageRefusalBody {
            error: self.message.to_string(),
            error_key: self.code,
            live: self.live.clone(),
        }
    }
}
