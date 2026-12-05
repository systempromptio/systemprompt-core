//! The device-credential consumer route sets the bridge reports installation
//! evidence through.
//!
//! Only the routes a bridge calls are served: device enrollment
//! ([`consumer_device_routes`], at `/api/v1/consumer-devices`), and the host
//! installation plan (bundle), installation receipts and session bindings
//! ([`consumer_routes`], at `/api/v1/consumer`). Every request authenticates
//! with an enrolled device's `sp_device_` credential; the consumer identity is
//! derived from it, never accepted from JSON. Administration of managed
//! resources happens in-process through the marketplace repository, not over
//! HTTP.
//!
//! Both sets are handler-verified by the managed device credential in the
//! managed role group, under the 1 MiB body limit and the shared consumer
//! evidence rate scope, so the four routes spend one per-client budget across
//! the two bases. They select the kernel's consumer origin guard, innermost,
//! and the managed consumer response contract ([`contract::normalize`]),
//! outermost, so a refusal from any layer between them is normalised too.
//! They are mounted only by a server built with the `bridge` feature, and
//! only while the consumer catalogue `gateway-http` provides is conferred on
//! `marketplace-http`.
//!
//! The route state ([`ManagedConsumerState`]) holds the managed repository
//! and the services view the `managed_resources` member and the kernel
//! provide, and the conferred consumer catalogue.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod consumer;
pub mod contract;

pub use consumer::{consumer_device_routes, consumer_routes};

use std::sync::Arc;

use systemprompt_extension::router::DynConsumerCatalog;
use systemprompt_extension::{FromState, MissingDependency, Resolved};
use systemprompt_manifest::services::ServicesView;
use systemprompt_marketplace::managed::ManagedRepository;

/// Router-scoped state of the managed consumer routes.
#[derive(Clone)]
pub struct ManagedConsumerState {
    pub(crate) repository: Arc<ManagedRepository>,
    pub(crate) services: ServicesView,
    pub(crate) catalog: DynConsumerCatalog,
}

impl std::fmt::Debug for ManagedConsumerState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ManagedConsumerState")
            .finish_non_exhaustive()
    }
}

impl FromState for ManagedConsumerState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            repository: r.get()?,
            services: r.get()?,
            catalog: r.get()?,
        })
    }
}
