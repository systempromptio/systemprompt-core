//! How a tool call that never ran, or was cut short, is marked on its stored
//! part, so a reader need not parse the error text.
//!
//! A call refused before or while it ran ends as `ToolState::Error` whose
//! `metadata` holds [`KEY`] naming who stopped it:
//! [`POLICY`] (the Governor's verdict, its text
//! under [`REASON`]),
//! [`RULE`] (a permission rule that denies it, the
//! rule's text under [`REASON`]),
//! [`REJECTED`] (the user, with their words under
//! [`FEEDBACK`] when they gave any) or
//! [`ABORTED`] (the run was aborted while the call
//! waited or ran). A call that failed for any other reason carries none of
//! these keys.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub const KEY: &str = "denied";
pub const POLICY: &str = "policy";
pub const RULE: &str = "rule";
pub const REJECTED: &str = "rejected";
pub const ABORTED: &str = "aborted";
pub const REASON: &str = "reason";
pub const FEEDBACK: &str = "feedback";
