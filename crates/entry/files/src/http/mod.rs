//! The document store's HTTP handlers.
//!
//! They are contributed as the [`documents::documents_routes`] route set at
//! `/api/v1/documents`, the [`live_pages::live_pages_routes`] route set at
//! `/api/v1/documents/live-pages`, the [`uploads::uploads_routes`] route set
//! at `/api/v1/uploads`, the [`issues::issues_routes`] route set at
//! `/api/v1/issues`, the [`documents::public_link::public_link_routes`]
//! route set at `/s`, the [`documents::folders_routes`] route set at
//! `/api/v1/document-folders`, and the [`drive::drive_routes`] gateway route
//! declaration of the bridge Drive feed under the member's own gateway
//! prefixes (`/v1/bridge/drive/*`).
//!
//! Their state reads the `files-http` route-scoped resolution: the open
//! document store cell, the
//! [`DocumentLinkTokens`](systemprompt_documents::tokens::DocumentLinkTokens)
//! and `DynDriveTokens` views and the live-page surface conferred on
//! `files-http`, and the member's own [`FilesHttpRepositories`]. The member
//! also provides, sealed, the [`host::FilesHttpHost`]: the user provider and
//! client-address resolver the route sets read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod documents;
pub mod drive;
mod error;
pub mod host;
pub mod issues;
pub mod live_pages;
pub mod uploads;
mod user_content;

use std::sync::Arc;

use systemprompt_documents::live_pages::LivePageRepository;
use systemprompt_extension::{MissingDependency, Resolved};
use systemprompt_files::documents::{DocumentsHandles, DocumentsHandlesSlot, bound};
use systemprompt_manifest::Config;
use systemprompt_users::UserRepository;

/// The repositories the files routes read, built once in the member's
/// provide.
#[derive(Debug)]
pub struct FilesHttpRepositories {
    pub users: Arc<UserRepository>,
    pub live_pages: Arc<LivePageRepository>,
}

/// The configuration facts the files routes read, copied out of the
/// application configuration by the member's provide.
#[derive(Debug, Clone)]
pub struct FilesHttpSettings {
    pub api_external_url: Arc<str>,
}

impl FilesHttpSettings {
    #[must_use]
    pub fn of(config: &Config) -> Self {
        Self {
            api_external_url: Arc::from(config.api_external_url.as_str()),
        }
    }
}

pub(crate) fn handles_of(r: &Resolved<'_>) -> Result<Arc<DocumentsHandles>, MissingDependency> {
    let slot = r.get::<DocumentsHandlesSlot>()?;
    bound(&slot)
        .map(Arc::clone)
        .map_err(|_unbound| MissingDependency::of::<DocumentsHandlesSlot>())
}
