//! Device-authenticated consumer evidence: credentials, installation plans,
//! receipts and session bindings.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod device_credentials;
mod plan;
mod receipts;
mod repository;
mod sessions;

pub use device_credentials::ConsumerDeviceCredentials;
pub use receipts::verify_readback;
pub use sessions::ConsumerSessionBinding;

use systemprompt_models::bridge::host::{HostCatalog, SkillLayout};
use systemprompt_models::feedback::EvaluatorClient;

use crate::managed::{ManagedError, Result};

#[must_use]
pub fn host_key(host: &EvaluatorClient) -> &str {
    host.as_str()
}

/// The host an installation plan is built for, with the catalog that
/// declares its skill layout.
#[derive(Debug, Clone)]
pub struct PlanHost<'a> {
    pub client: EvaluatorClient,
    pub catalog: &'a HostCatalog,
}

pub(super) fn skill_layout(host: &EvaluatorClient, hosts: &HostCatalog) -> Result<SkillLayout> {
    host.skill_layout(hosts).ok_or(ManagedError::Invalid {
        reason: "The host is not in this instance's host catalog",
    })
}
