//! The desktop's end: the relay demultiplexer and its lines as handshake wires.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod access;
mod lifecycle;
mod router;
mod wire;

pub use router::{DesktopRouter, LineId, LineTake, Routed, RouterLimits, Switched, Taken};
pub use wire::{DesktopLines, DesktopWire};
