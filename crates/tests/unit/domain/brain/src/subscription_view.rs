use systemprompt_brain::recall::held::HeldKeys;
use systemprompt_brain::service::subscription_view::{origin_of, topic_views, topic_views_from};
use systemprompt_models::brain::{
    Granularity, Subscriber, Subscription, SubscriptionOrigin, SubscriptionState, TopicDecl,
    TopicState,
};
use systemprompt_models::notifications::AudienceSubject;

use crate::fixtures::{at, topic};
use crate::recall_fixtures::uid;

fn decl(id: &str, audience: Vec<AudienceSubject>) -> TopicDecl {
    TopicDecl {
        id: topic(id),
        name: id.to_owned(),
        description: None,
        audience,
        granularity: Granularity::default(),
    }
}

fn sub(raw: &str) -> Subscriber {
    raw.parse().expect("subscriber")
}

fn held(keys: &[&str]) -> HeldKeys {
    HeldKeys {
        keys: keys.iter().map(|k| (*k).to_owned()).collect(),
        enumerated: Vec::new(),
    }
}

#[test]
fn a_held_role_gives_role_origin_and_a_held_dimension_project_origin() {
    let ana = sub("user:ana");
    let keys = held(&["project:apollo", "role:lead"]);
    let by_role = decl("pricing", vec![AudienceSubject::Role("lead".to_owned())]);
    let by_project = decl(
        "delivery",
        vec![AudienceSubject::Dimension {
            kind: "project".to_owned(),
            value: "apollo".to_owned(),
        }],
    );
    let elsewhere = decl("hiring", vec![AudienceSubject::Role("hr".to_owned())]);
    assert_eq!(
        origin_of(&ana, &by_role, Some(&keys)),
        Some(SubscriptionOrigin::Role)
    );
    assert_eq!(
        origin_of(&ana, &by_project, Some(&keys)),
        Some(SubscriptionOrigin::Project)
    );
    assert_eq!(origin_of(&ana, &elsewhere, Some(&keys)), None);
    assert_eq!(
        origin_of(
            &sub("agent:bot"),
            &decl("all", vec![AudienceSubject::Everyone]),
            None
        ),
        Some(SubscriptionOrigin::Role)
    );
}

#[test]
fn rows_add_chosen_topics_and_mute_inherited_ones() {
    let ana = sub("user:ana");
    let topics = vec![
        decl("pricing", vec![AudienceSubject::Everyone]),
        decl("hiring", vec![AudienceSubject::Role("hr".to_owned())]),
        decl("legal", vec![AudienceSubject::Role("hr".to_owned())]),
    ];
    let row = |id: &str, state| Subscription {
        subscriber: ana.clone(),
        topic: topic(id),
        state,
        set_by: uid("ana"),
        set_at: at(1_700_000_000),
    };
    let rows = vec![
        row("pricing", SubscriptionState::Muted),
        row("hiring", SubscriptionState::Subscribed),
    ];
    let views = topic_views(&ana, &topics, Some(&held(&[])), &rows);
    assert_eq!(views.len(), 2);
    assert_eq!(views[0].state, TopicState::Muted);
    assert_eq!(views[0].origin, SubscriptionOrigin::Role);
    assert_eq!(views[1].state, TopicState::On);
    assert_eq!(views[1].origin, SubscriptionOrigin::Chosen);
}

#[test]
fn a_role_row_decides_a_topic_the_user_has_no_row_for() {
    let ana = sub("user:ana");
    let lead = sub("role:lead");
    let topics = vec![
        decl("pricing", vec![AudienceSubject::Everyone]),
        decl("hiring", vec![AudienceSubject::Role("hr".to_owned())]),
    ];
    let row = |who: &Subscriber, id: &str, state| Subscription {
        subscriber: who.clone(),
        topic: topic(id),
        state,
        set_by: uid("admin"),
        set_at: at(1_700_000_000),
    };
    let rows = vec![
        row(&lead, "pricing", SubscriptionState::Muted),
        row(&ana, "pricing", SubscriptionState::Subscribed),
        row(&lead, "hiring", SubscriptionState::Subscribed),
    ];
    let views = topic_views_from(&[ana, lead], &topics, Some(&held(&["role:lead"])), &rows);
    assert_eq!(views.len(), 2);
    assert_eq!(views[0].state, TopicState::On);
    assert_eq!(views[0].origin, SubscriptionOrigin::Role);
    assert_eq!(views[1].topic, topic("hiring"));
    assert_eq!(views[1].origin, SubscriptionOrigin::Role);
}
