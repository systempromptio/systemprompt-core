//! A topic's subscribers: the audience's users, roles and projects with
//! their origins, stored rows as chosen or muted, and the non-admin cut to
//! the caller and the roles and projects they hold.

use systemprompt_brain::recall::held::HeldKeys;
use systemprompt_brain::service::topic_subscribers::{held_subscribers, topic_subscribers};
use systemprompt_identifiers::UserId;
use systemprompt_models::brain::{
    Granularity, Subscriber, Subscription, SubscriptionOrigin, SubscriptionState, TopicDecl,
    TopicSubscriberKind,
};
use systemprompt_models::notifications::AudienceSubject;

use crate::fixtures::{at, topic};
use crate::recall_fixtures::uid;

fn sub(raw: &str) -> Subscriber {
    raw.parse().expect("subscriber")
}

fn pricing() -> TopicDecl {
    TopicDecl {
        id: topic("pricing"),
        name: "Pricing".to_owned(),
        description: None,
        audience: vec![
            AudienceSubject::Role("lead".to_owned()),
            AudienceSubject::User(UserId::new("ana")),
            AudienceSubject::Dimension {
                kind: "project".to_owned(),
                value: "apollo".to_owned(),
            },
            AudienceSubject::Everyone,
        ],
        granularity: Granularity::default(),
    }
}

fn row(who: &str, id: &str, state: SubscriptionState) -> Subscription {
    Subscription {
        subscriber: sub(who),
        topic: topic(id),
        state,
        set_by: uid("admin"),
        set_at: at(1_700_000_000),
    }
}

#[test]
fn the_audience_and_the_rows_make_the_subscribers() {
    let rows = vec![
        row("user:ana", "pricing", SubscriptionState::Muted),
        row("agent:bot", "pricing", SubscriptionState::Subscribed),
        row("user:ben", "hiring", SubscriptionState::Subscribed),
    ];
    let all = topic_subscribers(&pricing(), &rows);
    let seen: Vec<(String, SubscriptionOrigin, bool)> = all
        .iter()
        .map(|e| (e.subject.to_string(), e.origin, e.muted))
        .collect();
    assert_eq!(
        seen,
        vec![
            ("user:ana".to_owned(), SubscriptionOrigin::Role, true),
            ("agent:bot".to_owned(), SubscriptionOrigin::Chosen, false),
            ("role:lead".to_owned(), SubscriptionOrigin::Role, false),
            (
                "project:apollo".to_owned(),
                SubscriptionOrigin::Project,
                false
            ),
        ]
    );
    assert_eq!(all[1].kind, TopicSubscriberKind::Agent);
    assert_eq!(all[0].kind, TopicSubscriberKind::Person);
    assert_eq!(all[2].name, "lead");
}

#[test]
fn a_non_admin_sees_only_themselves_and_what_they_hold() {
    let rows = vec![row("agent:bot", "pricing", SubscriptionState::Subscribed)];
    let held = HeldKeys {
        keys: vec![
            "org".to_owned(),
            "role:lead".to_owned(),
            "user:ben".to_owned(),
        ],
        enumerated: Vec::new(),
    };
    let kept: Vec<String> = held_subscribers(topic_subscribers(&pricing(), &rows), &held)
        .into_iter()
        .map(|e| e.subject.to_string())
        .collect();
    assert_eq!(kept, vec!["role:lead".to_owned()]);
}

#[test]
fn the_view_serialises_to_the_wire_contract() {
    let entries = topic_subscribers(&pricing(), &[]);
    let json = serde_json::to_value(&entries[0]).expect("json");
    assert_eq!(
        json,
        serde_json::json!({
            "subject": "user:ana",
            "name": "ana",
            "kind": "person",
            "origin": "role",
            "muted": false,
        })
    );
}
