//! The todo tool as an engine extension: [`extension`] contributes
//! `crate::tools::todo::TodoTool` over the sink a composition hands it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::extension_id;

use crate::prompt::deferred::CORE_GROUP;
use crate::run::extension::{EngineExtension, ExtensionMetadata, ExtensionTool};
use crate::tools::names;
use crate::tools::todo::{TodoSink, TodoTool};

pub fn extension(sink: Arc<dyn TodoSink>) -> Arc<dyn EngineExtension> {
    Arc::new(TodoExtension { sink })
}

struct TodoExtension {
    sink: Arc<dyn TodoSink>,
}

impl EngineExtension for TodoExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(extension_id!("todo"), "Todo list").mark_required()
    }

    fn tools(&self) -> Vec<ExtensionTool> {
        let tool = TodoTool::new(Arc::clone(&self.sink));
        vec![ExtensionTool::gated(Arc::new(tool), names::TODO).in_group(CORE_GROUP)]
    }
}
