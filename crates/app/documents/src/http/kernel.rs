//! The `documents` member's kernel-facing work.
//!
//! [`DocumentsKernelService`] implements
//! [`DocumentsKernel`]: the member provides it sealed and the API calls it
//! with the kernel's own resolution. It registers the document folders as
//! access-control entities at boot and renders the `endpoints.documents`
//! discovery block ([`DocumentsDiscovery`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_extension::prelude::Resolved;
use systemprompt_extension::router::{DocumentsKernel, FilesSurfaceError};

use crate::discovery::DocumentsDiscovery;

/// The `documents` member's [`DocumentsKernel`].
#[derive(Debug, Clone, Copy, Default)]
pub struct DocumentsKernelService;

#[async_trait::async_trait]
impl DocumentsKernel for DocumentsKernelService {
    async fn reconcile_folder_entities(
        &self,
        kernel: &Resolved<'_>,
    ) -> Result<u64, FilesSurfaceError> {
        let access = Arc::clone(
            &crate::resolved_handles(kernel)
                .map_err(|_unbound| FilesSurfaceError::Unbound)?
                .access,
        );
        access
            .reconcile_folder_entities()
            .await
            .map_err(|source| FilesSurfaceError::Reconcile(Box::new(source)))
    }

    async fn verify_search_config(&self, kernel: &Resolved<'_>) -> Result<(), FilesSurfaceError> {
        let handles =
            crate::resolved_handles(kernel).map_err(|_unbound| FilesSurfaceError::Unbound)?;
        let Some(service) = handles.service.as_ref() else {
            return Ok(());
        };
        service
            .verify_search_config()
            .await
            .map_err(|source| FilesSurfaceError::SearchConfig(Box::new(source)))
    }

    // JSON: the block is merged verbatim into the discovery document, whose
    // wire shape this member owns.
    fn discovery(
        &self,
        kernel: &Resolved<'_>,
        base: &str,
    ) -> Result<serde_json::Value, FilesSurfaceError> {
        serde_json::to_value(DocumentsDiscovery::of_resolved(kernel, base))
            .map_err(FilesSurfaceError::Discovery)
    }
}
