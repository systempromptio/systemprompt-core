//! The members of the device composition that ship with it.
//!
//! [`core_members`] names core's own members: the governance extension and
//! the session tools extension, which offers the engine's todo, artifact and
//! question tools. [`SpExtensions::registered`] builds the composition from
//! that list; a composer appends its own registrations to it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod session_tools;

pub use session_tools::SessionToolsExtension;

use crate::contract::{SpExtensionRegistration, SpExtensions};
use crate::extension::ExtensionError;
use crate::governance::GovernanceExtension;

#[must_use]
pub fn core_members() -> Vec<SpExtensionRegistration> {
    vec![
        SpExtensionRegistration::core::<GovernanceExtension>(GovernanceExtension::ID),
        SpExtensionRegistration::core::<SessionToolsExtension>(SessionToolsExtension::ID),
    ]
}

impl SpExtensions {
    pub fn registered() -> Result<Self, ExtensionError> {
        Self::from_registrations(&core_members())
    }
}
