//! Documents, comments and attachments through the typed calls. An
//! attachment the limits refuse makes no request at all; one they admit is
//! sent part by part and completed into its blob.

use systemprompt_client::{LimitRefusal, PhoneError, ProtocolFailure};
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::documents::client::{CommentRequest, OpenUploadRequest};
use systemprompt_models::documents::content_hash;
use systemprompt_scripted_instance::{DocumentScript, Route, ScriptedInstance, TestUser};

use crate::fixture::{document, requests_on, sign_in};

fn limits() -> AttachmentLimits {
    AttachmentLimits {
        max_bytes: 1024,
        allowed_types: vec!["image/*".to_owned(), "application/pdf".to_owned()],
    }
}

fn upload(mime: &str, size: u64) -> OpenUploadRequest {
    OpenUploadRequest {
        name: "photo".to_owned(),
        mime: mime.to_owned(),
        size,
        sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_owned(),
    }
}

#[tokio::test]
async fn documents_are_listed_read_and_commented_on() {
    let detail = document(&TestUser::default().user_id);
    let id = detail.document.id.clone();
    let instance = ScriptedInstance::builder()
        .document("notes/plan.md", b"# Plan".to_vec())
        .phone_document(DocumentScript::new(detail.clone()))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let listing = client.list_documents(None).await.unwrap();
    let matched = client.list_documents(Some("PLAN")).await.unwrap();
    let unmatched = client.list_documents(Some("budget")).await.unwrap();
    let read = client.read_document(&id).await.unwrap();
    let before = client.list_document_comments(&id).await.unwrap();
    let added = client
        .add_document_comment(
            &id,
            &CommentRequest {
                body: "Is this the first step?".to_owned(),
                anchor: None,
                parent_id: None,
                mention_options: Vec::new(),
            },
        )
        .await
        .unwrap();
    let reply = client
        .add_document_comment(
            &id,
            &CommentRequest {
                body: "Yes".to_owned(),
                anchor: None,
                parent_id: Some(added.id.clone()),
                mention_options: Vec::new(),
            },
        )
        .await
        .unwrap();
    let after = client.list_document_comments(&id).await.unwrap();

    assert_eq!(listing.documents.len(), 1);
    assert_eq!(listing.documents[0].name, "plan.md");
    assert_eq!(matched.documents.len(), 1);
    assert!(unmatched.documents.is_empty());
    assert_eq!(read, detail);
    assert!(before.comments.is_empty());
    assert_eq!(added.body, "Is this the first step?");
    assert_eq!(reply.parent_id, Some(added.id.clone()));
    assert_eq!(after.comments, vec![added, reply]);
}

#[tokio::test]
async fn an_attachment_within_the_limits_opens_an_upload() {
    let instance = ScriptedInstance::builder()
        .attachment_limits(limits())
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let opened = client
        .open_attachment_upload(Some(&limits()), &upload("image/png", 512))
        .await
        .unwrap();

    assert_eq!(opened.size, 512);
    assert_eq!(instance.uploads().len(), 1);
}

#[tokio::test]
async fn an_attachment_over_the_limit_is_refused_with_the_limit_before_any_request() {
    let instance = ScriptedInstance::builder()
        .attachment_limits(limits())
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let too_large = client
        .open_attachment_upload(Some(&limits()), &upload("image/png", 4096))
        .await
        .unwrap_err();
    let wrong_type = client
        .open_attachment_upload(Some(&limits()), &upload("video/mp4", 16))
        .await
        .unwrap_err();
    let disabled = client
        .open_attachment_upload(None, &upload("image/png", 16))
        .await
        .unwrap_err();

    match too_large {
        PhoneError::LimitRefused(LimitRefusal::Attachment {
            size, limits: held, ..
        }) => {
            assert_eq!(size, 4096);
            assert_eq!(held.max_bytes, 1024);
        },
        other => panic!("expected an attachment refusal, got {other:?}"),
    }
    assert!(matches!(
        wrong_type,
        PhoneError::LimitRefused(LimitRefusal::Attachment { .. })
    ));
    assert!(matches!(
        disabled,
        PhoneError::LimitRefused(LimitRefusal::AttachmentsDisabled)
    ));
    assert!(requests_on(&instance, Route::Upload).is_empty());
    assert!(instance.uploads().is_empty());
}

#[tokio::test]
async fn an_opened_upload_is_sent_part_by_part_and_completed() {
    let bytes = b"a photo".to_vec();
    let instance = ScriptedInstance::builder()
        .attachment_limits(limits())
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;
    let request = OpenUploadRequest {
        sha256: content_hash(&bytes).as_str().to_owned(),
        ..upload("image/png", 7)
    };

    let opened = client
        .open_attachment_upload(Some(&limits()), &request)
        .await
        .unwrap();
    let early = client
        .complete_attachment_upload(&opened.upload_id)
        .await
        .unwrap_err();
    let part = client
        .put_attachment_part(&opened.upload_id, 1, bytes.clone())
        .await
        .unwrap();
    let blob = client
        .complete_attachment_upload(&opened.upload_id)
        .await
        .unwrap();

    assert_eq!(opened.part_count, 1);
    assert!(
        matches!(
            &early,
            PhoneError::Protocol(ProtocolFailure::UnexpectedStatus(refusal))
                if refusal.status == 409 && refusal.error_key.as_deref() == Some("upload_incomplete")
        ),
        "a missing part is refused: {early:?}"
    );
    assert_eq!(part.part_number, 1);
    assert_eq!(part.size_bytes, 7);
    assert_eq!(blob.upload_id, opened.upload_id);
    assert_eq!(blob.blob_ref, content_hash(&bytes).as_str());
    assert_eq!(instance.uploads()[0].status, "completed");
    assert_eq!(requests_on(&instance, Route::Upload).len(), 4);
}
