//! The members of the device composition that ship with it.
//!
//! [`core_members`] names the governance extension, core's only member, and
//! [`SpExtensions::registered`] builds the composition from that list; a
//! composer appends its own registrations to it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::contract::{SpExtensionRegistration, SpExtensions};
use crate::extension::ExtensionError;
use crate::governance::GovernanceExtension;

#[must_use]
pub fn core_members() -> Vec<SpExtensionRegistration> {
    vec![SpExtensionRegistration::core::<GovernanceExtension>(
        GovernanceExtension::ID,
    )]
}

impl SpExtensions {
    pub fn registered() -> Result<Self, ExtensionError> {
        Self::from_registrations(&core_members())
    }
}
