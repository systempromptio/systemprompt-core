//! [`InstanceAddress`], the address a person types or scans for an instance,
//! and the [`CleartextPolicy`] the app declares for plain HTTP.
//!
//! Android's network security configuration does not reach the library's
//! own sockets, so cleartext is decided here, by the device crate's one rule:
//! https, or plain HTTP to loopback. A debug build may add hosts (the
//! emulator's `10.0.2.2`); a release build adds none, and an `http://`
//! address outside the rule is refused with `MobileError::CleartextRefused`
//! before any connection is made. The same declared list reaches discovery
//! and the instance client, so the two never disagree about an address.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::protocol::CleartextHostsError;
use systemprompt_device::protocol::origin::{BuildKind, DebugCleartextHosts};
use url::Url;

use crate::error::MobileError;

/// Which build of the app constructs the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AppBuild {
    Debug,
    Release,
}

/// The hosts beyond loopback this app's debug build lets the library reach
/// over plain HTTP. A release build passes `Release` and no hosts; a release
/// build that lists any is refused at construction.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CleartextPolicy {
    pub build: AppBuild,
    pub debug_hosts: Vec<String>,
}

/// Why a declared cleartext policy cannot be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum CleartextPolicyFault {
    ReleaseBuildDeclaresHosts,
    UnreadableHost,
}

impl CleartextPolicy {
    pub fn declared(&self) -> Result<DebugCleartextHosts, MobileError> {
        let build = match self.build {
            AppBuild::Debug => BuildKind::Debug,
            AppBuild::Release => BuildKind::Release,
        };
        DebugCleartextHosts::declare(self.debug_hosts.as_slice(), build).map_err(|error| {
            let fault = match error {
                CleartextHostsError::ReleaseBuild => {
                    CleartextPolicyFault::ReleaseBuildDeclaresHosts
                },
                CleartextHostsError::Host(_) => CleartextPolicyFault::UnreadableHost,
            };
            tracing::warn!(%error, "the app's cleartext policy is refused");
            MobileError::CleartextPolicyInvalid { fault }
        })
    }
}

pub(crate) fn refuse_cleartext(
    cleartext: &DebugCleartextHosts,
    address: &str,
) -> Result<(), MobileError> {
    match Url::parse(address.trim()) {
        Ok(url) if url.scheme() == "http" && !cleartext.is_transport_secure(&url) => {
            Err(MobileError::CleartextRefused)
        },
        Ok(_) | Err(_) => Ok(()),
    }
}

/// The origin of an instance: HTTPS, or plain HTTP the cleartext rule admits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceAddress(String);

impl InstanceAddress {
    pub fn parse(input: &str, cleartext: &DebugCleartextHosts) -> Result<Self, MobileError> {
        let Ok(url) = Url::parse(input.trim()) else {
            return Err(MobileError::InvalidAddress);
        };
        let names_only_an_origin = url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && matches!(url.path(), "" | "/");
        let admitted = match (url.scheme(), url.host_str()) {
            ("https", Some(_)) => true,
            ("http", Some(_)) => {
                refuse_cleartext(cleartext, input)?;
                true
            },
            _ => false,
        };
        if !(names_only_an_origin && admitted) {
            return Err(MobileError::InvalidAddress);
        }
        Ok(Self(url.origin().ascii_serialization()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn join(&self, path: &str) -> String {
        format!("{}{path}", self.0)
    }
}
