//! Which product a release feed serves, and where its release spec comes
//! from: `gateway.bridge_releases` for the bridge, `gateway.harness_releases`
//! (one of its channels, or its default feed) for the harness.
//!
//! A platform whose app the discovery document offers is served to an
//! anonymous caller, so an app below its floor can update before it signs in:
//! the Android app on the bridge feed, a desktop app on the harness feed.
//! Every other platform requires the caller's credential.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_manifest::services::{BridgeReleasesSpec, ServicesConfig};

use super::error::ReleaseError;

/// The product whose releases a feed resolves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseProduct {
    Bridge,
    Harness,
}

impl ReleaseProduct {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bridge => "bridge",
            Self::Harness => systemprompt_models::bridge::host::HostKind::Harness.as_str(),
        }
    }

    pub fn spec(
        self,
        services: &ServicesConfig,
        channel: Option<&str>,
    ) -> Result<BridgeReleasesSpec, ReleaseError> {
        let gateway = services.gateway_config();
        let unknown = |name: &str| ReleaseError::UnknownChannel {
            channel: name.to_owned(),
        };
        match self {
            Self::Bridge => {
                let spec = gateway
                    .and_then(|g| g.bridge_releases.clone())
                    .ok_or(ReleaseError::NotConfigured)?;
                channel.map_or(Ok(spec), |name| Err(unknown(name)))
            },
            Self::Harness => gateway
                .and_then(|g| g.harness_releases.as_ref())
                .ok_or(ReleaseError::HarnessNotConfigured)?
                .release_feed(channel)
                .ok_or_else(|| unknown(channel.unwrap_or_default())),
        }
    }

    #[must_use]
    pub fn serves_anonymously(self, services: &ServicesConfig, platform: &str) -> bool {
        services.gateway_config().is_some_and(|gateway| match self {
            Self::Bridge => gateway.serves_app_download(platform),
            Self::Harness => gateway.serves_desktop_download(platform),
        })
    }
}
