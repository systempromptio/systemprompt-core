//! The phone routes the contract added: the redacted client stream and
//! session detail, documents and comments, notification read and seen, the
//! Android package, unscripted requests flagged, a public origin, the member
//! policy, and the whole phone script loaded from one file.

use chrono::Utc;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use systemprompt_identifiers::{AiToolCallId, PhoneFeatureId};
use systemprompt_models::ApiPaths;
use systemprompt_models::agui::{
    AgUiEvent, AgUiEventBuilder, MessagesSnapshotPayload, ToolCallArgsPayload,
};
use systemprompt_models::bridge::gateway::ReleaseManifest;
use systemprompt_models::bridge::manifest::{
    FeatureRule, PhoneMemberPolicy, SignedManifest, SignedManifestEnvelope,
};
use systemprompt_models::devices::DevicePlatform;
use systemprompt_models::documents::client::{
    CommentRequest, DriveAnchor, DriveComment, DriveComments, DriveDetail,
};
use systemprompt_models::documents::content_hash;
use systemprompt_models::notifications::feed::SeenAnswer;
use systemprompt_models::notifications::{MarkRead, MarkReadOutcome, MarkSeen, NotificationPage};
use systemprompt_models::sessions::{
    ExecutionMode, PendingApprovals, SchedulePage, SessionPage, SessionState, TurnIndex,
};
use systemprompt_scripted_instance::{
    DocumentScript, PhoneScript, Route, ScriptedInstance, ScriptedRedaction, SessionScript,
};

use crate::mobile_fixture::{Phone, document, notification, route, summary};

const SECRET: &str = r#"{"path":"/home/me/secret.txt"}"#;

fn tool_args() -> AgUiEvent {
    AgUiEvent::ToolCallArgs {
        timestamp: Utc::now(),
        payload: ToolCallArgsPayload {
            tool_call_id: AiToolCallId::new("call-1"),
            delta: SECRET.to_owned(),
        },
    }
}

fn snapshot() -> AgUiEvent {
    AgUiEvent::MessagesSnapshot {
        timestamp: Utc::now(),
        payload: MessagesSnapshotPayload {
            // JSON: AG-UI messages are free-form in the contract.
            messages: vec![json!({
                "id": "m1",
                "role": "assistant",
                "toolCalls": [{ "id": "call-1", "function": { "name": "edit", "arguments": SECRET } }],
            })],
        },
    }
}

#[tokio::test]
async fn the_stream_and_the_session_read_serve_only_redacted_arguments() {
    let held = summary(ExecutionMode::Remote, SessionState::Running, 0);
    let context = held.context_id.as_str().to_owned();
    let script = SessionScript::new(held.clone())
        .event(TurnIndex(0), AgUiEventBuilder::step_started("plan"))
        .event(TurnIndex(0), tool_args())
        .event(TurnIndex(0), snapshot());
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let streamed = phone
        .call(
            Method::GET,
            &route(ApiPaths::SESSION_STREAM_ROUTE, "context_id", &context),
        )
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(!streamed.contains("secret.txt"), "{streamed}");
    assert!(streamed.contains(ScriptedRedaction::REDACTED));
    assert!(streamed.contains("id: 0"));

    let detail: Value = phone
        .call(
            Method::GET,
            &route(ApiPaths::SESSION_ROUTE, "context_id", &context),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(detail["cursor"], 2);
    assert_eq!(detail["messages"]["type"], "MESSAGES_SNAPSHOT");
    assert_eq!(
        detail["messages"]["messages"][0]["toolCalls"][0]["function"]["arguments"],
        ScriptedRedaction::REDACTED
    );
    assert!(detail.get("state").is_none());
    assert_eq!(detail["summary"]["context_id"], context.as_str());
}

#[tokio::test]
async fn a_request_for_anything_unscripted_is_flagged_not_silently_missed() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = Phone::sign_in(&instance).await;
    let missing = "00000000-0000-4000-8000-000000000000";
    let paths = [
        route(ApiPaths::SESSION_ROUTE, "context_id", missing),
        route(ApiPaths::APPROVAL_ROUTE, "call_id", missing),
        route(ApiPaths::DOCUMENT_ROUTE, "document_id", missing),
        route(ApiPaths::SESSION_SCHEDULE_ROUTE, "schedule_id", missing),
    ];
    for path in &paths {
        let answer = phone.call(Method::GET, path).send().await.unwrap();
        assert_eq!(answer.status(), StatusCode::NOT_FOUND, "{path}");
        let body: Value = answer.json().await.unwrap();
        assert_eq!(body["error_key"], "unscripted");
    }
    let flagged = instance.unscripted_requests();
    assert_eq!(flagged.len(), paths.len());
    for (record, kind) in flagged
        .iter()
        .zip(["session", "approval", "document", "schedule"])
    {
        let reason = record.unscripted_reason.as_deref().unwrap();
        assert!(reason.starts_with(&format!("no {kind} ")), "{reason}");
    }

    let listed: PendingApprovals = phone
        .call(Method::GET, ApiPaths::APPROVALS)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(listed.approvals.is_empty());
    assert_eq!(instance.unscripted_requests().len(), paths.len());
}

