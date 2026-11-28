//! Execution modes, where each is available, and the instance policy that
//! names the modes it allows.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Where a session's runtime runs and how its tools are confined.
///
/// Chosen when a session starts, recorded with it, and never changed inside
/// it: continuing in another mode is a new session. The loop is the same in
/// all three; only placement and confinement differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    /// On the user's machine, reaching whatever the user can. Every client
    /// labels a session in this mode as such.
    Unrestricted,
    /// On the user's machine, confined by the operating system to the
    /// session's sandbox policy. Never started without an enforcing backend.
    Sandboxed,
    /// On the instance, in its sandbox, over a workspace the instance
    /// provisions. Nothing on any user's machine is reachable.
    Remote,
}

impl ExecutionMode {
    /// Every mode, in the order clients list them.
    pub const ALL: [Self; 3] = [Self::Unrestricted, Self::Sandboxed, Self::Remote];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unrestricted => "unrestricted",
            Self::Sandboxed => "sandboxed",
            Self::Remote => "remote",
        }
    }

    /// True for the two modes whose runtime runs on a device, whose record is
    /// therefore reported by that device rather than witnessed by the
    /// instance.
    #[must_use]
    pub const fn is_local(self) -> bool {
        matches!(self, Self::Unrestricted | Self::Sandboxed)
    }
}

impl std::fmt::Display for ExecutionMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why a mode cannot be started. An unavailable mode is refused with this
/// reason; it is never substituted by another mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeUnavailable {
    /// The calling surface cannot host the mode (a phone, the web console or
    /// a schedule asking for a local mode).
    NotOnThisSurface,
    /// `Sandboxed` on a platform with no enforcing backend, including native
    /// Windows.
    NoSandboxBackend,
    /// The instance's policy does not allow the mode.
    DisabledByInstance,
    /// The machine's administrator policy forbids the mode. An instance
    /// cannot override this.
    DisabledByAdministrator,
}

/// Whether one mode can be started, computed for a surface and platform,
/// never assumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ModeAvailability {
    Available,
    Unavailable { reason: ModeUnavailable },
}

impl ModeAvailability {
    #[must_use]
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Available)
    }
}

/// The kind of client asking which modes it may start. Availability is
/// reported for the calling surface, so a phone sees the local modes as
/// `NotOnThisSurface`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientSurface {
    Desktop,
    Phone,
    Web,
    /// A session the instance starts on its own, such as a schedule firing.
    Server,
}

/// One mode and its availability for the calling surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeOffer {
    pub mode: ExecutionMode,
    pub availability: ModeAvailability,
}

/// The answer to `GET` [`crate::ApiPaths::SESSION_MODES`]: every mode, each
/// with its availability for the caller's surface. A mode absent from
/// `modes` is a malformed report, not an available one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModeAvailabilityReport {
    pub surface: ClientSurface,
    pub modes: Vec<ModeOffer>,
}

/// The modes an instance allows: required configuration, with no default.
/// An instance can only narrow: a mode it lists is still subject to the
/// surface, the platform and the machine's administrator policy, and a mode
/// it omits is `DisabledByInstance`. A policy allows at least one mode;
/// an empty list is refused when it is read, never taken as "every mode".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "InstanceModePolicyWire", into = "InstanceModePolicyWire")]
pub struct InstanceModePolicy {
    allowed: BTreeSet<ExecutionMode>,
}

/// The configured policy named no mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("an instance mode policy must allow at least one execution mode")]
pub struct EmptyModePolicy;

impl InstanceModePolicy {
    /// The policy allowing exactly `allowed`. Refused when it is empty.
    pub fn try_new(
        allowed: impl IntoIterator<Item = ExecutionMode>,
    ) -> Result<Self, EmptyModePolicy> {
        let allowed: BTreeSet<ExecutionMode> = allowed.into_iter().collect();
        if allowed.is_empty() {
            return Err(EmptyModePolicy);
        }
        Ok(Self { allowed })
    }

    /// True when the instance lists `mode` among those it allows.
    #[must_use]
    pub fn allows(&self, mode: ExecutionMode) -> bool {
        self.allowed.contains(&mode)
    }

    /// The allowed modes, in [`ExecutionMode`] order. Never empty.
    #[must_use]
    pub const fn allowed(&self) -> &BTreeSet<ExecutionMode> {
        &self.allowed
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstanceModePolicyWire {
    allowed: BTreeSet<ExecutionMode>,
}

impl TryFrom<InstanceModePolicyWire> for InstanceModePolicy {
    type Error = EmptyModePolicy;

    fn try_from(wire: InstanceModePolicyWire) -> Result<Self, Self::Error> {
        Self::try_new(wire.allowed)
    }
}

impl From<InstanceModePolicy> for InstanceModePolicyWire {
    fn from(policy: InstanceModePolicy) -> Self {
        Self {
            allowed: policy.allowed,
        }
    }
}
