//! Checks of the gateway section on its own: declared route ids, route shape,
//! request predicates, weights, the `[1m]` refusal, override rules and the
//! bridge and harness release feeds.
//! References into the catalog are checked by
//! [`ResolvedCatalog::build`](crate::services::catalog::ResolvedCatalog::build).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;

use systemprompt_identifiers::SecretName;
use systemprompt_models::bridge::instance::BridgeVersionWindow;
use systemprompt_models::providers::has_context_variant;

use crate::secrets::Secrets;
use crate::services::gateway::config::harness::is_channel_name;
use crate::services::gateway::config::{
    BridgeInstanceSpec, BridgeReleasesSpec, GatewayConfig, HarnessReleasesSpec,
};
use crate::services::gateway::error::{GatewayProfileError, GatewayResult};
use crate::services::gateway::route::GatewayRoute;

impl GatewayConfig {
    #[must_use]
    pub fn unresolved_secret_refs(&self, has_secret: impl Fn(&str) -> bool) -> Vec<String> {
        let mut unresolved = Vec::new();
        if let Some(name) = self
            .bridge_releases
            .as_ref()
            .and_then(|spec| spec.token_secret.as_deref())
            && !has_secret(name)
        {
            unresolved.push(format!("bridge_releases.token_secret={name}"));
        }
        if let Some(name) = self
            .harness_releases
            .as_ref()
            .and_then(|spec| spec.token_secret.as_deref())
            && !has_secret(name)
        {
            unresolved.push(format!("harness_releases.token_secret={name}"));
        }
        unresolved
    }

    pub fn validate(&self) -> GatewayResult<()> {
        if let Some(model) = self
            .default_model
            .as_ref()
            .filter(|m| has_context_variant(m.as_str()))
        {
            return Err(GatewayProfileError::ContextVariantInConfig {
                field: "default_model",
                value: model.as_str().to_owned(),
            });
        }
        let mut seen = HashSet::with_capacity(self.routes.len());
        for route in &self.routes {
            if route.id.as_str().trim().is_empty() {
                return Err(GatewayProfileError::EmptyRouteId);
            }
            if !seen.insert(route.id.clone()) {
                return Err(GatewayProfileError::DuplicateRouteId {
                    id: route.id.clone(),
                });
            }
            validate_route(route)?;
        }
        for rule in &self.system_prompt_overrides {
            rule.validate()?;
        }
        if let Some(releases) = self.bridge_releases.as_ref() {
            validate_releases(ReleaseSection::Bridge, releases)?;
        }
        if let Some(releases) = self.harness_releases.as_ref() {
            validate_harness_releases(releases)?;
        }
        if let Some(instance) = self.bridge_instance.as_ref() {
            validate_bridge_instance(instance)?;
        }
        if let Some((platform, asset)) = self.bridge_instance.as_ref().and_then(|instance| {
            instance.clients.served_assets().find(|(_, asset)| {
                !self
                    .bridge_releases
                    .as_ref()
                    .is_some_and(|releases| releases.assets.contains_key(*asset))
            })
        }) {
            return Err(GatewayProfileError::AppClientNotPublished { platform, asset });
        }
        if self.harness_releases.is_none()
            && let Some(platform) = self
                .bridge_instance
                .as_ref()
                .and_then(|instance| instance.clients.released_desktops().next())
        {
            return Err(GatewayProfileError::DesktopClientNotPublished { platform });
        }
        Ok(())
    }
}

