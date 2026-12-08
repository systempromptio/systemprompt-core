//! The topics a subscriber reaches and why.
//!
//! Read for the subscriptions view: a topic's declared audience gives it a
//! `role` origin (everyone, the user, or a role the subscriber holds) or a
//! `project` origin (a project or other dimension the subscriber holds); a
//! stored row with no such origin is `chosen`. A muted row turns any of them
//! `muted`. With several subscribers, most specific first, the first holding a
//! row for a topic decides it, as recall does, and a row inherited from a role
//! or project gives that origin.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::brain::{
    Subscriber, SubscriberKind, Subscription, SubscriptionOrigin, SubscriptionState, TopicDecl,
    TopicState, TopicSubscriptionView,
};
use systemprompt_models::notifications::AudienceSubject;

use crate::recall::held::HeldKeys;

const PROJECT_DIMENSION: &str = "project";

#[must_use]
pub fn origin_of(
    subscriber: &Subscriber,
    decl: &TopicDecl,
    held: Option<&HeldKeys>,
) -> Option<SubscriptionOrigin> {
    let mut origin = None;
    for subject in &decl.audience {
        let found = match (subject, subscriber.kind) {
            (AudienceSubject::Everyone, _) => Some(SubscriptionOrigin::Role),
            (AudienceSubject::User(user), SubscriberKind::User) => {
                (user.as_str() == subscriber.id).then_some(SubscriptionOrigin::Role)
            },
            (AudienceSubject::Role(role), SubscriberKind::Role) => {
                (role == &subscriber.id).then_some(SubscriptionOrigin::Role)
            },
            (AudienceSubject::Dimension { kind, value }, SubscriberKind::Project) => {
                (kind == PROJECT_DIMENSION && value == &subscriber.id)
                    .then_some(SubscriptionOrigin::Project)
            },
            (AudienceSubject::Role(_), SubscriberKind::User) => held
                .filter(|held| held.holds(subject))
                .map(|_| SubscriptionOrigin::Role),
            (AudienceSubject::Dimension { .. }, SubscriberKind::User) => held
                .filter(|held| held.holds(subject))
                .map(|_| SubscriptionOrigin::Project),
            _ => None,
        };
        match found {
            Some(SubscriptionOrigin::Role) => return Some(SubscriptionOrigin::Role),
            Some(other) => origin = Some(other),
            None => {},
        }
    }
    origin
}

#[must_use]
pub fn topic_views(
    subscriber: &Subscriber,
    topics: &[TopicDecl],
    held: Option<&HeldKeys>,
    rows: &[Subscription],
) -> Vec<TopicSubscriptionView> {
    topic_views_from(std::slice::from_ref(subscriber), topics, held, rows)
}

const fn inherited_origin(from: SubscriberKind) -> SubscriptionOrigin {
    match from {
        SubscriberKind::Project => SubscriptionOrigin::Project,
        _ => SubscriptionOrigin::Role,
    }
}

#[must_use]
pub fn topic_views_from(
    subscribers: &[Subscriber],
    topics: &[TopicDecl],
    held: Option<&HeldKeys>,
    rows: &[Subscription],
) -> Vec<TopicSubscriptionView> {
    let Some(subscriber) = subscribers.first() else {
        return Vec::new();
    };
    topics
        .iter()
        .filter_map(|decl| {
            let row = subscribers.iter().find_map(|wanted| {
                rows.iter()
                    .find(|row| &row.subscriber == wanted && row.topic == decl.id)
            });
            let origin = origin_of(subscriber, decl, held).or_else(|| {
                row.filter(|row| &row.subscriber != subscriber)
                    .map(|row| inherited_origin(row.subscriber.kind))
            });
            if origin.is_none() && row.is_none() {
                return None;
            }
            let state = match row.map(|row| row.state) {
                Some(SubscriptionState::Muted) => TopicState::Muted,
                _ => TopicState::On,
            };
            Some(TopicSubscriptionView {
                topic: decl.id.clone(),
                name: decl.name.clone(),
                state,
                origin: origin.unwrap_or(SubscriptionOrigin::Chosen),
            })
        })
        .collect()
}
