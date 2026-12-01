//! The `work` extension: what each chat session is working on in the
//! working pane.
//!
//! [`WorkBindings`] holds one [`WorkContext`] per engine session; the shell
//! sets it with `crate::client::session::bind_work` when the person opens or
//! closes a subject beside the chat. `provide` shares the bindings through
//! `ctx.handles`, where the Drive's tools find them; the engine half tells the
//! agent what the session is bound to in a "Working on" prompt section. The
//! extension is required: it adds no tools and reaches no instance.
//!
//! [`WorkContext`]: systemprompt_models::work::WorkContext
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod bindings;
mod engine;
mod render;

use std::sync::Arc;

use crate::extension::{
    EngineExtension, ExtensionId, ExtensionMetadata, SpContext, SpExtension, extension_id,
};

pub use bindings::WorkBindings;
pub use engine::WorkEngine;
pub use render::{HEADING, work_section, work_text};

/// The working pane's session bindings as an instance-side extension.
#[derive(Debug, Default)]
pub struct WorkExtension {
    bindings: WorkBindings,
}

impl WorkExtension {
    pub const ID: ExtensionId = extension_id!("work");

    pub const fn bindings(&self) -> &WorkBindings {
        &self.bindings
    }

    pub(crate) const fn describe() -> ExtensionMetadata {
        ExtensionMetadata::new(Self::ID, "Work").mark_required()
    }
}

impl SpExtension for WorkExtension {
    fn metadata(&self) -> ExtensionMetadata {
        Self::describe()
    }

    fn provide(&self, ctx: &SpContext) {
        ctx.handles.insert(Arc::new(self.bindings.clone()));
    }

    fn engine(&self, _ctx: &SpContext) -> Option<Arc<dyn EngineExtension>> {
        Some(Arc::new(WorkEngine::new(self.bindings.clone())))
    }
}
