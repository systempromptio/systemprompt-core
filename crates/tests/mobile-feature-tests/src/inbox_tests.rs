//! The inbox: the feed and unread count, a notification resolved to where
//! it leads, and one live push token per device.

use systemprompt_harness::client::inbox::Destination;
use systemprompt_identifiers::{CallId, NotificationId};
use systemprompt_mobile::{FeaturePhase, PushState};
use systemprompt_models::notifications::{
    ActionPrompt, Attention, AttentionReason, DeliveryState, Notification, NotificationKind,
    PushProvider, SubjectRef,
};
use systemprompt_scripted_instance::{ScriptedInstance, TestUser};

use crate::fixture::{agent, signed_in};

fn notification(call: &CallId) -> Notification {
    let user = TestUser::default().user_id;
    let now = chrono::Utc::now();
    let kind = NotificationKind::new("approval.requested").unwrap();
    Notification {
        id: NotificationId::generate(),
        recipient: user.clone(),
        kind: kind.clone(),
        stream: None,
        actor: user.clone(),
        actor_is_agent: true,
        via_agent: Some(agent()),
        subjects: vec![SubjectRef::new("approval", call.as_str())],
        attention: Attention::Human,
        attention_reason: AttentionReason::Default,
        action: ActionPrompt {
            prompt: "Review the call".to_owned(),
            open_url: None,
            document_id: None,
            comment_id: None,
            kind,
            actor: user,
        },
        title: "An approval is waiting".to_owned(),
        body: String::new(),
        coalesce_count: 1,
        first_event_at: now,
        last_event_at: now,
        created_at: now,
        read_at: None,
        escalated_from: None,
        escalation_note: None,
        held_until: None,
        delivery_state: DeliveryState::Delivered,
    }
}

#[tokio::test]
async fn a_notification_is_listed_and_resolved_to_its_approval() {
    let call = CallId::generate();
    let held = notification(&call);
    let instance = ScriptedInstance::builder()
        .notification(held.clone())
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let inbox = phone.app.inbox().unwrap();

    inbox.refresh().await.unwrap();
    inbox.resolve(held.id.clone()).await.unwrap();

    let state = inbox.state();
    assert_eq!(state.phase, FeaturePhase::Content);
    assert_eq!(state.notifications.len(), 1);
    assert_eq!(state.unread, 1);
    let resolved = state.resolved.unwrap();
    assert_eq!(resolved.notification, held.id);
    assert_eq!(resolved.destination, Destination::Approval(call));
}

#[tokio::test]
async fn registering_again_replaces_the_one_live_push_token() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let inbox = phone.app.inbox().unwrap();

    inbox
        .register_push_token(PushProvider::Fcm, "token-a".to_owned())
        .await
        .unwrap();
    inbox
        .register_push_token(PushProvider::Fcm, "token-b".to_owned())
        .await
        .unwrap();

    assert!(matches!(inbox.state().push, PushState::Registered { .. }));
    assert_eq!(instance.live_push_tokens(), 1);
}
