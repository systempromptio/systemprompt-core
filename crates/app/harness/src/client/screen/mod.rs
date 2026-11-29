//! Screen models: the plain structs a desktop screen reads before it draws.
//!
//! Each model is built by a pure function from state core already publishes
//! (the engine store's sessions, the run status, a diff's text). A model
//! carries ids, enums, counts and instance data, never a sentence: the
//! surface owns its words, its toolkit and its layout. Nothing here holds a
//! toolkit handle, spawns or awaits.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod composer;
pub mod diff;
pub mod frame;
pub mod governance;
pub mod session_header;
pub mod sidebar;
pub mod transcript;
