//! The artifact tools as an engine extension: [`extension`] contributes
//! `artifact_create` and `artifact_update` over the sink a composition hands
//! it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::extension_id;

use crate::run::extension::{EngineExtension, ExtensionMetadata, ExtensionTool};
use crate::tools::artifact::{ArtifactCreateTool, ArtifactSink, ArtifactUpdateTool};
use crate::tools::names;

pub fn extension(sink: Arc<dyn ArtifactSink>) -> Arc<dyn EngineExtension> {
    Arc::new(ArtifactExtension { sink })
}

struct ArtifactExtension {
    sink: Arc<dyn ArtifactSink>,
}

impl EngineExtension for ArtifactExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(extension_id!("artifacts"), "Artifacts").mark_required()
    }

    fn tools(&self) -> Vec<ExtensionTool> {
        let create = ArtifactCreateTool::new(Arc::clone(&self.sink));
        let update = ArtifactUpdateTool::new(Arc::clone(&self.sink));
        vec![
            ExtensionTool::gated(Arc::new(create), names::ARTIFACT_CREATE),
            ExtensionTool::gated(Arc::new(update), names::ARTIFACT_UPDATE),
        ]
    }
}
