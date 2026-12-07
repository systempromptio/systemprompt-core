//! Keys the engine writes into a tool call's stored `metadata` to state what
//! the step did, so a reader need not guess it from the tool's name.
//!
//! [`SKILL`] holds the name of the skill whose instructions the step loaded
//! into the conversation; a step that loaded none carries no such key.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub const SKILL: &str = "skill";
