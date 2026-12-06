//! `systemprompt-screens`: the screen models a view reads before it draws.
//!
//! Each model is plain data: ids, enums, counts and instance data, never a
//! sentence (the surface owns its words) and never a toolkit handle. Nothing
//! here spawns, awaits, opens a socket or reads a file, and the crate links
//! no engine, so one set of views builds for the desktop and for the phone.
//! The reductions from the device and the brain client live in
//! `systemprompt-harness` (`client`), at `client::screen`. The session read
//! models these screens show (messages, parts, permission rules, the run
//! phase, the diff and the transcript summaries) are
//! `systemprompt_models::session`; this crate adds their screen states, the
//! brain and governance screens, the schedules page and the sign-in view.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod brain;
pub mod governance;
pub mod schedules;
pub mod sign_in;
pub mod states;
mod transcript;

pub use systemprompt_identifiers::engine::SessionId;
