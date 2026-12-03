//! What every relay route shares, built once per process by the member's
//! provide fn and handed to the route set as its state.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ops::Deref;
use std::sync::Arc;

use systemprompt_models::auth::TokenAuthority;
use systemprompt_relay::audit::{RelayAuditSink, TracingRelayAudit};
use systemprompt_relay::clock::{RelayClock, RelaySystemClock};
use systemprompt_relay::config::RelayLimitsError;
use systemprompt_relay::{RelayHub, RelayLimits, RelayStore};
use systemprompt_traits::BackgroundTasks;
use tokio::sync::Semaphore;

use crate::accounts::RelayAccounts;
use crate::auth::{DeviceCredentialVerifier, DeviceVerifier, MobileCredentialVerifier};
use crate::mobile::branding::Branding;

/// The shared parts behind [`RelayHttpState`].
#[derive(Debug)]
pub struct RelayShared {
    pub store: Arc<dyn RelayStore>,
    pub accounts: Arc<dyn RelayAccounts>,
    pub hub: Arc<RelayHub>,
    pub authority: Arc<dyn TokenAuthority>,
    pub device_verifiers: Vec<Arc<dyn DeviceVerifier>>,
    pub limits: RelayLimits,
    pub tasks: BackgroundTasks,
    pub audit: Arc<dyn RelayAuditSink>,
    pub clock: Arc<dyn RelayClock>,
    pub tunnels: Arc<Semaphore>,
    pub branding: Branding,
}

/// The relay routes' state: one hub per process.
#[derive(Debug, Clone)]
pub struct RelayHttpState(Arc<RelayShared>);

impl Deref for RelayHttpState {
    type Target = RelayShared;

    fn deref(&self) -> &RelayShared {
        &self.0
    }
}

impl RelayHttpState {
    #[must_use]
    pub fn builder(
        store: Arc<dyn RelayStore>,
        accounts: Arc<dyn RelayAccounts>,
        authority: Arc<dyn TokenAuthority>,
        tasks: BackgroundTasks,
    ) -> RelayHttpStateBuilder {
        RelayHttpStateBuilder {
            store,
            accounts,
            authority,
            tasks,
            limits: RelayLimits::default(),
            audit: Arc::new(TracingRelayAudit),
            clock: Arc::new(RelaySystemClock),
            extra_verifiers: Vec::new(),
            branding: Branding::default(),
        }
    }
}

/// Assembles a [`RelayHttpState`]; tests swap the clock, audit and limits.
#[derive(Debug)]
pub struct RelayHttpStateBuilder {
    store: Arc<dyn RelayStore>,
    accounts: Arc<dyn RelayAccounts>,
    authority: Arc<dyn TokenAuthority>,
    tasks: BackgroundTasks,
    limits: RelayLimits,
    audit: Arc<dyn RelayAuditSink>,
    clock: Arc<dyn RelayClock>,
    extra_verifiers: Vec<Arc<dyn DeviceVerifier>>,
    branding: Branding,
}

impl RelayHttpStateBuilder {
    #[must_use]
    pub const fn limits(mut self, limits: RelayLimits) -> Self {
        self.limits = limits;
        self
    }

    #[must_use]
    pub fn audit(mut self, audit: Arc<dyn RelayAuditSink>) -> Self {
        self.audit = audit;
        self
    }

    #[must_use]
    pub fn clock(mut self, clock: Arc<dyn RelayClock>) -> Self {
        self.clock = clock;
        self
    }

    #[must_use]
    pub fn branding(mut self, branding: Branding) -> Self {
        self.branding = branding;
        self
    }

    #[must_use]
    pub fn device_verifier(mut self, verifier: Arc<dyn DeviceVerifier>) -> Self {
        self.extra_verifiers.push(verifier);
        self
    }

    pub fn build(self) -> Result<RelayHttpState, RelayLimitsError> {
        self.limits.validate()?;
        let mut device_verifiers: Vec<Arc<dyn DeviceVerifier>> = vec![
            Arc::new(DeviceCredentialVerifier::new(Arc::clone(&self.store))),
            Arc::new(MobileCredentialVerifier::new(Arc::clone(&self.store))),
        ];
        device_verifiers.extend(self.extra_verifiers);
        Ok(RelayHttpState(Arc::new(RelayShared {
            hub: Arc::new(RelayHub::new(self.limits.ring, self.limits.outbound_queue)),
            tunnels: Arc::new(Semaphore::new(self.limits.max_tunnels)),
            store: self.store,
            accounts: self.accounts,
            authority: self.authority,
            device_verifiers,
            limits: self.limits,
            tasks: self.tasks,
            audit: self.audit,
            clock: self.clock,
            branding: self.branding,
        })))
    }
}