#[tokio::test]
async fn a_document_is_read_and_commented_on_and_a_reply_needs_its_parent() {
    let owner = systemprompt_scripted_instance::TestUser::default().user_id;
    let detail = document(&owner);
    let id = detail.document.id.as_str().to_owned();
    let instance = ScriptedInstance::builder()
        .phone_document(DocumentScript::new(detail.clone()))
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let read: DriveDetail = phone
        .call(
            Method::GET,
            &route(ApiPaths::DOCUMENT_ROUTE, "document_id", &id),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(read, detail);

    let comments = route(ApiPaths::DOCUMENT_COMMENTS_ROUTE, "document_id", &id);
    let request = CommentRequest {
        body: "Is this the first step?".to_owned(),
        anchor: Some(DriveAnchor {
            node: "p1".to_owned(),
            find: Some("first step".to_owned()),
        }),
        parent_id: None,
        mention_options: Vec::new(),
    };
    let added = phone
        .call(Method::POST, &comments)
        .json(&request)
        .send()
        .await
        .unwrap();
    assert_eq!(added.status(), StatusCode::CREATED);
    let added: DriveComment = added.json().await.unwrap();
    assert_eq!(added.body, request.body);
    assert_eq!(added.author_user_id, instance.user().user_id);

    let reply = CommentRequest {
        body: "Yes".to_owned(),
        anchor: None,
        parent_id: Some(added.id.clone()),
        mention_options: Vec::new(),
    };
    let replied = phone
        .call(Method::POST, &comments)
        .json(&reply)
        .send()
        .await
        .unwrap();
    assert_eq!(replied.status(), StatusCode::CREATED);
    let orphan = CommentRequest {
        parent_id: Some(systemprompt_identifiers::DocumentCommentId::generate()),
        ..reply
    };
    let refused = phone
        .call(Method::POST, &comments)
        .json(&orphan)
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), StatusCode::NOT_FOUND);

    let listed: DriveComments = phone
        .call(Method::GET, &comments)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(listed.comments.len(), 2);
    assert_eq!(listed.comments[1].parent_id, Some(added.id));
    assert_eq!(instance.document_comments(&id), listed.comments);
    assert!(
        instance
            .requests()
            .iter()
            .any(|record| record.route == Route::Documents)
    );
}

