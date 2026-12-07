//! Who a declared topic reaches: every subject its audience names (a user or
//! role with origin `role`, a `project` dimension with origin `project`;
//! `everyone` and other dimensions name no subscriber) and every subject
//! holding a stored row for it (origin `chosen` unless the audience already
//! names it), each muted when its row says so. An admin reads them all;
//! anyone else reads only the entries that are themselves or a role or
//! project they hold, never an agent. A subscriber's name is its id; the
//! caller resolves display names.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::TopicId;
use systemprompt_models::brain::{
    Subscriber, SubscriberKind, Subscription, SubscriptionOrigin, SubscriptionState, TopicDecl,
    TopicSubscriberView, TopicSubscribersView,
};
use systemprompt_models::notifications::AudienceSubject;

use super::{BrainCaller, BrainService};
use crate::error::{BrainError, BrainResult};
use crate::recall::held::{self, HeldKeys};

const PROJECT_DIMENSION: &str = "project";

fn declared_subscriber(subject: &AudienceSubject) -> Option<(Subscriber, SubscriptionOrigin)> {
    match subject {
        AudienceSubject::User(user) => Some((Subscriber::user(user), SubscriptionOrigin::Role)),
        AudienceSubject::Role(role) => Some((
            Subscriber::new(SubscriberKind::Role, role.clone()),
            SubscriptionOrigin::Role,
        )),
        AudienceSubject::Dimension { kind, value } if kind == PROJECT_DIMENSION => Some((
            Subscriber::new(SubscriberKind::Project, value.clone()),
            SubscriptionOrigin::Project,
        )),
        AudienceSubject::Dimension { .. } | AudienceSubject::Everyone => None,
    }
}

fn entry(subject: Subscriber, origin: SubscriptionOrigin) -> TopicSubscriberView {
    TopicSubscriberView {
        name: subject.id.clone(),
        kind: subject.kind.into(),
        subject,
        origin,
        muted: false,
    }
}

#[must_use]
pub fn topic_subscribers(decl: &TopicDecl, rows: &[Subscription]) -> Vec<TopicSubscriberView> {
    let mut entries: Vec<TopicSubscriberView> = Vec::new();
    for (subject, origin) in decl.audience.iter().filter_map(declared_subscriber) {
        if !entries.iter().any(|e| e.subject == subject) {
            entries.push(entry(subject, origin));
        }
    }
    for row in rows.iter().filter(|row| row.topic == decl.id) {
        let muted = row.state == SubscriptionState::Muted;
        match entries.iter_mut().find(|e| e.subject == row.subscriber) {
            Some(found) => found.muted = muted,
            None => {
                let mut added = entry(row.subscriber.clone(), SubscriptionOrigin::Chosen);
                added.muted = muted;
                entries.push(added);
            },
        }
    }
    entries.sort_by(|a, b| a.subject.cmp(&b.subject));
    entries
}

#[must_use]
pub fn held_subscribers(
    entries: Vec<TopicSubscriberView>,
    held: &HeldKeys,
) -> Vec<TopicSubscriberView> {
    entries
        .into_iter()
        .filter(|e| e.subject.kind != SubscriberKind::Agent)
        .filter(|e| held.keys.binary_search(&e.subject.to_string()).is_ok())
        .collect()
}

impl BrainService {
    pub async fn topic_subscribers(
        &self,
        caller: &BrainCaller,
        topic: &TopicId,
    ) -> BrainResult<TopicSubscribersView> {
        let declared = self.declared.load().await?;
        let decl = declared
            .topics
            .iter()
            .find(|decl| &decl.id == topic)
            .ok_or_else(|| BrainError::TopicNotFound(topic.clone()))?;
        let rows = self.repos.subscriptions.list_for_topic(topic).await?;
        let entries = topic_subscribers(decl, &rows);
        let subscribers = if caller.is_admin() {
            entries
        } else {
            let held =
                held::build(&caller.user_id, caller.project.as_deref(), &self.audiences).await;
            held_subscribers(entries, &held)
        };
        Ok(TopicSubscribersView {
            topic: topic.clone(),
            subscribers,
        })
    }
}
