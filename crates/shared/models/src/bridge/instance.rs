//! Per-instance bridge wire shapes: the public discovery document, the
//! instance branding and the release window an instance admits.
//!
//! Discovery is served unauthenticated at
//! `/.well-known/systemprompt-bridge` so a freshly installed bridge can find
//! the instance's sign-in and identity routes before it holds a token. It
//! carries no trust material: the manifest signing key still arrives through
//! managed policy or an operator pin. Branding from discovery is presentation
//! only and yields to the branding inside the signed manifest once one exists.
//! Its `clients` section lists the native apps the instance offers; it is
//! absent when none is configured, and a bridge ignores it. Its
//! `host_offers` section says, for each host that configures itself and
//! that the instance declares, whether it is served and which of its
//! extensions the instance admits, so such a host can name a refused sign-in
//! and show a destination the instance does not admit as disabled rather than
//! hide it. A host the section does not name is told nothing about any
//! extension: `ExtensionAdmission::Unstated`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{ExtensionId, HostId};

use crate::bridge::clients::DiscoveryClients;
use crate::bridge::host::HostKind;

pub const DISCOVERY_CONTRACT: &str = "1";

/// The document served at `/.well-known/systemprompt-bridge`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeDiscovery {
    pub contract: String,
    pub device_link_path: String,
    pub identity_path: String,
    #[serde(default)]
    pub branding: InstanceBranding,
    #[serde(default)]
    pub enabled_hosts: Vec<HostId>,
    #[serde(default, skip_serializing_if = "DiscoveryClients::is_empty")]
    pub clients: DiscoveryClients,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub host_offers: BTreeMap<HostId, HostOffer>,
}

impl BridgeDiscovery {
    #[must_use]
    pub fn bridge_enabled_hosts(&self) -> Vec<HostKind> {
        self.enabled_hosts
            .iter()
            .filter_map(HostKind::from_id)
            .collect()
    }

    #[must_use]
    pub fn host_extension(&self, host: &HostId, extension: &str) -> ExtensionAdmission {
        self.host_offers
            .get(host)
            .map_or(ExtensionAdmission::Unstated, |offer| {
                offer.admission(extension)
            })
    }
}

/// Whether an instance serves one host that configures itself.
///
/// `Withheld` is an instance that declares the host but does not enable it:
/// no account on it can sign that host in. `Served` lists every extension
/// the instance admits for the host; an extension the host was built with
/// and the list does not name is not admitted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HostOffer {
    Served {
        #[serde(
            default,
            deserialize_with = "systemprompt_identifiers::extension::slug::deserialize_vec"
        )]
        admitted_extensions: Vec<ExtensionId>,
    },
    Withheld,
}

impl HostOffer {
    #[must_use]
    pub fn admission(&self, extension: &str) -> ExtensionAdmission {
        match self {
            Self::Served {
                admitted_extensions,
            } if admitted_extensions
                .iter()
                .any(|id| id.as_str() == extension) =>
            {
                ExtensionAdmission::Admitted
            },
            Self::Served { .. } | Self::Withheld => ExtensionAdmission::NotAdmitted,
        }
    }
}

/// One extension as an instance states it: admitted, stated and not
/// admitted, or not stated at all by an instance that predates the statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionAdmission {
    Admitted,
    NotAdmitted,
    Unstated,
}

/// What a bridge shows for an instance: window, tray and sign-in copy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceBranding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_css_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_email: Option<String>,
}

impl InstanceBranding {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The bridge release versions an instance admits, compared by strict semver
/// precedence against the bridge's release (brand) version.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeVersionWindow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<semver::Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<semver::Version>,
    #[serde(default)]
    pub enforce_max: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowStatus {
    Below,
    Within,
    Above,
    Unknown,
}

impl BridgeVersionWindow {
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }

    #[must_use]
    pub fn admits(&self, version: &semver::Version) -> bool {
        self.min
            .as_ref()
            .is_none_or(|min| version.cmp_precedence(min).is_ge())
            && self
                .max
                .as_ref()
                .is_none_or(|max| version.cmp_precedence(max).is_le())
    }

    #[must_use]
    pub fn status(&self, reported: &str) -> WindowStatus {
        let Ok(version) = semver::Version::parse(reported) else {
            return WindowStatus::Unknown;
        };
        if self
            .min
            .as_ref()
            .is_some_and(|min| version.cmp_precedence(min).is_lt())
        {
            WindowStatus::Below
        } else if self
            .max
            .as_ref()
            .is_some_and(|max| version.cmp_precedence(max).is_gt())
        {
            WindowStatus::Above
        } else {
            WindowStatus::Within
        }
    }

    #[must_use]
    pub fn intersect(&self, other: &Self) -> Self {
        let min = match (&self.min, &other.min) {
            (Some(a), Some(b)) => Some(if a.cmp_precedence(b).is_ge() {
                a.clone()
            } else {
                b.clone()
            }),
            (a, b) => a.clone().or_else(|| b.clone()),
        };
        let max = match (&self.max, &other.max) {
            (Some(a), Some(b)) => Some(if a.cmp_precedence(b).is_le() {
                a.clone()
            } else {
                b.clone()
            }),
            (a, b) => a.clone().or_else(|| b.clone()),
        };
        Self {
            min,
            max,
            enforce_max: self.enforce_max || other.enforce_max,
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        matches!((&self.min, &self.max), (Some(min), Some(max)) if min.cmp_precedence(max).is_gt())
    }
}

/// Whether a bridge is carrying its user's traffic or has been switched off
/// by its user, as reported on the heartbeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "sqlx", derive(sqlx::Type))]
#[cfg_attr(feature = "sqlx", sqlx(type_name = "text", rename_all = "snake_case"))]
#[serde(rename_all = "snake_case")]
pub enum BridgeState {
    Active,
    Disabled,
}

impl BridgeState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
        }
    }
}

impl WindowStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Below => "below",
            Self::Within => "within",
            Self::Above => "above",
            Self::Unknown => "unknown",
        }
    }
}
