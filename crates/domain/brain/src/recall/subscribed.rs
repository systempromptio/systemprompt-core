//! Runtime subscriptions applied to one recall, strictly after visibility.
//!
//! The principal's subscribers are, most specific first, `user:<id>`,
//! `agent:<name>` when the request acts as a named agent, `project:<key>`
//! when it is attributed to one, and every `role:<name>` among the held
//! keys. Per topic the first subscriber holding a row decides. A visible
//! fact under a subscribed topic has its fused score raised by
//! [`SUBSCRIBED_WEIGHT`]; one under a muted topic and no subscribed one is
//! withheld as `muted`. Only facts visibility already passed are touched,
//! so a subscription never widens access.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use systemprompt_extension::brain::{RecallPrincipal, WithheldSummary};
use systemprompt_identifiers::TopicId;
use systemprompt_models::auth::{RequestActor, UNNAMED_AGENT};
use systemprompt_models::brain::{
    BrainFact, ScoredFact, Subscriber, SubscriberKind, Subscription, SubscriptionState,
    WithheldReason,
};

use super::held::HeldKeys;
use super::service::BrainRecallService;

pub const SUBSCRIBED_WEIGHT: f64 = 0.5;

const ROLE_PREFIX: &str = "role:";

#[must_use]
pub fn subscribers_of(principal: &RecallPrincipal, held: &HeldKeys) -> Vec<Subscriber> {
    let mut subscribers = vec![Subscriber::user(&principal.user_id)];
    if let RequestActor::Agent { name, .. } = &principal.actor
        && name.as_str() != UNNAMED_AGENT
    {
        subscribers.push(Subscriber::new(SubscriberKind::Agent, name.as_str()));
    }
    if let Some(project) = &principal.project {
        subscribers.push(Subscriber::new(SubscriberKind::Project, project.clone()));
    }
    subscribers.extend(
        held.keys
            .iter()
            .filter_map(|key| key.strip_prefix(ROLE_PREFIX))
            .map(|role| Subscriber::new(SubscriberKind::Role, role)),
    );
    subscribers
}

/// How one fact's topics stand for the principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    Raised,
    Muted,
    Neutral,
}

/// The decided state of every topic a subscriber row names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TopicPriority {
    states: BTreeMap<TopicId, SubscriptionState>,
}

impl TopicPriority {
    #[must_use]
    pub fn resolve(subscribers: &[Subscriber], rows: &[Subscription]) -> Self {
        let mut states = BTreeMap::new();
        for subscriber in subscribers {
            for row in rows.iter().filter(|row| &row.subscriber == subscriber) {
                states.entry(row.topic.clone()).or_insert(row.state);
            }
        }
        Self { states }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    #[must_use]
    pub fn state(&self, topic: &TopicId) -> Option<SubscriptionState> {
        self.states.get(topic).copied()
    }

    #[must_use]
    pub fn of(&self, fact: &BrainFact) -> Priority {
        let states: Vec<SubscriptionState> =
            fact.topics.iter().filter_map(|t| self.state(t)).collect();
        if states.contains(&SubscriptionState::Subscribed) {
            Priority::Raised
        } else if states.contains(&SubscriptionState::Muted) {
            Priority::Muted
        } else {
            Priority::Neutral
        }
    }

    #[must_use]
    pub fn apply(
        &self,
        visible: Vec<ScoredFact>,
        withheld: &mut WithheldSummary,
    ) -> Vec<ScoredFact> {
        if self.is_empty() {
            return visible;
        }
        let mut kept = Vec::with_capacity(visible.len());
        for mut scored in visible {
            match self.of(&scored.fact) {
                Priority::Muted => withheld.add(WithheldReason::Muted),
                Priority::Raised => {
                    scored.score *= 1.0 + SUBSCRIBED_WEIGHT;
                    kept.push(scored);
                },
                Priority::Neutral => kept.push(scored),
            }
        }
        kept
    }
}

impl BrainRecallService {
    pub(super) async fn topic_priority(&self, subscribers: &[Subscriber]) -> TopicPriority {
        let Some(repo) = &self.subscriptions else {
            return TopicPriority::default();
        };
        match repo.list_for(subscribers).await {
            Ok(rows) => TopicPriority::resolve(subscribers, &rows),
            Err(error) => {
                tracing::warn!(%error, "Brain subscriptions unreadable; recall ranks without them");
                TopicPriority::default()
            },
        }
    }
}
