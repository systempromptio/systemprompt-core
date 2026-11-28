//! Notifications, the push stub, push tokens, agents, uploads, pairing,
//! discovery's client floors, a changed signing key and credential refusal.

use reqwest::{Method, StatusCode};
use serde_json::Value;
use systemprompt_identifiers::{CallId, ContextId};
use systemprompt_identifiers::headers::DEVICE_FINGERPRINT;
use systemprompt_models::ApiPaths;
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::api::CollectionResponse;
use systemprompt_models::bridge::clients::{AndroidClient, AttachmentLimits, DiscoveryClients};
use systemprompt_models::bridge::instance::BridgeDiscovery;
use systemprompt_models::bridge::session::PubkeyResponse;
use systemprompt_models::devices::{AppIdentifier, DeviceClientInfo, DevicePlatform};
use systemprompt_models::documents::client::{
    DriveBlob, DriveUpload, DriveUploadPart, OpenUploadRequest,
};
use systemprompt_models::documents::content_hash;
use systemprompt_models::notifications::{
    APPROVAL_SUBJECT, NO_TARGET_ERROR_KEY, NotificationTarget, SESSION_SUBJECT, SubjectRef,
};
use systemprompt_models::notifications::{
    CollapseKey, NotificationPage, PushCategory, PushProvider, PushToken, PushTokenRegistration,
    PushTokenRevocation, RegisterPushTokenRequest,
};
use systemprompt_models::sessions::{ExecutionMode, SessionState};
use systemprompt_scripted_instance::{Route, ScriptedInstance, SessionScript};

use crate::mobile_fixture::{Phone, notification, route, summary};

#[tokio::test]
async fn a_push_is_recorded_only_while_no_foreground_stream_is_open() {
    let held = summary(ExecutionMode::Remote, SessionState::Running, 0);
    let context = held.context_id.as_str().to_owned();
    let instance = ScriptedInstance::builder()
        .session(SessionScript::new(held).hold_open())
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;
    let user = instance.user().user_id.clone();
    let key = CollapseKey::try_new("approval:1").unwrap();

    let background = notification(&user);
    let pushed = instance
        .raise(background.clone(), PushCategory::Approval, key.clone())
        .unwrap();
    assert_eq!(pushed.notification_id, background.id);
    assert_eq!(pushed.collapse_key, key);

    let open = phone
        .call(
            Method::GET,
            &route(ApiPaths::SESSION_STREAM_ROUTE, "context_id", &context),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(instance.open_streams(), 1);
    assert!(
        instance
            .raise(notification(&user), PushCategory::Notification, key)
            .is_none()
    );
    drop(open);

    assert_eq!(instance.pushes(), [pushed]);
    let feed: NotificationPage = phone
        .call(Method::GET, ApiPaths::NOTIFICATIONS)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(feed.notifications.len(), 2);
    assert_eq!(feed.unread, 2);
    assert!(
        instance
            .requests()
            .iter()
            .any(|record| record.route == Route::Notifications)
    );
}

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
async fn a_device_holds_one_live_push_token_and_revokes_it() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = Phone::sign_in(&instance).await;
    let register = |token: &'static str| {
        phone
            .call(Method::PUT, ApiPaths::NOTIFICATIONS_PUSH_TOKEN)
            .header(DEVICE_FINGERPRINT, "fp-1")
            .json(&registration(token))
            .send()
    };
    let first: PushTokenRegistration = register("token-a").await.unwrap().json().await.unwrap();
    let second: PushTokenRegistration = register("token-b").await.unwrap().json().await.unwrap();
    assert_eq!(first.device_id, second.device_id);
    assert_eq!(instance.live_push_tokens(), 1);
    assert_eq!(
        instance.push_token("fp-1").unwrap().token.expose(),
        "token-b"
    );

    let unnamed = phone
        .call(Method::PUT, ApiPaths::NOTIFICATIONS_PUSH_TOKEN)
        .json(&registration("token-c"))
        .send()
        .await
        .unwrap();
    assert_eq!(unnamed.status(), StatusCode::FORBIDDEN);

    let revoked: PushTokenRevocation = phone
        .call(Method::DELETE, ApiPaths::NOTIFICATIONS_PUSH_TOKEN)
        .header(DEVICE_FINGERPRINT, "fp-1")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(revoked.revoked);
    assert_eq!(instance.live_push_tokens(), 0);
}

