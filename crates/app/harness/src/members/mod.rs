//! The members of the device composition that ship with it.
//!
//! Drive, Brain, notifications and Slack are each the instance-side half of
//! one extension; work binds each chat session to the subject open in the
//! working pane. [`REGISTERED`] names them and the governance extension, and
//! [`SpExtensions::registered`] builds the composition from that list.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod brain;
pub mod drive;
pub mod notifications;
pub mod remote;
pub mod routines;
pub mod slack;
pub mod work;

mod task_set;

use crate::extension::{ExtensionError, SpExtensionRegistration, SpExtensions};
use crate::governance::GovernanceExtension;
use crate::members::brain::{BRAIN_EXTENSION, BrainExtension};
use crate::members::drive::DriveExtension;
use crate::members::notifications::NotificationsExtension;
use crate::members::remote::RemoteDeskExtension;
use crate::members::routines::RoutinesExtension;
use crate::members::slack::SlackExtension;
use crate::members::work::WorkExtension;

pub const REGISTERED: [SpExtensionRegistration; 8] = [
    SpExtensionRegistration::of::<GovernanceExtension>(GovernanceExtension::ID),
    SpExtensionRegistration::of::<DriveExtension>(DriveExtension::ID),
    SpExtensionRegistration::of::<BrainExtension>(BRAIN_EXTENSION),
    SpExtensionRegistration::of::<NotificationsExtension>(NotificationsExtension::ID),
    SpExtensionRegistration::of::<SlackExtension>(SlackExtension::ID),
    SpExtensionRegistration::of::<WorkExtension>(WorkExtension::ID),
    SpExtensionRegistration::of::<RoutinesExtension>(RoutinesExtension::ID),
    SpExtensionRegistration::of::<RemoteDeskExtension>(RemoteDeskExtension::ID),
];

impl SpExtensions {
    pub fn registered() -> Result<Self, ExtensionError> {
        Self::from_registrations(&REGISTERED)
    }
}