fn validate_bridge_instance(instance: &BridgeInstanceSpec) -> GatewayResult<()> {
    for (field, value) in [
        ("device_link_path", &instance.device_link_path),
        ("identity_path", &instance.identity_path),
    ] {
        if !value.starts_with('/') || value.starts_with("//") || value.contains("://") {
            return Err(GatewayProfileError::BridgeInstancePathNotRelative {
                field,
                value: value.clone(),
            });
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
enum ReleaseSection {
    Bridge,
    Harness,
}

impl ReleaseSection {
    const fn owner(self) -> &'static str {
        match self {
            Self::Bridge => "gateway.bridge_releases",
            Self::Harness => "gateway.harness_releases",
        }
    }

    const fn build_metadata(
        self,
        field: &'static str,
        version: semver::Version,
    ) -> GatewayProfileError {
        match self {
            Self::Bridge => GatewayProfileError::BridgeVersionBuildMetadata { field, version },
            Self::Harness => GatewayProfileError::HarnessVersionBuildMetadata { field, version },
        }
    }

    const fn inverted(self, min: semver::Version, max: semver::Version) -> GatewayProfileError {
        match self {
            Self::Bridge => GatewayProfileError::BridgeVersionWindowInverted { min, max },
            Self::Harness => GatewayProfileError::HarnessVersionWindowInverted { min, max },
        }
    }

    fn pin_invalid(self, field: &str, value: &str, source: semver::Error) -> GatewayProfileError {
        match self {
            Self::Bridge => GatewayProfileError::BridgePinnedVersionInvalid {
                value: value.to_owned(),
                source,
            },
            Self::Harness => GatewayProfileError::HarnessPinnedVersionInvalid {
                field: field.to_owned(),
                value: value.to_owned(),
                source,
            },
        }
    }

    fn pin_outside(self, field: &str, pinned: semver::Version) -> GatewayProfileError {
        match self {
            Self::Bridge => GatewayProfileError::BridgePinnedVersionOutsideWindow { pinned },
            Self::Harness => GatewayProfileError::HarnessPinnedVersionOutsideWindow {
                field: field.to_owned(),
                pinned,
            },
        }
    }
}

fn validate_releases(section: ReleaseSection, releases: &BridgeReleasesSpec) -> GatewayResult<()> {
    if let Some(name) = releases.token_secret.as_deref() {
        Secrets::require_custom_ref(section.owner(), "token_secret", &SecretName::new(name))?;
    }
    for (field, bound) in [
        ("min_version", releases.min_version.as_ref()),
        ("max_version", releases.max_version.as_ref()),
    ] {
        if let Some(version) = bound.filter(|v| !v.build.is_empty()) {
            return Err(section.build_metadata(field, version.clone()));
        }
    }
    let window = releases.version_window();
    if let (Some(min), Some(max)) = (&window.min, &window.max)
        && window.is_empty()
    {
        return Err(section.inverted(min.clone(), max.clone()));
    }
    validate_pin(
        section,
        "pinned_version",
        releases.pinned_version.as_deref(),
        &window,
    )
}

fn validate_pin(
    section: ReleaseSection,
    field: &str,
    value: Option<&str>,
    window: &BridgeVersionWindow,
) -> GatewayResult<()> {
    let Some(value) = value else {
        return Ok(());
    };
    let pinned = semver::Version::parse(value)
        .map_err(|source| section.pin_invalid(field, value, source))?;
    if !window.admits(&pinned) {
        return Err(section.pin_outside(field, pinned));
    }
    Ok(())
}

fn validate_harness_releases(releases: &HarnessReleasesSpec) -> GatewayResult<()> {
    let base = releases.base_feed();
    validate_releases(ReleaseSection::Harness, &base)?;
    let window = base.version_window();
    for (name, channel) in &releases.channels {
        if !is_channel_name(name) {
            return Err(GatewayProfileError::HarnessChannelNameInvalid {
                channel: name.clone(),
            });
        }
        if channel.is_empty() {
            return Err(GatewayProfileError::HarnessChannelEmpty {
                channel: name.clone(),
            });
        }
        validate_pin(
            ReleaseSection::Harness,
            &format!("channels.{name}.pinned_version"),
            channel.pinned_version.as_deref(),
            &window,
        )?;
    }
    Ok(())
}

fn validate_route(route: &GatewayRoute) -> GatewayResult<()> {
    if route.models.is_empty() && route.alias.is_none() {
        return Err(GatewayProfileError::RouteMatchesNothing {
            route: route.id.clone(),
        });
    }
    if let Some(alias) = route.alias.as_ref()
        && has_context_variant(alias.requested.as_str())
    {
        return Err(GatewayProfileError::ContextVariantInConfig {
            field: "routes[].alias.requested",
            value: alias.requested.as_str().to_owned(),
        });
    }
    if let Some(when) = route.when.as_ref() {
        when.validate()?;
    }
    if let Some(zero) = route.deployments.iter().find(|d| d.weight() == Some(0)) {
        return Err(GatewayProfileError::RouteDeploymentWeightZero {
            route: route.id.clone(),
            endpoint: zero.endpoint().to_string(),
        });
    }
    Ok(())
}
