//! Screen models: the plain structs a desktop screen reads before it draws.
//!
//! The models themselves are the crate `systemprompt-screens`, which links
//! no engine, so the same views build for a phone; this module re-exports
//! them at their old paths and holds the pure functions that build them from
//! state core already publishes (the engine store's sessions, the run
//! status, the device's accounts and sync status). A model carries ids,
//! enums, counts and instance data, never a sentence. Nothing here holds a
//! toolkit handle, spawns or awaits. The brain, governance and destination
//! models read device and contract types only and are present with `client`
//! alone, so a phone links them. The sidebar, the session header, the
//! composer and the transcript edits work on engine types and need
//! `client-screens`; the Drive and the permission settings need
//! `composition` as well. Nothing here names a later module of the crate
//! (`members`, `extension`), which reduce their own types to these.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod brain;
#[cfg(feature = "client-screens")]
pub mod composer;
pub mod destinations;
#[cfg(all(feature = "client-screens", feature = "composition"))]
pub mod drive;
pub mod governance;
#[cfg(feature = "client-screens")]
pub mod session_header;
#[cfg(all(feature = "client-screens", feature = "composition"))]
pub mod settings;
#[cfg(feature = "client-screens")]
pub mod sidebar;
pub mod transcript;

pub use systemprompt_models::session::diff;
pub use systemprompt_screens::{
    file_search, frame, modes, pickers, size_class, states, suggestions, window_restore,
};
