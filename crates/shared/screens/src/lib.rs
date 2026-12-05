//! `systemprompt-screens`: the screen models a view reads before it draws.
//!
//! Each model is plain data: ids, enums, counts and instance data, never a
//! sentence (the surface owns its words) and never a toolkit handle. Nothing
//! here spawns, awaits, opens a socket or reads a file, and the crate links
//! no engine, so one set of views builds for the desktop and for the phone.
//! The conversions from the engine store, the device and the brain client
//! live in `systemprompt-harness` (`client`, and `composition` for the
//! engine store's), which re-exports this crate at `client::screen`. The
//! session read models these screens show (messages, parts, permission rules,
//! the run phase, the diff and the transcript summaries) are
//! `systemprompt_models::session`; this crate adds their screen states and the
//! chrome around them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod brain;
pub mod composer;
pub mod destinations;
pub mod file_search;
pub mod frame;
pub mod governance;
pub mod modes;
pub mod pickers;
pub mod schedules;
pub mod session_header;
pub mod sidebar;
pub mod sign_in;
pub mod size_class;
pub mod states;
pub mod suggestions;
mod transcript;
pub mod window_restore;

pub use systemprompt_identifiers::engine::SessionId;
