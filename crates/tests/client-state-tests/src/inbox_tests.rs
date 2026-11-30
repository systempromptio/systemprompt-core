//! Scenarios 15 and 18: one live push token per device, and a notification
//! id resolved to its run, approval or document; and the inbox's own
//! states: a resolution cleared or failed, a mark in flight and a refused
//! one naming their ids, a token refused before it is sent, a registration
//! the instance fails, and the feed read page by page.

use chrono::TimeDelta;
use systemprompt_harness::client::core::Fault;
use systemprompt_harness::client::inbox::{
    Destination, Inbox, InboxAction, MarkAction, MarkFault, Marking, PushRegistration,
    PushTokenOffer, ResolveOutcome,
};
use systemprompt_identifiers::{CallId, ContextId, DocumentId, NotificationId};
use systemprompt_models::devices::{AppIdentifier, DeviceClientInfo, DevicePlatform};
use systemprompt_models::notifications::{PushProvider, PushTokenError, SubjectRef};
use systemprompt_scripted_instance::{Route, ScriptedInstance, TestUser};

use crate::fixture::{Recorder, notification, requests_on, signed_in};

fn registration(token: &str) -> PushTokenOffer {
    PushTokenOffer {
        provider: PushProvider::Fcm,
        token: token.to_owned(),
        client: DeviceClientInfo {
            platform: DevicePlatform::Android,
            os_version: "15".to_owned(),
            app_version: semver::Version::new(1, 0, 0),
            app_id: AppIdentifier::try_new("io.example.app").unwrap(),
        },
    }
}

fn leads(inbox: &Inbox) -> ResolveOutcome {
    inbox.state().resolved.unwrap().outcome
}

#[tokio::test]
async fn scenario_15_a_changed_push_token_replaces_the_one_live_token() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let inbox = Inbox::new(&phone.context.clone()).unwrap();

    inbox
        .act(InboxAction::RegisterPushToken(registration("token-a")))
        .await;
    let first = inbox.state().push;
    inbox
        .act(InboxAction::RegisterPushToken(registration("token-b")))
        .await;
    let second = inbox.state().push;

    let (PushRegistration::Registered(a), PushRegistration::Registered(b)) = (first, second) else {
        panic!("expected both registrations to succeed");
    };
    assert_eq!(a.device_id, b.device_id);
    assert_eq!(instance.live_push_tokens(), 1);
    assert_eq!(requests_on(&instance, Route::PushToken).len(), 2);
}

#[tokio::test]
async fn scenario_18_a_notification_id_resolves_to_its_destination() {
    let user = TestUser::default().user_id;
    let run = ContextId::generate();
    let call = CallId::generate();
    let document = DocumentId::generate();
    let mut on_run = notification(&user);
    on_run.subjects = vec![SubjectRef::new("session", run.as_str())];
    let mut on_call = notification(&user);
    on_call.subjects = vec![SubjectRef::new("approval", call.as_str())];
    let mut on_document = notification(&user);
    on_document.action.document_id = Some(document.clone());
    let plain = notification(&user);
    let instance = ScriptedInstance::builder()
        .notification(on_run.clone())
        .notification(on_call.clone())
        .notification(on_document.clone())
        .notification(plain.clone())
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let inbox = Inbox::new(&phone.context).unwrap();

    let mut resolved = Vec::new();
    for id in [&on_run.id, &on_call.id, &on_document.id, &plain.id] {
        inbox.act(InboxAction::Resolve(id.clone())).await;
        resolved.push(leads(&inbox));
    }
    let unknown = inbox.resolve(NotificationId::generate()).await;

    assert_eq!(
        resolved,
        vec![
            ResolveOutcome::Leads(Destination::Run(run)),
            ResolveOutcome::Leads(Destination::Approval(call)),
            ResolveOutcome::Leads(Destination::Document(document)),
            ResolveOutcome::Leads(Destination::Feed),
        ]
    );
    assert_eq!(unknown.outcome, ResolveOutcome::Leads(Destination::Unknown));
    assert_eq!(inbox.state().resolved, Some(unknown));
    assert_eq!(inbox.state().unread, 4);
    inbox
        .act(InboxAction::MarkRead(vec![plain.id.clone()]))
        .await;
    assert_eq!(inbox.state().unread, 3);
}

#[tokio::test]
async fn a_resolution_is_cleared_by_its_own_id_only() {
    let user = TestUser::default().user_id;
    let held = notification(&user);
    let instance = ScriptedInstance::builder()
        .notification(held.clone())
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let inbox = Inbox::new(&phone.context).unwrap();

    inbox.act(InboxAction::Resolve(held.id.clone())).await;
    inbox
        .act(InboxAction::ClearResolution(NotificationId::generate()))
        .await;
    let kept = inbox.state().resolved;
    inbox
        .act(InboxAction::ClearResolution(held.id.clone()))
        .await;

    assert_eq!(
        kept.map(|resolution| resolution.notification),
        Some(held.id)
    );
    assert_eq!(inbox.state().resolved, None);
}

