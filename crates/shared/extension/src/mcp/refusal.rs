//! [`RefusalClass`], the one vocabulary all MCP tool refusals map to.
//!
//! A refused tool result carries the member's own `code` (its precise
//! reason, such as `stale_base` or `tombstoned`) and a `class` from this set
//! under [`REFUSAL_CLASS_KEY`], so an agent acts on any member's refusal the
//! same way: `conflict` means the state moved under the call (re-read, re-aim,
//! retry), `forbidden` never succeeds as asked, `not_found` names nothing the
//! caller can see, `invalid_input` needs a different call, `limited` waits
//! or shrinks the call, and `unavailable` is switched off here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Serialize;

pub const REFUSAL_CLASS_KEY: &str = "class";

/// The class of a refused tool call, shared by every member's refusal codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalClass {
    Forbidden,
    NotFound,
    InvalidInput,
    Conflict,
    Limited,
    Unavailable,
}

impl RefusalClass {
    pub const ALL: [Self; 6] = [
        Self::Forbidden,
        Self::NotFound,
        Self::InvalidInput,
        Self::Conflict,
        Self::Limited,
        Self::Unavailable,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Forbidden => "forbidden",
            Self::NotFound => "not_found",
            Self::InvalidInput => "invalid_input",
            Self::Conflict => "conflict",
            Self::Limited => "limited",
            Self::Unavailable => "unavailable",
        }
    }

    #[must_use]
    pub fn parse(class: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|known| known.as_str() == class)
    }
}
