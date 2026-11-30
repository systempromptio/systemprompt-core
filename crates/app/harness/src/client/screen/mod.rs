//! Screen models: the plain structs a desktop screen reads before it draws.
//!
//! The models themselves are the crate `systemprompt-screens`, which links
//! no engine, so the same views build for a phone; this module re-exports
//! them at their old paths and holds the pure functions that build them from
//! state core already publishes (the engine store's sessions, the run
//! status, the device's accounts and sync status). A model carries ids,
//! enums, counts and instance data, never a sentence. Nothing here holds a
//! toolkit handle, spawns or awaits. The composer, the transcript edits, the
//! Drive and the permission settings work on engine and Drive types and stay
//! here; the Drive and settings models need `composition`. Nothing here
//! names a later module of the crate (`members`, `extension`), which
//! reduce their own types to these.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod brain;
pub mod composer;
pub mod destinations;
#[cfg(feature = "composition")]
pub mod drive;
pub mod governance;
pub mod session_header;
#[cfg(feature = "composition")]
pub mod settings;
pub mod sidebar;
pub mod transcript;

pub use systemprompt_screens::{
    diff, file_search, frame, modes, pickers, size_class, states, suggestions, window_restore,
};
