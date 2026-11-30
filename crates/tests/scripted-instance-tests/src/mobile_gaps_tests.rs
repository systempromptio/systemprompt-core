//! The notification feed paged by `limit` and `since`, a mark read and a
//! push registration a script refuses, and a scripted document listed under
//! the id its read answers, each also loaded from a phone script.

use reqwest::{Method, StatusCode};
use serde_json::Value;
use systemprompt_identifiers::headers::DEVICE_FINGERPRINT;
use systemprompt_models::ApiPaths;
use systemprompt_models::devices::{AppIdentifier, DeviceClientInfo, DevicePlatform};
use systemprompt_models::documents::client::{DriveDetail, DriveListing};
use systemprompt_models::notifications::{
    MarkRead, NotificationPage, PushProvider, PushToken, RegisterPushTokenRequest,
};
use systemprompt_scripted_instance::{DocumentScript, PhoneScript, ScriptedInstance, TestUser};

use crate::mobile_fixture::{Phone, document, notification, route};

async fn error_key(response: reqwest::Response) -> Option<String> {
    let body: Value = response.json().await.unwrap();
    body.get("error_key")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

#[tokio::test]
async fn the_feed_is_paged_by_limit_and_continued_from_since() {
    let owner = TestUser::default().user_id;
    let mut builder = ScriptedInstance::builder();
    let mut held = Vec::new();
    for age in 0..5 {
        let mut item = notification(&owner);
        item.created_at -= chrono::TimeDelta::minutes(age);
        held.push(item.id.clone());
        builder = builder.notification(item);
    }
    let instance = builder.start().await.unwrap();
    let phone = Phone::sign_in(&instance).await;

    let mut read = Vec::new();
    let mut since: Option<String> = None;
    let mut pages = 0;
    loop {
        let mut query = vec![("limit".to_owned(), "2".to_owned())];
        if let Some(cursor) = &since {
            query.push(("since".to_owned(), cursor.clone()));
        }
        let page: NotificationPage = phone
            .call(Method::GET, ApiPaths::NOTIFICATIONS)
            .query(&query)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        pages += 1;
        assert!(page.notifications.len() <= 2);
        assert_eq!(page.unread, 5);
        read.extend(page.notifications.into_iter().map(|item| item.id));
        match page.next_cursor {
            Some(cursor) => since = Some(cursor.to_string()),
            None => break,
        }
    }

    assert_eq!(pages, 3);
    assert_eq!(read, held);
}

#[tokio::test]
async fn a_scripted_refusal_of_mark_read_changes_nothing() {
    let owner = TestUser::default().user_id;
    let held = notification(&owner);
    let script = PhoneScript::from_json(r#"{ "refuse_mark_read": true }"#).unwrap();
    let instance = ScriptedInstance::builder()
        .notification(held.clone())
        .phone_script(script)
        .unwrap()
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let refused = phone
        .call(Method::POST, ApiPaths::NOTIFICATIONS_READ)
        .json(&MarkRead {
            ids: vec![held.id.clone()],
            all: false,
        })
        .send()
        .await
        .unwrap();

    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        error_key(refused).await.as_deref(),
        Some("mark_read_refused")
    );
    assert!(instance.notifications()[0].read_at.is_none());
}

#[tokio::test]
async fn a_scripted_push_registration_failure_registers_nothing() {
    let script = PhoneScript::from_json(r#"{ "refuse_push_registration": true }"#).unwrap();
    let instance = ScriptedInstance::builder()
        .phone_script(script)
        .unwrap()
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let failed = phone
        .call(Method::PUT, ApiPaths::NOTIFICATIONS_PUSH_TOKEN)
        .header(DEVICE_FINGERPRINT, "fp-1")
        .json(&RegisterPushTokenRequest {
            provider: PushProvider::Fcm,
            token: PushToken::try_new("token-a").unwrap(),
            client: DeviceClientInfo {
                platform: DevicePlatform::Android,
                os_version: "15".to_owned(),
                app_version: semver::Version::new(1, 0, 0),
                app_id: AppIdentifier::try_new("io.example.app").unwrap(),
            },
        })
        .send()
        .await
        .unwrap();

    assert_eq!(failed.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        error_key(failed).await.as_deref(),
        Some("push_registration_failed")
    );
    assert_eq!(instance.live_push_tokens(), 0);
}

#[tokio::test]
async fn a_scripted_document_is_listed_under_the_id_its_read_answers() {
    let owner = TestUser::default().user_id;
    let detail = document(&owner);
    let instance = ScriptedInstance::builder()
        .phone_document(DocumentScript::new(detail.clone()))
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let listing: DriveListing = phone
        .call(Method::GET, ApiPaths::DOCUMENTS)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let listed = &listing.documents[0];
    let read: DriveDetail = phone
        .call(
            Method::GET,
            &route(ApiPaths::DOCUMENT_ROUTE, "document_id", listed.id.as_str()),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    assert_eq!(listing.documents.len(), 1);
    assert_eq!(read, detail);
    assert_eq!(*listed, detail.document);
    assert!(instance.unscripted_requests().is_empty());
}

#[tokio::test]
async fn a_document_seeded_by_path_is_read_under_its_listed_id() {
    let instance = ScriptedInstance::builder()
        .document("notes/plan.md", b"# Plan".to_vec())
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let listing: DriveListing = phone
        .call(Method::GET, ApiPaths::DOCUMENTS)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let listed = listing.documents[0].clone();
    let read: DriveDetail = phone
        .call(
            Method::GET,
            &route(ApiPaths::DOCUMENT_ROUTE, "document_id", listed.id.as_str()),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    assert_eq!(read.document, listed);
    assert_eq!(read.head.id, listed.head_revision_id);
    assert!(instance.unscripted_requests().is_empty());
}
