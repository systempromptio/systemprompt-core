//! [`KnowledgeHttpExtension`] (`knowledge-http`): the knowledge route sets.
//!
//! It contributes the user and admin route sets of [`crate::http`] (with
//! `server`, the public signed-link route set too, through `job::contribute`)
//! and `requires` the backend they call (`Arc<dyn KnowledgeBackend>`), which
//! the knowledge member's slot build provides.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::*;

use crate::backend::DynKnowledgeBackend;
use crate::http::{admin_routes, user_routes};

pub const KNOWLEDGE_HTTP_EXTENSION: &str = "knowledge-http";

/// The member that contributes the knowledge route sets.
#[derive(Debug, Clone, Copy, Default)]
pub struct KnowledgeHttpExtension;

impl Extension for KnowledgeHttpExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: KNOWLEDGE_HTTP_EXTENSION,
            name: "Knowledge HTTP",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        c.requires::<DynKnowledgeBackend>()
            .routes(user_routes())
            .routes(admin_routes());
        #[cfg(feature = "server")]
        crate::job::contribute(c);
        Ok(())
    }
}
