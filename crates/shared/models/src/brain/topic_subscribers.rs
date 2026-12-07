//! The wire view of `GET /api/v1/brain/subscriptions/topic/{topic_id}`: who a
//! declared topic reaches, from its audience or a stored row, and whether
//! each has muted it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::TopicId;

use super::subscription::{Subscriber, SubscriberKind, SubscriptionOrigin};

/// What a topic subscriber is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopicSubscriberKind {
    Person,
    Agent,
    Role,
    Project,
}

impl From<SubscriberKind> for TopicSubscriberKind {
    fn from(kind: SubscriberKind) -> Self {
        match kind {
            SubscriberKind::User => Self::Person,
            SubscriberKind::Agent => Self::Agent,
            SubscriberKind::Role => Self::Role,
            SubscriberKind::Project => Self::Project,
        }
    }
}

/// One subscriber of a topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicSubscriberView {
    pub subject: Subscriber,
    pub name: String,
    pub kind: TopicSubscriberKind,
    pub origin: SubscriptionOrigin,
    pub muted: bool,
}

/// `GET /api/v1/brain/subscriptions/topic/{topic_id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicSubscribersView {
    pub topic: TopicId,
    pub subscribers: Vec<TopicSubscriberView>,
}
