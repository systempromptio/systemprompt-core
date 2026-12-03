//! [`RunHooks`]: a member's reaction before and after its origin's runs.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_extension::Factory;
use systemprompt_identifiers::AgentRunId;

use crate::layout::RunLayout;
use crate::repository::AgentRunRow;
use crate::request::RunRequest;

/// What `before_run` sees: the claimed run, before any credential exists.
#[derive(Debug, Clone)]
pub struct BeforeRun {
    pub run_id: AgentRunId,
    pub origin: String,
    pub row: AgentRunRow,
    pub request: RunRequest,
    pub layout: RunLayout,
}

/// What `after_run` sees: the finished row and the workspace the run used.
#[derive(Debug, Clone)]
pub struct AfterRun {
    pub run_id: AgentRunId,
    pub origin: String,
    pub row: AgentRunRow,
    pub layout: RunLayout,
    pub workspace: PathBuf,
}

#[derive(Debug, thiserror::Error)]
#[error("run hook failed: {source}")]
pub struct RunHookError {
    #[source]
    source: Box<dyn std::error::Error + Send + Sync>,
}

impl RunHookError {
    pub fn new(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
        Self {
            source: source.into(),
        }
    }
}

/// A member's reaction to its origin's runs.
///
/// Held as `Arc<dyn RunHooks>`
/// because each origin picks its own at runtime; `#[async_trait]` keeps it
/// `dyn`-compatible. `before_run` may return a workspace under the run
/// directory for the host to run in; an error, a panic or a timeout fails
/// the run before any credential is issued. An `after_run` failure is
/// logged and never changes the row.
#[async_trait]
pub trait RunHooks: Send + Sync + 'static {
    async fn before_run(&self, _run: &BeforeRun) -> Result<Option<PathBuf>, RunHookError> {
        Ok(None)
    }

    async fn after_run(&self, _run: &AfterRun) -> Result<(), RunHookError> {
        Ok(())
    }
}

pub type SharedRunHooks = Arc<dyn RunHooks>;
pub(super) type HooksFactory = Box<dyn Factory<SharedRunHooks>>;
