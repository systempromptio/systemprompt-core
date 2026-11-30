//! Whether the brain can be used from the shell right now. The members layer,
//! which owns the brain service's status and the enabled extensions, reduces
//! them to this.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// Where the brain stands for the views.
///
/// `Withheld` while the applied instance has not enabled the extension for
/// this host (or no instance is applied); otherwise the service's status:
/// detached from any instance, checking whether the instance's brain is
/// enabled, disabled there, or ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Availability {
    Withheld,
    Detached,
    Checking,
    Disabled,
    Ready,
}

impl Availability {
    #[must_use]
    pub const fn is_ready(self) -> bool {
        matches!(self, Self::Ready)
    }
}
