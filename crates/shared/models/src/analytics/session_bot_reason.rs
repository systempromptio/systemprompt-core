//! A behavioural-bot reason as `user_sessions.behavioral_bot_reason` stores
//! it: one of core's own [`BehavioralBotReason`]s, or a member's reason
//! namespaced `<member>:<slug>` with the score the member gave it.
//!
//! Core's reasons and extension ids never contain `:`, so a stored value
//! names its origin: a value with no separator is core's closed enum, a value
//! with one is the member whose id precedes it. The column is free text with
//! no constraint, so a member reason is stored beside core's without widening
//! the enum.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::borrow::Cow;
use std::fmt;

use systemprompt_identifiers::ExtensionId;

use super::behavioral_bot::BehavioralBotReason;

const SEPARATOR: char = ':';

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MemberBotReasonError {
    #[error(
        "bot reason slug {0:?} is not 1-64 characters of a-z, 0-9 and _ starting with a letter"
    )]
    MalformedSlug(String),
    #[error("bot reason score {0} is outside 1..=100")]
    ScoreOutOfRange(i32),
    #[error("stored bot reason {0:?} is not <member>:<slug>")]
    NotNamespaced(String),
    #[error("stored bot reason names a malformed member id {0:?}")]
    MalformedMember(String),
}

/// A member's own name for why it judged a session a bot, without the
/// member namespace core adds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BotReasonSlug(String);

impl BotReasonSlug {
    pub const MAX_LEN: usize = 64;

    pub fn parse(value: &str) -> Result<Self, MemberBotReasonError> {
        let bytes = value.as_bytes();
        let well_formed = !bytes.is_empty()
            && bytes.len() <= Self::MAX_LEN
            && bytes[0].is_ascii_lowercase()
            && bytes
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_');
        if well_formed {
            Ok(Self(value.to_owned()))
        } else {
            Err(MemberBotReasonError::MalformedSlug(value.to_owned()))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for BotReasonSlug {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A member's bot reason, namespaced by the member that contributed the
/// classifier, with the score it adds to `behavioral_bot_score`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MemberBotReason {
    member: ExtensionId,
    slug: BotReasonSlug,
    score: i32,
}

impl MemberBotReason {
    pub const MAX_SCORE: i32 = 100;

    pub fn new(
        member: ExtensionId,
        slug: BotReasonSlug,
        score: i32,
    ) -> Result<Self, MemberBotReasonError> {
        if !(1..=Self::MAX_SCORE).contains(&score) {
            return Err(MemberBotReasonError::ScoreOutOfRange(score));
        }
        Ok(Self {
            member,
            slug,
            score,
        })
    }

    pub fn parse_stored(value: &str, score: i32) -> Result<Self, MemberBotReasonError> {
        let Some((member, slug)) = value.split_once(SEPARATOR) else {
            return Err(MemberBotReasonError::NotNamespaced(value.to_owned()));
        };
        let Ok(member) = ExtensionId::try_new(member) else {
            return Err(MemberBotReasonError::MalformedMember(member.to_owned()));
        };
        Self::new(member, BotReasonSlug::parse(slug)?, score)
    }

    #[must_use]
    pub const fn member(&self) -> &ExtensionId {
        &self.member
    }

    #[must_use]
    pub const fn slug(&self) -> &BotReasonSlug {
        &self.slug
    }

    #[must_use]
    pub const fn score(&self) -> i32 {
        self.score
    }

    #[must_use]
    pub fn stored(&self) -> String {
        format!("{}{SEPARATOR}{}", self.member, self.slug)
    }
}

impl fmt::Display for MemberBotReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{SEPARATOR}{}", self.member, self.slug)
    }
}

/// Every reason a session can be stamped `is_behavioral_bot` with: core's
/// closed set, or a member's namespaced reason.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SessionBotReason {
    Core(BehavioralBotReason),
    Member(MemberBotReason),
}

impl SessionBotReason {
    #[must_use]
    pub fn stored(&self) -> Cow<'static, str> {
        match self {
            Self::Core(reason) => Cow::Borrowed(reason.as_str()),
            Self::Member(reason) => Cow::Owned(reason.stored()),
        }
    }

    #[must_use]
    pub const fn score(&self) -> i32 {
        match self {
            Self::Core(reason) => reason.score(),
            Self::Member(reason) => reason.score(),
        }
    }

    #[must_use]
    pub fn parse_stored(value: &str, score: i32) -> Option<Self> {
        if let Some(reason) = BehavioralBotReason::parse(value) {
            return Some(Self::Core(reason));
        }
        MemberBotReason::parse_stored(value, score)
            .ok()
            .map(Self::Member)
    }
}

impl From<BehavioralBotReason> for SessionBotReason {
    fn from(reason: BehavioralBotReason) -> Self {
        Self::Core(reason)
    }
}

impl From<MemberBotReason> for SessionBotReason {
    fn from(reason: MemberBotReason) -> Self {
        Self::Member(reason)
    }
}

impl fmt::Display for SessionBotReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Core(reason) => fmt::Display::fmt(reason, f),
            Self::Member(reason) => fmt::Display::fmt(reason, f),
        }
    }
}