#[tokio::test]
async fn a_resolve_whose_feed_read_fails_is_carried_as_failed() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let inbox = Inbox::new(&phone.context).unwrap();
    instance.refuse_credentials(true);

    let resolution = inbox.resolve(NotificationId::generate()).await;

    assert!(matches!(resolution.outcome, ResolveOutcome::Failed(_)));
    assert_eq!(inbox.state().resolved, Some(resolution));
}

#[tokio::test]
async fn a_mark_in_flight_names_its_ids_and_action_until_answered() {
    let user = TestUser::default().user_id;
    let first = notification(&user);
    let second = notification(&user);
    let instance = ScriptedInstance::builder()
        .notification(first.clone())
        .notification(second.clone())
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let inbox = Inbox::new(&phone.context).unwrap();
    inbox.act(InboxAction::Refresh).await;
    let recorder = Recorder::of(inbox.cell());

    inbox
        .act(InboxAction::MarkSeen(vec![first.id.clone()]))
        .await;
    inbox
        .act(InboxAction::MarkRead(vec![first.id.clone()]))
        .await;
    inbox.act(InboxAction::MarkAllRead).await;

    let seen = Marking {
        action: MarkAction::Seen,
        ids: vec![first.id.clone()],
    };
    let read = Marking {
        action: MarkAction::Read,
        ids: vec![first.id.clone()],
    };
    let all = Marking {
        action: MarkAction::AllRead,
        ids: vec![second.id.clone()],
    };
    recorder.assert_passes(&[
        ("seen in flight", &|state| {
            state.marking == vec![seen.clone()]
        }),
        ("seen answered", &|state| state.marking.is_empty()),
        ("read in flight", &|state| {
            state.marking == vec![read.clone()]
        }),
        ("read answered", &|state| {
            state.marking.is_empty() && state.unread == 1
        }),
        ("all read in flight", &|state| {
            state.marking == vec![all.clone()]
        }),
        ("all read answered", &|state| {
            state.marking.is_empty() && state.unread == 0
        }),
    ]);
    assert_eq!(inbox.state().action_fault, None);
}

#[tokio::test]
async fn a_refused_mark_read_names_its_ids_and_changes_nothing() {
    let user = TestUser::default().user_id;
    let held = notification(&user);
    let instance = ScriptedInstance::builder()
        .notification(held.clone())
        .refuse_mark_read()
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let inbox = Inbox::new(&phone.context).unwrap();
    inbox.act(InboxAction::Refresh).await;

    inbox
        .act(InboxAction::MarkRead(vec![held.id.clone()]))
        .await;

    let state = inbox.state();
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
    assert!(matches!(fault, Fault::Forbidden { .. }));
    assert!(state.marking.is_empty());
    assert_eq!(state.unread, 1);
    assert!(state.notifications[0].read_at.is_none());
}

#[tokio::test]
async fn a_token_the_contract_refuses_is_reported_and_never_sent() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let inbox = Inbox::new(&phone.context).unwrap();

    inbox
        .act(InboxAction::RegisterPushToken(registration("")))
        .await;
    let empty = inbox.state().push;
    inbox
        .act(InboxAction::RegisterPushToken(registration("not a token")))
        .await;

    assert_eq!(empty, PushRegistration::Refused(PushTokenError::Empty));
    assert_eq!(
        inbox.state().push,
        PushRegistration::Refused(PushTokenError::InvalidCharacter)
    );
    assert!(requests_on(&instance, Route::PushToken).is_empty());
}

#[tokio::test]
async fn a_registration_the_instance_fails_is_reported_as_failed() {
    let instance = ScriptedInstance::builder()
        .refuse_push_registration()
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let inbox = Inbox::new(&phone.context).unwrap();

    inbox
        .act(InboxAction::RegisterPushToken(registration("token-a")))
        .await;

    assert!(matches!(inbox.state().push, PushRegistration::Failed(_)));
    assert_eq!(instance.live_push_tokens(), 0);
}

#[tokio::test]
async fn the_feed_is_read_page_by_page_newest_first() {
    let user = TestUser::default().user_id;
    let mut builder = ScriptedInstance::builder();
    let mut held = Vec::new();
    for age in 0..55 {
        let mut item = notification(&user);
        item.created_at -= TimeDelta::minutes(age);
        held.push(item.id.clone());
        builder = builder.notification(item);
    }
    let instance = builder.start().await.unwrap();
    let phone = signed_in(&instance).await;
    let inbox = Inbox::new(&phone.context).unwrap();

    inbox.act(InboxAction::Refresh).await;
    let first = inbox.state();
    inbox.act(InboxAction::NextPage).await;
    let all = inbox.state();

    assert_eq!(first.notifications.len(), 50);
    assert!(first.next_cursor.is_some());
    assert_eq!(all.next_cursor, None);
    assert_eq!(
        all.notifications
            .iter()
            .map(|item| item.id.clone())
            .collect::<Vec<_>>(),
        held
    );
    assert_eq!(all.unread, 55);
}
