//! [`RunOriginDecl`]: one run origin as a member declares it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use systemprompt_identifiers::AgentRunId;

pub const DEFAULT_RUN_CONCURRENCY: usize = 2;
pub const DEFAULT_HOOK_TIMEOUT: Duration = Duration::from_secs(120);

/// One declared run origin.
///
/// It names its `origin_kind`, how many of its runs execute
/// at once on a node, the credential name prefix (`<credential_name>-<run
/// id>`), the purpose bound to the run's key (`<purpose>:<run id>`, the tag its
/// spend is attributed to) and how long each hook may take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOriginDecl {
    pub name: String,
    pub max_concurrent: usize,
    pub credential_name: String,
    pub purpose: Option<String>,
    pub hook_timeout: Duration,
}

impl RunOriginDecl {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            credential_name: format!("{name}-run"),
            name,
            max_concurrent: DEFAULT_RUN_CONCURRENCY,
            purpose: None,
            hook_timeout: DEFAULT_HOOK_TIMEOUT,
        }
    }

    #[must_use]
    pub const fn max_concurrent(mut self, max_concurrent: usize) -> Self {
        self.max_concurrent = max_concurrent;
        self
    }

    #[must_use]
    pub fn credential_name(mut self, credential_name: impl Into<String>) -> Self {
        self.credential_name = credential_name.into();
        self
    }

    #[must_use]
    pub fn purpose(mut self, purpose: impl Into<String>) -> Self {
        self.purpose = Some(purpose.into());
        self
    }

    #[must_use]
    pub const fn hook_timeout(mut self, hook_timeout: Duration) -> Self {
        self.hook_timeout = hook_timeout;
        self
    }

    #[must_use]
    pub fn credential_name_for(&self, run_id: &AgentRunId) -> String {
        format!("{}-{run_id}", self.credential_name)
    }

    #[must_use]
    pub fn purpose_for(&self, run_id: &AgentRunId) -> Option<String> {
        self.purpose
            .as_ref()
            .map(|purpose| format!("{purpose}:{run_id}"))
    }
}
