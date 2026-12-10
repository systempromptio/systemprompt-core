//! The session tools extension: the engine's todo, artifact, question and
//! plan tools as one required member.
//!
//! Todos and artifacts are kept in the engine's session store (the [`Store`]
//! the composition root seeds).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_engine::run::{self, StoreArtifacts, StoreTodos};
use systemprompt_engine::store::Store;

use crate::contract::{DeviceContributions, EngineExtensionsSlot, SpExtension};
use crate::extension::{ExtensionId, ExtensionMetadata, extension_id};

/// The session tools extension, id `session-tools`, required.
#[derive(Debug, Clone, Copy, Default)]
pub struct SessionToolsExtension;

impl SessionToolsExtension {
    pub const ID: ExtensionId = extension_id!("session-tools");
}

impl SpExtension for SessionToolsExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(Self::ID, "Session tools").mark_required()
    }

    fn contribute(&self, c: &mut DeviceContributions<'_>) {
        c.requires::<Store>();
        c.slot::<EngineExtensionsSlot>()
            .add_with(|r| {
                let store = r.get::<Store>()?;
                Ok(run::todo::extension(Arc::new(StoreTodos::new(store))))
            })
            .add_with(|r| {
                let store = r.get::<Store>()?;
                Ok(run::artifact::extension(Arc::new(StoreArtifacts::new(
                    store,
                ))))
            })
            .add(run::question::extension())
            .add(run::plan::extension());
    }
}
