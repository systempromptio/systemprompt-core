//! Which execution modes this runtime may start, computed per surface and
//! platform, never assumed.
//!
//! Each mode is `Available` or `Unavailable` with its reason, judged in one
//! order: the surface, then the machine's administrator, then the instance,
//! then what the mode itself needs. `Sandboxed` needs a sandbox backend on
//! this machine; native Windows has none, and neither does a Linux kernel
//! that refuses the mechanisms the backend uses. `Remote` needs the
//! instance to have it enabled, and on a runner node the sandbox backend
//! too, since the sandbox is the floor of every remote isolation level. A
//! policy only ever removes a mode, and nothing substitutes one mode for
//! another: [`require`] refuses with the reason.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod platform;

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use systemprompt_models::sessions::{
    ExecutionMode, InstanceModePolicy, ModeAvailability, ModeOffer, ModeUnavailable,
};

use super::sandbox;

/// The operating system the runtime runs on. A runtime under the Linux
/// subsystem on Windows is `Linux`, where the Linux backend applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostPlatform {
    MacOs,
    Linux,
    Windows,
    Other,
}

impl HostPlatform {
    #[must_use]
    pub const fn current() -> Self {
        platform::current()
    }
}

/// The role this runtime was started in. `Desktop` and `Headless` run on the
/// user's own machine; `ServerRole` is the headless role on a runner node of
/// the instance, which only ever runs `Remote`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeSurface {
    Desktop,
    Headless,
    ServerRole,
}

/// The modes the machine's administrator forbids. Empty forbids nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdministratorModePolicy {
    pub forbidden: BTreeSet<ExecutionMode>,
}

/// Everything availability depends on, so it is one pure function of them.
#[derive(Debug, Clone, Copy)]
pub struct AvailabilityInputs<'a> {
    pub surface: RuntimeSurface,
    pub platform: HostPlatform,
    pub backend: ModeAvailability,
    pub remote_enabled: bool,
    pub instance: &'a InstanceModePolicy,
    pub administrator: &'a AdministratorModePolicy,
}

impl<'a> AvailabilityInputs<'a> {
    /// The inputs for this machine: its platform and its own backend probe.
    #[must_use]
    pub fn this_machine(
        surface: RuntimeSurface,
        remote_enabled: bool,
        instance: &'a InstanceModePolicy,
        administrator: &'a AdministratorModePolicy,
    ) -> Self {
        Self {
            surface,
            platform: HostPlatform::current(),
            backend: sandbox::availability(),
            remote_enabled,
            instance,
            administrator,
        }
    }

    fn backend(&self) -> Result<(), ModeUnavailable> {
        if matches!(self.platform, HostPlatform::Windows | HostPlatform::Other) {
            return Err(ModeUnavailable::NoSandboxBackend);
        }
        match self.backend {
            ModeAvailability::Available => Ok(()),
            ModeAvailability::Unavailable { .. } => Err(ModeUnavailable::NoSandboxBackend),
        }
    }

    fn judge(&self, mode: ExecutionMode) -> Result<(), ModeUnavailable> {
        let on_surface = match self.surface {
            RuntimeSurface::Desktop | RuntimeSurface::Headless => true,
            RuntimeSurface::ServerRole => mode == ExecutionMode::Remote,
        };
        if !on_surface {
            return Err(ModeUnavailable::NotOnThisSurface);
        }
        if self.administrator.forbidden.contains(&mode) {
            return Err(ModeUnavailable::DisabledByAdministrator);
        }
        if !self.instance.allows(mode) {
            return Err(ModeUnavailable::DisabledByInstance);
        }
        match mode {
            ExecutionMode::Unrestricted => Ok(()),
            ExecutionMode::Sandboxed => self.backend(),
            ExecutionMode::Remote if !self.remote_enabled => {
                Err(ModeUnavailable::NotEnabledOnThisInstance)
            },
            ExecutionMode::Remote if self.surface == RuntimeSurface::ServerRole => self.backend(),
            ExecutionMode::Remote => Ok(()),
        }
    }
}

/// The availability of one mode.
#[must_use]
pub fn mode_availability(inputs: &AvailabilityInputs<'_>, mode: ExecutionMode) -> ModeAvailability {
    match inputs.judge(mode) {
        Ok(()) => ModeAvailability::Available,
        Err(reason) => ModeAvailability::Unavailable { reason },
    }
}

/// Every mode with its availability, in [`ExecutionMode::ALL`] order.
#[must_use]
pub fn offers(inputs: &AvailabilityInputs<'_>) -> Vec<ModeOffer> {
    ExecutionMode::ALL
        .into_iter()
        .map(|mode| ModeOffer {
            mode,
            availability: mode_availability(inputs, mode),
        })
        .collect()
}

/// Admits the requested mode or refuses it with its reason. Never another
/// mode in its place.
pub fn require(
    inputs: &AvailabilityInputs<'_>,
    mode: ExecutionMode,
) -> Result<ExecutionMode, ModeUnavailable> {
    inputs.judge(mode).map(|()| mode)
}
