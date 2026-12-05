//! The consumer catalogue the managed consumer routes read from the host.
//!
//! [`ConsumerCatalog`] is the skills a consumer's bridge manifest grants,
//! which the resource authorization matches the requested publication
//! against. The `gateway-http` member builds it over the bridge catalogue and
//! provides it on the sealed `consumer-catalog` row conferred on
//! `marketplace-http`, whose consumer route sets wait on that row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::UserId;
use systemprompt_models::bridge::manifest::SkillEntry;
use systemprompt_traits::BoxedSource;

/// The skills a consumer's bridge manifest grants.
///
/// Injected as `dyn ConsumerCatalog` into the route state, hence
/// `#[async_trait]`.
#[async_trait::async_trait]
pub trait ConsumerCatalog: Send + Sync {
    async fn granted_skills(&self, consumer: &UserId) -> Result<Vec<SkillEntry>, BoxedSource>;
}

pub type DynConsumerCatalog = Arc<dyn ConsumerCatalog>;

impl std::fmt::Debug for dyn ConsumerCatalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ConsumerCatalog")
    }
}
