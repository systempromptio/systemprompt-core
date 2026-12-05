//! The control downlink of a device's local sessions.
//!
//! The owner's steer, cancel and recorded approval decisions for the
//! sessions this device runs are queued on the instance for this device
//! alone. A [`ControlConsumer`] reads them after the cursor it holds, hands
//! each to its caller once, and acknowledges a command to the instance only
//! after the caller reports it applied. The cursor of what was applied is
//! kept in a file ([`ControlCursor`]), so neither a reconnect nor a restart
//! hands an applied command over again; a command handed over but not yet
//! applied when the process stops is handed over again on the next start.
//! While the instance cannot be reached the consumer waits, doubling the
//! wait up to a minute, and says so ([`ControlLink::Offline`]). A refused
//! or missing device credential is handed to the source's renewal once; a
//! renewed credential is read on the next call, and one the renewal cannot
//! replace reads as [`ControlLink::Refused`] and waits a minute before the
//! next attempt.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod consumer;
mod cursor;
mod source;

pub use consumer::{ControlConsumer, ControlLink};
pub use cursor::{ControlCursor, ControlCursorError};
pub use source::{
    ControlLinkError, ControlSource, DeviceCredentialSource, InstanceControls, Renewal,
};
