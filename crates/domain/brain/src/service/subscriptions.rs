//! Reading and changing runtime subscriptions, and the audiences view.
//!
//! A caller may read and change their own subscriptions (`user:<self>`);
//! an admin may read and change anyone's, an agent's, a role's and a
//! project's. Anything else is refused. A write names a declared topic and
//! asks for `subscribed`, `muted` or `default` (the row is removed). It
//! changes priority inside what the subject may already see, never access.
//! The audiences view lists every person who was given facts in the last
//! 30 days, every agent whose recalls were given facts in that window and
//! every user or agent holding a row; a non-admin sees only their own row.
//! A user's view also takes the rows of the roles they hold, the first
//! holding a row deciding a topic, as recall does. A person's name is their id and their role is left for
//! the HTTP layer, which reads the role directory.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use chrono::{Duration, Utc};
use systemprompt_identifiers::UserId;
use systemprompt_models::brain::{
    AudienceKind, AudienceView, Subscriber, SubscriberKind, Subscription, SubscriptionState,
    SubscriptionWrite, SubscriptionsView, TopicState,
};

use super::BrainService;
use super::authority::BrainCaller;
use super::subscription_view::topic_views_from;
use crate::error::{BrainError, BrainResult};
use crate::recall::held::{self, HeldKeys};

const GIVEN_WINDOW_DAYS: i64 = 30;

const ROLE_PREFIX: &str = "role:";

fn inherited(subscriber: &Subscriber, held: Option<&HeldKeys>) -> Vec<Subscriber> {
    let mut subscribers = vec![subscriber.clone()];
    if let Some(held) = held {
        subscribers.extend(
            held.keys
                .iter()
                .filter_map(|key| key.strip_prefix(ROLE_PREFIX))
                .map(|role| Subscriber::new(SubscriberKind::Role, role)),
        );
    }
    subscribers
}

fn may_manage(caller: &BrainCaller, subscriber: &Subscriber) -> BrainResult<()> {
    let own = subscriber.kind == SubscriberKind::User && subscriber.id == caller.user_id.as_str();
    if own || caller.is_admin() {
        Ok(())
    } else {
        Err(BrainError::Forbidden {
            reason: "only an admin may read or change another subject's subscriptions".to_owned(),
        })
    }
}

impl BrainService {
    async fn held_of(&self, subscriber: &Subscriber) -> Option<HeldKeys> {
        (subscriber.kind == SubscriberKind::User).then_some(())?;
        let user = UserId::new(subscriber.id.clone());
        Some(held::build(&user, None, &self.audiences).await)
    }

    async fn subscriptions_of(
        &self,
        subscriber: &Subscriber,
        rows: Option<&[Subscription]>,
    ) -> BrainResult<SubscriptionsView> {
        let declared = self.declared.load().await?;
        let held = self.held_of(subscriber).await;
        let subscribers = inherited(subscriber, held.as_ref());
        let read;
        let rows = match rows {
            Some(rows) => rows,
            None => {
                read = self.repos.subscriptions.list_for(&subscribers).await?;
                read.as_slice()
            },
        };
        Ok(SubscriptionsView {
            subject: subscriber.clone(),
            topics: topic_views_from(&subscribers, &declared.topics, held.as_ref(), rows),
        })
    }

    pub async fn subscriptions(
        &self,
        caller: &BrainCaller,
        subscriber: &Subscriber,
    ) -> BrainResult<SubscriptionsView> {
        may_manage(caller, subscriber)?;
        self.subscriptions_of(subscriber, None).await
    }

    pub async fn set_subscription(
        &self,
        caller: &BrainCaller,
        write: &SubscriptionWrite,
    ) -> BrainResult<SubscriptionsView> {
        may_manage(caller, &write.subject)?;
        let declared = self.declared.load().await?;
        if !declared.topics.iter().any(|decl| decl.id == write.topic) {
            return Err(BrainError::Conflict {
                reason: format!("topic {} is not declared", write.topic),
            });
        }
        let repo = &self.repos.subscriptions;
        match write.state.stored() {
            Some(state) => {
                repo.set(&write.subject, &write.topic, state, &caller.user_id)
                    .await?;
            },
            None => {
                repo.clear(&write.subject, &write.topic).await?;
            },
        }
        tracing::info!(
            subject = %write.subject,
            topic = %write.topic,
            state = ?write.state,
            actor = %caller.user_id,
            "Brain subscription changed"
        );
        self.subscriptions(caller, &write.subject).await
    }

    pub async fn audiences(&self, caller: &BrainCaller) -> BrainResult<Vec<AudienceView>> {
        let since = Utc::now() - Duration::days(GIVEN_WINDOW_DAYS);
        let repo = &self.repos.subscriptions;
        let mut given: BTreeMap<Subscriber, u64> = repo
            .list_given_since(since)
            .await?
            .into_iter()
            .map(|(user, count)| (Subscriber::user(&user), count))
            .collect();
        given.extend(
            repo.list_agent_given_since(since)
                .await?
                .into_iter()
                .map(|(agent, count)| (Subscriber::new(SubscriberKind::Agent, agent), count)),
        );
        let rows = repo.list_all().await?;
        let mut subjects: Vec<Subscriber> = given
            .keys()
            .cloned()
            .chain(rows.iter().map(|row| row.subscriber.clone()))
            .filter(|s| matches!(s.kind, SubscriberKind::User | SubscriberKind::Agent))
            .collect();
        subjects.sort();
        subjects.dedup();
        if !caller.is_admin() {
            subjects = vec![Subscriber::user(&caller.user_id)];
        }
        let mut views = Vec::with_capacity(subjects.len());
        for subject in subjects {
            let view = self.subscriptions_of(&subject, Some(&rows)).await?;
            let count = |state| {
                rows.iter()
                    .filter(|row| row.subscriber == subject && row.state == state)
                    .count()
            };
            let on = view
                .topics
                .iter()
                .filter(|topic| topic.state == TopicState::On)
                .count();
            views.push(AudienceView {
                name: subject.id.clone(),
                kind: match subject.kind {
                    SubscriberKind::Agent => AudienceKind::Agent,
                    _ => AudienceKind::Person,
                },
                role: None,
                topics: u32::try_from(on).unwrap_or(u32::MAX),
                chosen: u32::try_from(count(SubscriptionState::Subscribed)).unwrap_or(u32::MAX),
                muted: u32::try_from(count(SubscriptionState::Muted)).unwrap_or(u32::MAX),
                given_30d: given.get(&subject).copied().unwrap_or(0),
                subject,
            });
        }
        Ok(views)
    }
}
