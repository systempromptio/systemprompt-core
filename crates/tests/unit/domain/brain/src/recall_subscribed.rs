use systemprompt_brain::recall::held::HeldKeys;
use systemprompt_brain::recall::subscribed::{
    Priority, SUBSCRIBED_WEIGHT, TopicPriority, subscribers_of,
};
use systemprompt_extension::brain::WithheldSummary;
use systemprompt_identifiers::AgentName;
use systemprompt_models::auth::RequestActor;
use systemprompt_models::brain::{
    Subscriber, SubscriberKind, Subscription, SubscriptionState, WithheldReason,
};

use crate::fixtures::{at, topic};
use crate::recall_fixtures::{brain_fact, principal, scored, uid, with_topic};

fn row(subscriber: &str, topic_id: &str, state: SubscriptionState) -> Subscription {
    Subscription {
        subscriber: subscriber.parse().expect("subscriber"),
        topic: topic(topic_id),
        state,
        set_by: uid("admin"),
        set_at: at(1_700_000_000),
    }
}

fn held(keys: &[&str]) -> HeldKeys {
    HeldKeys {
        keys: keys.iter().map(|k| (*k).to_owned()).collect(),
        enumerated: Vec::new(),
    }
}

#[test]
fn subscribers_run_user_agent_project_then_held_roles() {
    let mut asking = principal("ana", Some("apollo"));
    asking.actor = RequestActor::Agent {
        name: AgentName::new("sales_bot"),
        attended: true,
    };
    let subscribers = subscribers_of(&asking, &held(&["org", "role:lead", "user:ana"]));
    assert_eq!(
        subscribers,
        vec![
            Subscriber::new(SubscriberKind::User, "ana"),
            Subscriber::new(SubscriberKind::Agent, "sales_bot"),
            Subscriber::new(SubscriberKind::Project, "apollo"),
            Subscriber::new(SubscriberKind::Role, "lead"),
        ]
    );
}

#[test]
fn the_most_specific_subscriber_decides_a_topic() {
    let subscribers = subscribers_of(&principal("ana", None), &held(&["role:lead"]));
    let rows = vec![
        row("role:lead", "pricing", SubscriptionState::Muted),
        row("user:ana", "pricing", SubscriptionState::Subscribed),
        row("role:lead", "hiring", SubscriptionState::Muted),
        row("user:bob", "legal", SubscriptionState::Muted),
    ];
    let priority = TopicPriority::resolve(&subscribers, &rows);
    assert_eq!(
        priority.state(&topic("pricing")),
        Some(SubscriptionState::Subscribed)
    );
    assert_eq!(
        priority.state(&topic("hiring")),
        Some(SubscriptionState::Muted)
    );
    assert_eq!(priority.state(&topic("legal")), None);
}

#[test]
fn a_subscribed_topic_wins_over_a_muted_one_on_the_same_fact() {
    let subscribers = subscribers_of(&principal("ana", None), &held(&[]));
    let rows = vec![
        row("user:ana", "pricing", SubscriptionState::Subscribed),
        row("user:ana", "hiring", SubscriptionState::Muted),
    ];
    let priority = TopicPriority::resolve(&subscribers, &rows);
    let both = with_topic(with_topic(brain_fact(1, "deal"), "hiring"), "pricing");
    assert_eq!(priority.of(&both), Priority::Raised);
    assert_eq!(
        priority.of(&with_topic(brain_fact(2, "deal"), "hiring")),
        Priority::Muted
    );
    assert_eq!(priority.of(&brain_fact(3, "deal")), Priority::Neutral);
}

#[test]
fn apply_raises_subscribed_withholds_muted_and_adds_nothing() {
    let subscribers = subscribers_of(&principal("ana", None), &held(&[]));
    let rows = vec![
        row("user:ana", "pricing", SubscriptionState::Subscribed),
        row("user:ana", "hiring", SubscriptionState::Muted),
    ];
    let priority = TopicPriority::resolve(&subscribers, &rows);
    let visible = vec![
        scored(with_topic(brain_fact(1, "deal"), "pricing"), 0.2),
        scored(with_topic(brain_fact(2, "deal"), "hiring"), 0.9),
        scored(brain_fact(3, "deal"), 0.4),
    ];
    let mut withheld = WithheldSummary::default();
    let kept = priority.apply(visible, &mut withheld);
    assert_eq!(kept.len(), 2);
    assert!((kept[0].score - 0.2 * (1.0 + SUBSCRIBED_WEIGHT)).abs() < 1e-9);
    assert!((kept[1].score - 0.4).abs() < 1e-9);
    assert_eq!(withheld.by_reason.get(&WithheldReason::Muted), Some(&1));
}

#[test]
fn no_rows_leaves_the_visible_facts_untouched() {
    let visible = vec![scored(brain_fact(1, "deal"), 0.3)];
    let mut withheld = WithheldSummary::default();
    let kept = TopicPriority::default().apply(visible.clone(), &mut withheld);
    assert_eq!(kept, visible);
    assert!(withheld.by_reason.is_empty());
}
