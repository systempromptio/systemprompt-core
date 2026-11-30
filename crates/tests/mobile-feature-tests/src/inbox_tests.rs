//! The inbox: the feed and unread count, a notification resolved to where
//! it leads and cleared, a refused mark read naming its ids, one live push
//! token per device, and a token refused before it is sent.

use systemprompt_harness::client::inbox::Destination;
use systemprompt_harness::client::inbox::{MarkAction, Marking};
use systemprompt_identifiers::{CallId, NotificationId};
use systemprompt_mobile::{
    FeatureFault, FeaturePhase, MarkFault, PushState, PushTokenRefusal, ResolutionOutcome,
};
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
    let answered = inbox.resolve(held.id.clone()).await.unwrap();

    let state = inbox.state();
    assert_eq!(state.phase, FeaturePhase::Content);
    assert_eq!(state.notifications.len(), 1);
    assert_eq!(state.unread, 1);
    assert_eq!(state.resolved, Some(answered.clone()));
    assert_eq!(answered.notification, held.id);
    assert_eq!(
        answered.outcome,
        ResolutionOutcome::Leads {
            destination: Destination::Approval(call),
        }
    );
    inbox.clear_resolution(held.id.clone()).await.unwrap();
    assert_eq!(inbox.state().resolved, None);
}

#[tokio::test]
async fn a_refused_mark_read_is_an_action_fault_naming_its_ids() {
    let held = notification(&CallId::generate());
    let instance = ScriptedInstance::builder()
        .notification(held.clone())
        .refuse_mark_read()
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let inbox = phone.app.inbox().unwrap();

    inbox.refresh().await.unwrap();
    inbox.mark_read(vec![held.id.clone()]).await.unwrap();

    let state = inbox.state();
    assert!(state.marking.is_empty());
    assert_eq!(state.unread, 1);
    let Some(MarkFault { marking, fault }) = state.action_fault else {
        panic!("expected the refused mark read to be the action fault");
    };
    assert_eq!(
        marking,
        Marking {
            action: MarkAction::Read,
            ids: vec![held.id],
        }
    );
    assert!(matches!(fault, FeatureFault::Forbidden { .. }));
}

#[tokio::test]
async fn a_refused_push_token_is_a_push_state_not_an_error() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let inbox = phone.app.inbox().unwrap();

    inbox
        .register_push_token(PushProvider::Fcm, String::new())
        .await
        .unwrap();

    assert_eq!(
        inbox.state().push,
        PushState::Refused {
            refusal: PushTokenRefusal::Empty,
        }
    );
    assert_eq!(instance.live_push_tokens(), 0);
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