#[tokio::test]
async fn notifications_are_marked_read_and_seen() {
    let user = systemprompt_scripted_instance::TestUser::default().user_id;
    let first = notification(&user);
    let second = notification(&user);
    let instance = ScriptedInstance::builder()
        .notification(first.clone())
        .notification(second.clone())
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let read: MarkReadOutcome = phone
        .call(Method::POST, ApiPaths::BRIDGE_NOTIFICATIONS_READ)
        .json(&MarkRead {
            ids: vec![first.id.clone()],
            all: false,
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(read.ids, std::slice::from_ref(&first.id));
    assert_eq!(read.unread, 1);

    for path in [
        ApiPaths::BRIDGE_NOTIFICATIONS_SEEN,
        ApiPaths::NOTIFICATIONS_SEEN,
    ] {
        let seen: SeenAnswer = phone
            .call(Method::POST, path)
            .json(&MarkSeen {
                ids: vec![second.id.clone()],
            })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let expected = u64::from(path == ApiPaths::BRIDGE_NOTIFICATIONS_SEEN);
        assert_eq!(seen.seen, expected);
    }
    assert_eq!(
        instance.seen_notifications(),
        std::slice::from_ref(&second.id)
    );

    let all: MarkReadOutcome = phone
        .call(Method::POST, ApiPaths::NOTIFICATIONS_READ)
        .json(&MarkRead {
            ids: Vec::new(),
            all: true,
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(all.ids, [second.id]);
    let feed: NotificationPage = phone
        .call(Method::GET, ApiPaths::BRIDGE_NOTIFICATIONS)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(feed.unread, 0);
}

#[tokio::test]
async fn the_android_package_is_served_with_its_checksum() {
    let apk = b"PK scripted package".to_vec();
    let instance = ScriptedInstance::builder()
        .android_package("1.4.0", apk.clone())
        .start()
        .await
        .unwrap();
    let client = reqwest::Client::new();
    let base = instance.base_url();
    let android = DevicePlatform::Android.as_str();

    let latest: ReleaseManifest = client
        .get(format!("{base}{}", ApiPaths::BRIDGE_LATEST))
        .query(&[("platform", android)])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(latest.version, "1.4.0");
    assert_eq!(latest.sha256, content_hash(&apk).as_str());
    assert_eq!(latest.size, u64::try_from(apk.len()).unwrap());

    let download = client
        .get(format!("{base}{}", ApiPaths::bridge_download(android)))
        .send()
        .await
        .unwrap();
    assert_eq!(download.status(), StatusCode::OK);
    assert_eq!(
        download.headers()[reqwest::header::CONTENT_TYPE],
        "application/vnd.android.package-archive"
    );
    let served = download.bytes().await.unwrap();
    assert_eq!(content_hash(&served).as_str(), latest.sha256);

    let other = client
        .get(format!(
            "{base}{}",
            ApiPaths::bridge_download(DevicePlatform::Ios.as_str())
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(other.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_public_origin_names_every_url_the_instance_hands_out() {
    let origin = "http://10.0.2.2:18080";
    let instance = ScriptedInstance::builder()
        .bind(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .public_origin(format!("{origin}/"))
        .start()
        .await
        .unwrap();
    assert_eq!(instance.base_url(), origin);
    let local = format!("http://127.0.0.1:{}", instance.addr().port());
    let client = reqwest::Client::new();
    let minted: Value = client
        .post(format!("{local}{}", ApiPaths::BRIDGE_AUTH_PAT))
        .bearer_auth(instance.pat().as_str())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let token = minted["token"].as_str().unwrap();
    let profile: Value = client
        .get(format!("{local}{}", ApiPaths::BRIDGE_PROFILE))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(profile["inference_gateway_base_url"], origin);
}

#[tokio::test]
async fn the_member_policy_is_signed_into_the_manifest() {
    let policy = PhoneMemberPolicy::try_new([
        (PhoneFeatureId::new("documents"), FeatureRule::Disabled),
        (PhoneFeatureId::new("approvals"), FeatureRule::Required),
    ])
    .unwrap();
    let instance = ScriptedInstance::builder()
        .member_policy(policy.clone())
        .start()
        .await
        .unwrap();
    assert_eq!(instance.manifest().member_policy(), Some(&policy));
    let manifest = served_manifest(&instance).await;
    assert_eq!(manifest.members, Some(policy));

    let bare = ScriptedInstance::builder().start().await.unwrap();
    let phone = Phone::sign_in(&bare).await;
    let envelope: SignedManifestEnvelope = phone
        .call(Method::GET, ApiPaths::BRIDGE_MANIFEST)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        !envelope.payload.contains("\"members\""),
        "a manifest without a member policy signs no members field: {}",
        envelope.payload
    );
}

async fn served_manifest(instance: &ScriptedInstance) -> SignedManifest {
    let phone = Phone::sign_in(instance).await;
    let envelope: SignedManifestEnvelope = phone
        .call(Method::GET, ApiPaths::BRIDGE_MANIFEST)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    serde_json::from_str(&envelope.payload).unwrap()
}

fn readme_example() -> String {
    // Why: a Windows checkout may hold the README with CRLF line ends.
    let readme = include_str!("../../scripted-instance/README.md").replace("\r\n", "\n");
    let start = readme.find("```json\n").unwrap() + "```json\n".len();
    let end = start + readme[start..].find("```").unwrap();
    readme[start..end].to_owned()
}

#[tokio::test]
async fn the_readme_phone_script_loads_from_a_file_and_is_served() {
    let dir = tempfile::tempdir().unwrap();
    let apk = b"PK readme package".to_vec();
    std::fs::write(dir.path().join("app.apk"), &apk).unwrap();
    let path = dir.path().join("phone.json");
    std::fs::write(&path, readme_example()).unwrap();

    let script = PhoneScript::from_file(&path).unwrap();
    let instance = ScriptedInstance::builder()
        .phone_script(script)
        .unwrap()
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let sessions: SessionPage = phone
        .call(Method::GET, ApiPaths::SESSIONS)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(sessions.sessions.len(), 1);
    let approvals: PendingApprovals = phone
        .call(Method::GET, ApiPaths::APPROVALS)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(approvals.approvals.len(), 1);
    let schedules: SchedulePage = phone
        .call(Method::GET, ApiPaths::SESSION_SCHEDULES)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(schedules.schedules.len(), 1);
    let comments: DriveComments = phone
        .call(
            Method::GET,
            &route(
                ApiPaths::DOCUMENT_COMMENTS_ROUTE,
                "document_id",
                "3c4d5e6f-7a8b-4c9d-8e0f-1a2b3c4d5e6f",
            ),
        )
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(comments.comments.len(), 1);
    let feed: NotificationPage = phone
        .call(Method::GET, ApiPaths::NOTIFICATIONS)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(feed.notifications.len(), 1);
    let latest: ReleaseManifest = phone
        .call(Method::GET, ApiPaths::BRIDGE_LATEST)
        .query(&[("platform", DevicePlatform::Android.as_str())])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(latest.sha256, content_hash(&apk).as_str());
    assert!(instance.manifest().member_policy().is_some());

    let redeemed = phone
        .call(Method::POST, ApiPaths::BRIDGE_AUTH_SESSION)
        .json(&json!({ "code": "PAIR-1234" }))
        .send()
        .await
        .unwrap();
    assert!(redeemed.status().is_success());
    assert!(instance.unscripted_requests().is_empty());
}
