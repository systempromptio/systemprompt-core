//! Runtime subscriptions: a user, agent, role or project subscribing to a
//! declared topic or muting it, and the wire views of
//! `/api/v1/brain/audiences` and `/api/v1/brain/subscriptions`.
//!
//! A subscription changes priority inside what the subject may already
//! see: a subscribed topic ranks its facts higher, a muted one withholds
//! them as `muted`. It never widens access.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{TopicId, UserId};

/// Who a subscription is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubscriberKind {
    User,
    Agent,
    Role,
    Project,
}

impl SubscriberKind {
    pub const ALL: [Self; 4] = [Self::User, Self::Agent, Self::Role, Self::Project];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Agent => "agent",
            Self::Role => "role",
            Self::Project => "project",
        }
    }
}

impl FromStr for SubscriberKind {
    type Err = SubscriptionParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == s)
            .ok_or_else(|| SubscriptionParseError::new("subscriber kind", s))
    }
}

/// One subscriber, written `<kind>:<id>` on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Subscriber {
    pub kind: SubscriberKind,
    pub id: String,
}

pub const MAX_SUBSCRIBER_ID_LEN: usize = 255;

impl Subscriber {
    #[must_use]
    pub fn new(kind: SubscriberKind, id: impl Into<String>) -> Self {
        Self {
            kind,
            id: id.into(),
        }
    }

    #[must_use]
    pub fn user(user: &UserId) -> Self {
        Self::new(SubscriberKind::User, user.as_str())
    }
}

impl fmt::Display for Subscriber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.kind.as_str(), self.id)
    }
}

impl FromStr for Subscriber {
    type Err = SubscriptionParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (kind, id) = s
            .split_once(':')
            .ok_or_else(|| SubscriptionParseError::new("subscriber", s))?;
        if id.is_empty() || id.len() > MAX_SUBSCRIBER_ID_LEN {
            return Err(SubscriptionParseError::new("subscriber", s));
        }
        Ok(Self::new(kind.parse()?, id))
    }
}

impl Serialize for Subscriber {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Subscriber {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        raw.parse().map_err(serde::de::Error::custom)
    }
}

/// A stored subscription's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionState {
    Subscribed,
    Muted,
}

impl SubscriptionState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Subscribed => "subscribed",
            Self::Muted => "muted",
        }
    }
}

impl FromStr for SubscriptionState {
    type Err = SubscriptionParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "subscribed" => Ok(Self::Subscribed),
            "muted" => Ok(Self::Muted),
            other => Err(SubscriptionParseError::new("subscription state", other)),
        }
    }
}

/// The state a write asks for; `default` removes the stored row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionChange {
    Subscribed,
    Muted,
    Default,
}

impl SubscriptionChange {
    #[must_use]
    pub const fn stored(self) -> Option<SubscriptionState> {
        match self {
            Self::Subscribed => Some(SubscriptionState::Subscribed),
            Self::Muted => Some(SubscriptionState::Muted),
            Self::Default => None,
        }
    }
}

/// One stored subscription row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subscription {
    pub subscriber: Subscriber,
    pub topic: TopicId,
    pub state: SubscriptionState,
    pub set_by: UserId,
    pub set_at: DateTime<Utc>,
}

/// Why a topic reaches a subscriber.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionOrigin {
    Role,
    Project,
    Chosen,
}

/// Whether a topic is on or muted for a subscriber.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopicState {
    On,
    Muted,
}

/// `PUT /api/v1/brain/subscriptions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubscriptionWrite {
    pub subject: Subscriber,
    pub topic: TopicId,
    pub state: SubscriptionChange,
}

/// One topic of `GET /api/v1/brain/subscriptions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicSubscriptionView {
    pub topic: TopicId,
    pub name: String,
    pub state: TopicState,
    pub origin: SubscriptionOrigin,
}

/// `GET /api/v1/brain/subscriptions?subject=`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubscriptionsView {
    pub subject: Subscriber,
    pub topics: Vec<TopicSubscriptionView>,
}

/// Whether an audience row is a person or an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudienceKind {
    Person,
    Agent,
}

/// One row of `GET /api/v1/brain/audiences`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudienceView {
    pub subject: Subscriber,
    pub name: String,
    pub kind: AudienceKind,
    #[serde(default)]
    pub role: Option<String>,
    pub topics: u32,
    pub chosen: u32,
    pub muted: u32,
    pub given_30d: u64,
}

/// A subscriber or state that does not parse.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown {what}: {value}")]
pub struct SubscriptionParseError {
    pub what: &'static str,
    pub value: String,
}

impl SubscriptionParseError {
    #[must_use]
    pub fn new(what: &'static str, value: &str) -> Self {
        Self {
            what,
            value: value.to_owned(),
        }
    }
}
