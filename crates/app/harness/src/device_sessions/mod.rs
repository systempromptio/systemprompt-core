//! A local session's record on the instance, for a host that runs its own
//! engine.
//!
//! In the two local modes the instance is the record of a session and the
//! device publishes it. [`DeviceSessions::start`] reads, for the active
//! account, whether the instance admits a device's sessions (the bridge
//! profile's `device_sessions`, set from the instance profile's
//! `device_sessions.admit`) and which device this install enrolled for the
//! account's user; when it admits none, or no device is enrolled for that user
//! yet, it answers `None` and nothing is published. Otherwise it starts the
//! device's control consumer, and
//! [`DeviceSessions::attach`] publishes one engine session: its
//! `session_opened` event first (this device, the local mode, the agent),
//! then what the session projection makes of the engine's changes, through
//! the engine's journal and publisher ([`InstanceIngest`]). The engine's
//! store is a working copy, empty at start: `start` restores the rows of
//! the device's earlier sessions from the instance (`index`) and sets the
//! engine's loader, which loads a session's content from its record and the
//! journal's unacknowledged tail when it is first used (`loader`); an
//! attach loads its session before the forward starts, so the forward's
//! baseline restates the whole session and the turn count carries on. A
//! control the
//! owner sent the session becomes a
//! [`ControlCommand`](crate::command::ControlCommand) applied to the engine; an
//! allow keeps the input hash it was recorded for, and one with
//! none is refused.
//!
//! The control consumer and the upload read the device credential from the
//! account store at each call. A credential the instance refuses is renewed
//! through the account store's
//! [`DeviceRenewal`](crate::sync::device_credential::DeviceRenewal), whose
//! gate the sync engine shares, and one that cannot be renewed reads as
//! [`ControlLink::Refused`](systemprompt_device::control::ControlLink::Refused)
//! on [`DeviceSessions::control_link`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod apply;
mod command;
mod error;
mod hub;
mod index;
mod ingest;
mod loader;
mod publishing;
mod record;
mod records;

pub use command::control_command;
pub use error::DeviceSessionError;
pub use hub::{DeviceSessions, DeviceSessionsParts, LocalSession};
pub use ingest::{InstanceIngest, ingest_error, refusal_of};
pub use loader::LoadError;
pub use publishing::SessionPublishing;
