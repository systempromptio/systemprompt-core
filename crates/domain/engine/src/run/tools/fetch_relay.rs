//! The fetch tool's relay as the engine wires it: whatever endpoint the
//! Governor names for the session, asked afresh on every call, so a token it
//! renewed is the one presented.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;

use crate::llm::Endpoint;
use crate::run::governor::Governor;
use crate::tools::{FetchRelay, ToolError};

pub(crate) struct GovernorFetchRelay {
    governor: Arc<dyn Governor>,
}

impl GovernorFetchRelay {
    pub(crate) fn new(governor: Arc<dyn Governor>) -> Self {
        Self { governor }
    }
}

#[async_trait]
impl FetchRelay for GovernorFetchRelay {
    async fn endpoint(&self) -> Result<Option<Endpoint>, ToolError> {
        self.governor
            .fetch_relay()
            .await
            .map_err(|error| ToolError::caused("the instance could not be asked to fetch", error))
    }
}
