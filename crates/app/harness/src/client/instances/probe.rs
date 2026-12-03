//! The prober over the instance's discovery document: the sign-in's own
//! discovery, judged against this build's version floor.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use systemprompt_models::bridge::instance::WindowStatus;
use systemprompt_models::devices::DevicePlatform;

use super::add::{AddressProbe, AddressProber, ProbedFacts};
use super::address::InstanceUrl;
use super::status::VersionGap;
use crate::client::sign_in::{AppIdentity, SignInFault, discover_facts};

/// Probes an address through the instance's discovery document.
#[derive(Debug, Clone)]
pub struct DiscoveryProber {
    app: AppIdentity,
}

impl DiscoveryProber {
    #[must_use]
    pub const fn new(app: AppIdentity) -> Self {
        Self { app }
    }
}

#[async_trait]
impl AddressProber for DiscoveryProber {
    async fn probe(&self, url: &InstanceUrl) -> AddressProbe {
        let harness = !matches!(
            self.app.platform,
            DevicePlatform::Android | DevicePlatform::Ios
        );
        let facts = match discover_facts(url.as_str(), harness).await {
            Ok(facts) => facts,
            Err(fault) => return refusal(&fault),
        };
        let running = self.app.version.clone();
        if facts.floors.status(self.app.platform, &running.to_string()) == WindowStatus::Below {
            let floor = facts
                .floors
                .floor(self.app.platform)
                .cloned()
                .unwrap_or_else(|| running.clone());
            return AddressProbe::BelowFloor(Box::new(VersionGap { floor, running }));
        }
        let label = facts
            .display_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map_or_else(|| url.host(), str::to_owned);
        AddressProbe::Instance(ProbedFacts {
            url: url.clone(),
            host: url.host(),
            label,
            sign_in_hint: facts.sign_in_hint,
        })
    }
}

const fn refusal(fault: &SignInFault) -> AddressProbe {
    match fault {
        SignInFault::NotAnInstance | SignInFault::Incompatible | SignInFault::UnusableAddress => {
            AddressProbe::Incompatible
        },
        SignInFault::HarnessHostWithheld | SignInFault::HarnessNotEnabledForUser => {
            AddressProbe::HarnessHostWithheld
        },
        _ => AddressProbe::Unreachable,
    }
}
