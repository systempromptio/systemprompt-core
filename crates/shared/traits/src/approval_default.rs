//! [`ApprovalDefault`]: what a person chose for the tool calls the rules
//! allow.
//!
//! The value only tightens. Under `AskEveryTime` a call the rules would
//! allow is held for the person, as a call the rules ask about is; a call the
//! rules ask about or deny is unchanged under either value, and there is no
//! value that loosens a rule. A person with no stored value follows the rules.
//! The users member stores it and both decision points read it: the
//! held-call ledger the MCP proxy asks, and the engine's permission gate
//! through its Governor. A call the proxy holds only because of this value
//! carries the rule [`ASK_EVERY_TIME_RULE`]; such a call is admitted by its
//! own held call alone, never by a standing or session grant.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use serde::{Deserialize, Serialize};

pub const ASK_EVERY_TIME_RULE: &str = "approval_default:ask_every_time";

/// A person's approval default: follow the rules, or be asked every time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDefault {
    #[default]
    FollowRules,
    AskEveryTime,
}

impl ApprovalDefault {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FollowRules => "follow_rules",
            Self::AskEveryTime => "ask_every_time",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "follow_rules" => Some(Self::FollowRules),
            "ask_every_time" => Some(Self::AskEveryTime),
            _ => None,
        }
    }

    #[must_use]
    pub const fn asks_every_time(self) -> bool {
        matches!(self, Self::AskEveryTime)
    }
}

impl fmt::Display for ApprovalDefault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
