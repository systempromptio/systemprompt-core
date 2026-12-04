//! Permission rules: ordered `(permission, pattern, action)` triples where the
//! last matching rule wins.
//!
//! Rules come in layers, lowest first: an agent's built-in defaults, the global
//! settings, the project settings, the agent's own rules, then the session's
//! approvals. [`Ruleset::layered`] concatenates them in that order and
//! [`Ruleset::evaluate`] reads the result from the end.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod matching;
mod ruleset;

pub use matching::{inside, wildcard};
pub use ruleset::Ruleset;
pub use systemprompt_models::session::rules::{Action, Rule};

pub const READ: &str = "read";
pub const EDIT: &str = "edit";
pub const SHELL: &str = "shell";
pub const GLOB: &str = "glob";
pub const GREP: &str = "grep";
pub const FETCH: &str = "fetch";
pub const TODO: &str = "todo";
pub const TASK: &str = "task";
pub const SKILL: &str = "skill";
pub const QUESTION: &str = "question";
pub const EXTERNAL_DIRECTORY: &str = "external_directory";
pub const REPEATED_CALL: &str = "repeated_call";

/// A rule list that settings could not be turned into. Refused rather than
/// skipped, since a dropped deny widens.
#[derive(Debug, thiserror::Error)]
pub enum InvalidRule {
    #[error("`{key}`: unknown action `{value}`, expected allow, ask or deny")]
    Action { key: String, value: String },
    #[error("`{key}`: expected an action or an object of patterns to actions")]
    Shape { key: String },
    #[error("rules must be an action, an object or a list of rules")]
    Root,
    #[error("rule {index} is malformed")]
    Entry {
        index: usize,
        #[source]
        source: serde_json::Error,
    },
}
