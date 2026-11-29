//! Which modes the calling surface may start, computed, never assumed.
//!
//! A local mode runs on the caller's own machine, so only a desktop is
//! offered one; a phone, the web console and the server see both local modes
//! as `NotOnThisSurface`. Whether a desktop's sandbox backend exists is the
//! desktop's own to report, so the instance offers `Sandboxed` to a desktop
//! subject only to its policy. `Remote` is available when the instance
//! allows it and this node can start the configured isolation level.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::sessions::{
    ClientSurface, ExecutionMode, InstanceModePolicy, ModeAvailability, ModeAvailabilityReport,
    ModeOffer, ModeUnavailable,
};

const fn unavailable(reason: ModeUnavailable) -> ModeAvailability {
    ModeAvailability::Unavailable { reason }
}

#[must_use]
pub fn mode_report(
    surface: ClientSurface,
    policy: &InstanceModePolicy,
    remote: ModeAvailability,
) -> ModeAvailabilityReport {
    let modes = ExecutionMode::ALL
        .into_iter()
        .map(|mode| {
            let availability = if mode.is_local() && surface != ClientSurface::Desktop {
                unavailable(ModeUnavailable::NotOnThisSurface)
            } else if !policy.allows(mode) {
                unavailable(ModeUnavailable::DisabledByInstance)
            } else if mode == ExecutionMode::Remote {
                remote
            } else {
                ModeAvailability::Available
            };
            ModeOffer { mode, availability }
        })
        .collect();
    ModeAvailabilityReport { surface, modes }
}
