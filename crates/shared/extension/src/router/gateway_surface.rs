//! The gateway contracts the API composes without naming the gateway
//! capability.
//!
//! The `gateway-http` member contributes its routes as route sets and
//! provides a [`GatewayKeyPurposes`]: the caller purpose a presented API key
//! binds, which the kernel's gateway role gate reads (only from the member
//! that holds the gateway root prefix) to refuse a remote role's key outside
//! its own routes. [`GatewaySurfaceError`] is what building the gateway's
//! route state refuses with.
//!
//! The `gateway` member provides, sealed, the one [`GatewayOperations`] of
//! the process: the access-log layer the API wraps the whole gateway surface
//! in (outside every limiter, so a refused request is still recorded), the
//! settlement of accounting receipts a previous process left unsettled, and
//! the in-process model client the brain's capture consumer extracts through.
//! Its presence is the API's one test of whether the gateway is composed: a
//! node without it builds no gateway route and runs no gateway boot step, and
//! a brain that needs it refuses to start. Kernel code calls it with the
//! kernel's own resolution, the same authority the gateway's boot work read
//! before it moved behind this contract.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Router;
use systemprompt_identifiers::UserId;
use systemprompt_traits::BoxedSource;

use crate::brain::BrainModelClient;
use crate::{MissingDependency, Resolved};

/// The caller purpose a presented API key binds, and the account it belongs to:
/// `Ok(None)` when the key does not verify, or binds no purpose.
///
/// The holder of the gateway root prefix provides it; the kernel's gateway
/// role gate and restricted-role gate read it from that member only. Held as
/// `Arc<dyn GatewayKeyPurposes>` in the kernel state, hence `#[async_trait]`.
#[async_trait::async_trait]
pub trait GatewayKeyPurposes: Send + Sync + std::fmt::Debug {
    async fn purpose_of(&self, presented: &str) -> Result<Option<String>, BoxedSource>;

    async fn account_of(&self, presented: &str) -> Result<Option<UserId>, BoxedSource>;
}

pub type DynGatewayKeyPurposes = Arc<dyn GatewayKeyPurposes>;

#[derive(Debug, thiserror::Error)]
pub enum GatewaySurfaceError {
    #[error(transparent)]
    Resolve(#[from] MissingDependency),
    #[error("the gateway journal does not open")]
    Journal(#[source] BoxedSource),
}

/// The `gateway` member's kernel-facing work: the access-log layer, the
/// accounting recovery boot step and the brain's model client.
///
/// Held as `Arc<dyn GatewayOperations>` in the kernel state, hence
/// `#[async_trait]`.
#[async_trait::async_trait]
pub trait GatewayOperations: Send + Sync + std::fmt::Debug {
    fn access_log(
        &self,
        kernel: &Resolved<'_>,
        router: Router,
    ) -> Result<Router, GatewayOperationsError>;

    async fn recover_accounting(
        &self,
        kernel: &Resolved<'_>,
        built: &crate::BuiltState,
    ) -> Result<usize, GatewayOperationsError>;

    async fn brain_model_client(
        &self,
        kernel: &Resolved<'_>,
    ) -> Result<Arc<dyn BrainModelClient>, GatewayOperationsError>;
}

pub type DynGatewayOperations = Arc<dyn GatewayOperations>;

#[derive(Debug, thiserror::Error)]
pub enum GatewayOperationsError {
    #[error(transparent)]
    Resolve(#[from] MissingDependency),
    #[error(transparent)]
    Surface(#[from] GatewaySurfaceError),
    #[error("the gateway is disabled in the services configuration")]
    Disabled,
    #[error("the gateway {operation} failed")]
    Failed {
        operation: &'static str,
        #[source]
        source: BoxedSource,
    },
}
