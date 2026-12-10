//! The runner's host configuration and the run credential request.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_identifiers::{AgentRunId, UserId};

use super::{CREDENTIAL_GRACE, GOVERN_PATH, RUNS_DIR, TRACK_PATH};
use crate::contract::RunOriginDecl;
use crate::credentials::{IssueRunCredentials, RunCredentialLimits};
use crate::governance::HookBases;
use crate::layout::RunLayout;
use crate::request::RunRequest;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRunnerConfig {
    pub gateway_base_url: String,
    pub hooks: HookBases,
    pub issuer: String,
    pub runs_root: PathBuf,
}

impl AgentRunnerConfig {
    #[must_use]
    pub fn new(api_internal_url: &str, issuer: &str, data_root: &Path) -> Self {
        let base = api_internal_url.trim_end_matches('/');
        Self {
            gateway_base_url: base.to_owned(),
            hooks: HookBases {
                govern_url: format!("{base}{GOVERN_PATH}"),
                track_url: format!("{base}{TRACK_PATH}"),
            },
            issuer: issuer.to_owned(),
            runs_root: Self::runs_root(data_root),
        }
    }

    #[must_use]
    pub fn runs_root(data_root: &Path) -> PathBuf {
        data_root.join(RUNS_DIR)
    }

    #[must_use]
    pub fn layout(&self, run_id: &AgentRunId) -> RunLayout {
        RunLayout::new(self.runs_root.join(run_id.as_str()))
    }
}

#[must_use]
pub fn credential_request(
    origin: &RunOriginDecl,
    user_id: &UserId,
    run_id: &AgentRunId,
    request: &RunRequest,
) -> IssueRunCredentials {
    IssueRunCredentials {
        user_id: user_id.clone(),
        name: origin.credential_name_for(run_id),
        ttl: request.wall_clock + CREDENTIAL_GRACE,
        scopes: request.traffic_binding().into_iter().collect(),
        plugin_id: request.plugin_id.clone(),
        limits: RunCredentialLimits {
            max_budget_usd: request.max_budget_usd,
            max_requests: None,
        },
        purpose: origin.purpose_for(run_id),
    }
}
