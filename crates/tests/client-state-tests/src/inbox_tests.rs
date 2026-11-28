//! Scenarios 15 and 18: one live push token per device, and a notification
//! id resolved to its run, approval or document.

use systemprompt_harness::client::inbox::{Destination, Inbox, InboxAction, PushRegistration};
use systemprompt_identifiers::{CallId, ContextId, DocumentId, NotificationId};
use systemprompt_models::devices::{AppIdentifier, DeviceClientInfo, DevicePlatform};
use systemprompt_models::notifications::{
    PushProvider, PushToken, RegisterPushTokenRequest, SubjectRef,
};
use systemprompt_scripted_instance::{Route, ScriptedInstance, TestUser};

use crate::fixture::{notification, requests_on, signed_in};

fn registration(token: &str) -> RegisterPushTokenRequest {
    RegisterPushTokenRequest {
        provider: PushProvider::Fcm,
        token: PushToken::try_new(token).unwrap(),
        client: DeviceClientInfo {
            platform: DevicePlatform::Android,
            os_version: "15".to_owned(),
            app_version: semver::Version::new(1, 0, 0),
            app_id: AppIdentifier::try_new("io.example.app").unwrap(),
        },
    }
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
        resolved.push(inbox.state().resolved.unwrap().destination);
    }
    inbox
        .act(InboxAction::Resolve(NotificationId::generate()))
        .await;

    assert_eq!(
        resolved,
        vec![
            Destination::Run(run),
            Destination::Approval(call),
            Destination::Document(document),
            Destination::Feed,
        ]
    );
    assert_eq!(
        inbox.state().resolved.unwrap().destination,
        Destination::Unknown
    );
    assert_eq!(inbox.state().unread, 4);
    inbox
        .act(InboxAction::MarkRead(vec![plain.id.clone()]))
        .await;
    assert_eq!(inbox.state().unread, 3);
}
