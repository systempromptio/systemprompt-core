//! Documents, comments and attachments through the typed calls. An
//! attachment the limits refuse makes no request at all; one they admit is
//! sent part by part and completed into its blob.

use systemprompt_client::{DocumentListing, LimitRefusal, PhoneError, ProtocolFailure};
use systemprompt_identifiers::{DocumentFolderId, DocumentRevisionId};
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::documents::client::{
    CommentRequest, DriveFolder, DriveOutline, DrivePerson, OpenUploadRequest,
};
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

    let listing = client
        .list_documents(&DocumentListing::default())
        .await
        .unwrap();
    let matched = client
        .list_documents(&DocumentListing {
            query: Some("PLAN"),
            ..DocumentListing::default()
        })
        .await
        .unwrap();
    let unmatched = client
        .list_documents(&DocumentListing {
            query: Some("budget"),
            ..DocumentListing::default()
        })
        .await
        .unwrap();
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

    assert_eq!(listing.documents.len(), 2);
    assert_eq!(listing.documents[0].name, "plan.md");
    assert_eq!(listing.documents[1], detail.document);
    assert_eq!(matched.documents.len(), 2);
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

#[tokio::test]
async fn a_listing_opens_a_folder_pages_and_names_its_people_and_a_body_is_read() {
    let owner = TestUser::default().user_id;
    let folder_id = DocumentFolderId::generate();
    let mut inside = document(&owner);
    inside.document.folder_id = Some(folder_id.clone());
    let revision = DocumentRevisionId::generate();
    let instance = ScriptedInstance::builder()
        .phone_document(DocumentScript::new(document(&owner)))
        .phone_document(DocumentScript::new(document(&owner)))
        .phone_document(DocumentScript::new(inside.clone()).outline(DriveOutline {
            revision_id: revision.clone(),
            format: "markdown".to_owned(),
            lines: vec!["n1:0a1b2c3d| # Plan".to_owned()],
        }))
        .document_folder(DriveFolder {
            id: folder_id.clone(),
            parent_id: None,
            name: "Plans".to_owned(),
            owner_user_id: owner.clone(),
            agent_edit_policy: None,
            created_at: "2026-11-30T00:00:00Z".to_owned(),
            updated_at: "2026-11-30T00:00:00Z".to_owned(),
        })
        .person(DrivePerson {
            user_id: owner.clone(),
            name: Some("Scripted User".to_owned()),
            email: None,
            access: None,
        })
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let first = client
        .list_documents(&DocumentListing {
            limit: Some(1),
            ..DocumentListing::default()
        })
        .await
        .unwrap();
    let second = client
        .list_documents(&DocumentListing {
            cursor: first.next_cursor.as_deref(),
            limit: Some(1),
            ..DocumentListing::default()
        })
        .await
        .unwrap();
    let opened = client
        .list_documents(&DocumentListing {
            folder: Some(&folder_id),
            ..DocumentListing::default()
        })
        .await
        .unwrap();
    let outline = client
        .read_document_outline(&inside.document.id)
        .await
        .unwrap();
    let people = client
        .document_people(std::slice::from_ref(&owner))
        .await
        .unwrap();

    assert_eq!(first.folders.len(), 1);
    assert_eq!(first.documents.len(), 1);
    assert_eq!(first.next_cursor.as_deref(), Some("1"));
    assert!(second.folders.is_empty());
    assert_eq!(second.documents.len(), 1);
    assert_eq!(second.next_cursor, None);
    assert_eq!(opened.documents, vec![inside.document]);
    assert_eq!(outline.revision_id, revision);
    assert_eq!(outline.nodes().next().map(|node| node.text), Some("# Plan"));
    assert_eq!(people.people.len(), 1);
    assert_eq!(people.people[0].name.as_deref(), Some("Scripted User"));
}
