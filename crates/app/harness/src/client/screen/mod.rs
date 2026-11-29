//! Screen models: the plain structs a desktop screen reads before it draws.
//!
//! Each model is built by a pure function from state core already publishes
//! (the engine store's sessions, the run status, a diff's text). A model
//! carries ids, enums, counts and instance data, never a sentence: the
//! surface owns its words, its toolkit and its layout. Nothing here holds a
//! toolkit handle, spawns or awaits. The Drive and permission settings models
//! read the Drive's rows and settings files and need `composition`; nothing
//! here names a later module of the crate (`members`, `extension`), which
//! reduce their own types to these.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod brain;
pub mod composer;
pub mod diff;
#[cfg(feature = "composition")]
pub mod drive;
pub mod frame;
pub mod governance;
pub mod session_header;
#[cfg(feature = "composition")]
pub mod settings;
pub mod sidebar;
pub mod size_class;
pub mod states;
pub mod transcript;
pub mod window_restore;
