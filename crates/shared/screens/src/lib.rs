//! `systemprompt-screens`: the screen models a view reads before it draws.
//!
//! Each model is plain data: ids, enums, counts and instance data, never a
//! sentence (the surface owns its words) and never a toolkit handle. Nothing
//! here spawns, awaits, opens a socket or reads a file, and the crate links
//! no engine, so one set of views builds for the desktop and for the phone.
//! The conversions from the engine store, the device and the brain client
//! live in `systemprompt-harness` behind `client-screens`, which re-exports
//! this crate at `client::screen`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod brain;
pub mod diff;
pub mod file_search;
pub mod frame;
pub mod governance;
pub mod modes;
pub mod pickers;
pub mod session_header;
pub mod sidebar;
pub mod size_class;
pub mod states;
pub mod suggestions;
pub mod transcript;
pub mod window_restore;

pub use systemprompt_identifiers::engine::SessionId;
