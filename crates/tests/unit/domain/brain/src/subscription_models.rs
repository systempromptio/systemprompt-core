use systemprompt_models::brain::{
    Subscriber, SubscriberKind, SubscriptionChange, SubscriptionState, SubscriptionWrite,
};

#[test]
fn a_subscriber_round_trips_through_its_wire_form() {
    let agent: Subscriber = "agent:sales_bot".parse().expect("parses");
    assert_eq!(agent, Subscriber::new(SubscriberKind::Agent, "sales_bot"));
    assert_eq!(agent.to_string(), "agent:sales_bot");
    let user: Subscriber = "user:u-1:x".parse().expect("the id keeps its colons");
    assert_eq!(user.id, "u-1:x");
}

#[test]
fn a_subscriber_without_a_known_kind_or_an_id_is_refused() {
    assert!("team:x".parse::<Subscriber>().is_err());
    assert!("user:".parse::<Subscriber>().is_err());
    assert!("user".parse::<Subscriber>().is_err());
}

#[test]
fn a_write_reads_the_three_states_and_default_stores_nothing() {
    let write: SubscriptionWrite =
        serde_json::from_str(r#"{"subject":"role:sales","topic":"pricing","state":"default"}"#)
            .expect("parses");
    assert_eq!(write.state, SubscriptionChange::Default);
    assert_eq!(write.state.stored(), None);
    assert_eq!(
        SubscriptionChange::Muted.stored(),
        Some(SubscriptionState::Muted)
    );
    assert!(
        serde_json::from_str::<SubscriptionWrite>(
            r#"{"subject":"user:a","topic":"t","state":"on","extra":1}"#
        )
        .is_err()
    );
}
