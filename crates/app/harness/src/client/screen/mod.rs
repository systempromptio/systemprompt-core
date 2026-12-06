//! Screen models: the plain structs a screen reads before it draws.
//!
//! The models themselves are the crate `systemprompt-screens`, which links
//! no engine, so the same views build for a phone; this module holds the
//! reductions that build them from state core already publishes. The brain
//! models reduce a client error to what the person can act on, and the
//! governance models read the device's accounts and sync status. Both read
//! device and contract types only and are present with `client` alone. A
//! model carries ids, enums, counts and instance data, never a sentence.
//! Nothing here holds a toolkit handle, spawns or awaits.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod brain;
pub mod governance;
