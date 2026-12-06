//! The HTTP pieces of the document store shared by every route set that
//! serves it.
//!
//! They are the one mapping of document failures onto the error envelope
//! ([`error`]), the conditional and ranged request headers ([`headers`]),
//! the request body ceiling a document route admits, the
//! [`DocumentsHttpSettings`] the member provides open for the link route, the
//! internal link route ([`internal_links`], the member's route set at
//! `/api/v1/internal/links`) and the [`kernel::DocumentsKernelService`] the
//! `documents` member provides for the API.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(feature = "collab")]
mod collab_error;
pub mod error;
pub mod headers;
pub mod internal_links;
pub mod kernel;

use std::sync::Arc;

use systemprompt_files::documents::DocumentService;
use systemprompt_manifest::Config;

/// The external URL the internal link route signs links under, copied out of
/// the configuration by the member's provide fn.
#[derive(Debug, Clone)]
pub struct DocumentsHttpSettings {
    pub(crate) api_external_url: Arc<str>,
}

impl DocumentsHttpSettings {
    #[must_use]
    pub fn of(config: &Config) -> Self {
        Self {
            api_external_url: Arc::from(config.api_external_url.as_str()),
        }
    }
}

const BODY_SLACK_BYTES: u64 = 64 * 1024;

#[must_use]
pub fn body_limit(service: &DocumentService) -> usize {
    let limit = service
        .config()
        .max_upload_bytes
        .saturating_add(BODY_SLACK_BYTES);
    usize::try_from(limit).unwrap_or(usize::MAX)
}