fn upload(mime: &str, size: u64) -> OpenUploadRequest {
    OpenUploadRequest {
        name: "photo.png".to_owned(),
        mime: mime.to_owned(),
        size,
        sha256: "0".repeat(64),
    }
}

#[tokio::test]
async fn agents_are_listed_and_an_upload_is_opened_within_the_reported_limits() {
    let card = AgentCard::builder(
        "scripted-agent".to_owned(),
        "An agent".to_owned(),
        "http://127.0.0.1/agent".to_owned(),
        "1.0.0".to_owned(),
    )
    .build();
    let instance = ScriptedInstance::builder()
        .agent(card)
        .attachment_limits(AttachmentLimits {
            max_bytes: 8,
            allowed_types: vec!["image/*".to_owned()],
        })
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;
    let agents: CollectionResponse<AgentCard> = phone
        .call(Method::GET, ApiPaths::AGENTS_REGISTRY)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(agents.data[0].name, "scripted-agent");

    let opened = phone
        .call(Method::POST, ApiPaths::UPLOADS)
        .json(&upload("image/png", 5))
        .send()
        .await
        .unwrap();
    assert_eq!(opened.status(), StatusCode::CREATED);
    let held: DriveUpload = opened.json().await.unwrap();
    assert_eq!(held.size, 5);
    assert_eq!(held.missing_parts, [1]);
    let too_large = phone
        .call(Method::POST, ApiPaths::UPLOADS)
        .json(&upload("image/png", 9))
        .send()
        .await
        .unwrap();
    assert_eq!(too_large.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let wrong_type = phone
        .call(Method::POST, ApiPaths::UPLOADS)
        .json(&upload("application/zip", 5))
        .send()
        .await
        .unwrap();
    assert_eq!(wrong_type.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(instance.uploads(), [held]);

    let discovery: BridgeDiscovery = phone
        .call(Method::GET, ApiPaths::WELLKNOWN_BRIDGE)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(discovery.clients.attachments.unwrap().max_bytes, 8);
}

#[tokio::test]
async fn an_upload_completes_once_every_part_arrives_and_its_hash_matches() {
    let bytes = b"hello".to_vec();
    let instance = ScriptedInstance::builder()
        .attachment_limits(AttachmentLimits {
            max_bytes: 8,
            allowed_types: vec!["image/*".to_owned()],
        })
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;
    let open = |sha256: String| OpenUploadRequest {
        sha256,
        ..upload("image/png", 5)
    };
    let held: DriveUpload = phone
        .call(Method::POST, ApiPaths::UPLOADS)
        .json(&open(content_hash(&bytes).as_str().to_owned()))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = held.upload_id.as_str();
    let complete = route(ApiPaths::UPLOAD_COMPLETE_ROUTE, "upload_id", id);
    let early = phone.call(Method::POST, &complete).send().await.unwrap();
    assert_eq!(early.status(), StatusCode::CONFLICT);

    let part = route(ApiPaths::UPLOAD_PART_ROUTE, "upload_id", id).replace("{part}", "1");
    let short = phone
        .call(Method::PUT, &part)
        .body(b"hell".to_vec())
        .send()
        .await
        .unwrap();
    assert_eq!(short.status(), StatusCode::BAD_REQUEST);
    let stored: DriveUploadPart = phone
        .call(Method::PUT, &part)
        .body(bytes.clone())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(stored.size_bytes, 5);
    assert_eq!(stored.sha256, content_hash(&bytes).as_str());

    let blob: DriveBlob = phone
        .call(Method::POST, &complete)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(blob.blob_ref, content_hash(&bytes).as_str());
    assert_eq!(instance.uploads()[0].blob_ref.as_deref(), Some(blob.blob_ref.as_str()));

    let mismatched: DriveUpload = phone
        .call(Method::POST, ApiPaths::UPLOADS)
        .json(&open("0".repeat(64)))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = mismatched.upload_id.as_str();
    let part = route(ApiPaths::UPLOAD_PART_ROUTE, "upload_id", id).replace("{part}", "1");
    phone
        .call(Method::PUT, &part)
        .body(bytes)
        .send()
        .await
        .unwrap();
    let refused = phone
        .call(
            Method::POST,
            &route(ApiPaths::UPLOAD_COMPLETE_ROUTE, "upload_id", id),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn a_notification_opens_the_held_call_or_session_it_names() {
    let user = systemprompt_scripted_instance::TestUser::default().user_id;
    let call = CallId::new("call-target-1");
    let context = ContextId::generate();
    let mut approval = notification(&user);
    approval.subjects = vec![
        SubjectRef::new(APPROVAL_SUBJECT, call.as_str()),
        SubjectRef::new(SESSION_SUBJECT, context.as_str()),
    ];
    let bare = notification(&user);
    let instance = ScriptedInstance::builder()
        .notification(approval.clone())
        .notification(bare.clone())
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;
    let opened: NotificationTarget = phone
        .call(
            Method::GET,
            &route(
                ApiPaths::NOTIFICATION_TARGET_ROUTE,
                "notification_id",
                approval.id.as_str(),
            ),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        opened,
        NotificationTarget::Approval {
            call_id: call,
            context_id: context,
        }
    );
    let nothing = phone
        .call(
            Method::GET,
            &route(
                ApiPaths::NOTIFICATION_TARGET_ROUTE,
                "notification_id",
                bare.id.as_str(),
            ),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(nothing.status(), StatusCode::NOT_FOUND);
    let body: Value = nothing.json().await.unwrap();
    assert_eq!(body["error_key"], NO_TARGET_ERROR_KEY);
}

#[tokio::test]
async fn an_instance_with_no_attachment_limits_accepts_no_upload() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = Phone::sign_in(&instance).await;
    let refused = phone
        .call(Method::POST, ApiPaths::UPLOADS)
        .json(&upload("image/png", 1))
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert!(instance.uploads().is_empty());
}

#[tokio::test]
async fn pairing_floors_key_change_and_credential_refusal_are_switchable() {
    let floors = DiscoveryClients {
        ios: None,
        android: Some(AndroidClient::served_by_instance(
            AppIdentifier::try_new("io.example.app").unwrap(),
            Some(semver::Version::new(2, 0, 0)),
        )),
        attachments: None,
    };
    let instance = ScriptedInstance::builder()
        .pairing_code("PAIR-1234")
        .clients(floors.clone())
        .start()
        .await
        .unwrap();
    let client = reqwest::Client::new();
    let base = instance.base_url();

    let discovery: BridgeDiscovery = client
        .get(format!("{base}{}", ApiPaths::WELLKNOWN_BRIDGE))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(discovery.clients, floors);

    let exchange = |code: &'static str| {
        client
            .post(format!("{base}{}", ApiPaths::BRIDGE_AUTH_SESSION))
            .json(&serde_json::json!({ "code": code }))
            .send()
    };
    assert!(exchange("PAIR-1234").await.unwrap().status().is_success());
    assert_eq!(
        exchange("PAIR-1234").await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );

    let key = || async {
        client
            .get(format!("{base}{}", ApiPaths::BRIDGE_PUBKEY))
            .send()
            .await
            .unwrap()
            .json::<PubkeyResponse>()
            .await
            .unwrap()
            .pubkey
    };
    let before = key().await;
    instance.rotate_manifest_key();
    assert_ne!(key().await, before);

    let phone = Phone::sign_in(&instance).await;
    instance.refuse_credentials(true);
    let refused = phone
        .call(Method::GET, ApiPaths::SESSIONS)
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::UNAUTHORIZED);
    instance.refuse_credentials(false);
    let accepted = phone
        .call(Method::GET, ApiPaths::SESSIONS)
        .send()
        .await
        .unwrap();
    assert!(accepted.status().is_success());
}
