//! Managing the Drive through the typed calls: a folder made, renamed and
//! deleted, a file imported into it and read back byte for byte, a document
//! renamed, moved, trashed and restored, and a scoped listing's query.

use systemprompt_client::{DocumentImport, DocumentListing, PhoneError};
use systemprompt_identifiers::ContextId;
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_models::documents::client::{ContentFormat, CreateFolderRequest, DriveScope};
use systemprompt_models::documents::content_hash;
use systemprompt_scripted_instance::{DocumentScript, Route, ScriptedInstance, TestUser};

use crate::fixture::{document, requests_on, sign_in};

const BODY: &[u8] = b"%PDF-1.7 a scripted file";

async fn drive() -> ScriptedInstance {
    ScriptedInstance::builder()
        .attachment_limits(AttachmentLimits {
            max_bytes: 4096,
            allowed_types: vec!["application/pdf".to_owned()],
        })
        .start()
        .await
        .unwrap()
}

#[tokio::test]
async fn a_folder_is_made_renamed_moved_and_deleted() {
    let instance = drive().await;
    let (client, _token) = sign_in(&instance).await;

    let outer = client
        .create_document_folder(&CreateFolderRequest {
            name: "Plans".to_owned(),
            parent_id: None,
        })
        .await
        .unwrap();
    let inner = client
        .create_document_folder(&CreateFolderRequest {
            name: "Drafts".to_owned(),
            parent_id: Some(outer.id.clone()),
        })
        .await
        .unwrap();
    let renamed = client
        .rename_document_folder(&inner.id, "Old drafts")
        .await
        .unwrap();
    let lifted = client.move_document_folder(&inner.id, None).await.unwrap();
    client.delete_document_folder(&outer.id).await.unwrap();
    let listed = client
        .list_documents(&DocumentListing::default())
        .await
        .unwrap();

    assert_eq!(outer.owner_user_id, TestUser::default().user_id);
    assert_eq!(inner.parent_id, Some(outer.id.clone()));
    assert_eq!(renamed.name, "Old drafts");
    assert_eq!(renamed.parent_id, Some(outer.id));
    assert_eq!(lifted.parent_id, None);
    assert_eq!(listed.folders, vec![lifted]);
}

#[tokio::test]
async fn a_file_is_imported_into_a_folder_and_read_back() {
    let instance = drive().await;
    let (client, _token) = sign_in(&instance).await;
    let folder = client
        .create_document_folder(&CreateFolderRequest {
            name: "Scans".to_owned(),
            parent_id: None,
        })
        .await
        .unwrap();

    let mut sent = Vec::new();
    let created = client
        .import_document(
            &DocumentImport {
                name: "scan.pdf",
                mime: "application/pdf",
                content: BODY,
                folder: Some(&folder.id),
                context: None,
            },
            |stored| sent.push(stored),
        )
        .await
        .unwrap();
    let read = client
        .read_document_content(&created.document.id, ContentFormat::Stored, None)
        .await
        .unwrap();
    let inside = client
        .list_documents(&DocumentListing {
            folder: Some(&folder.id),
            ..DocumentListing::default()
        })
        .await
        .unwrap();

    assert_eq!(created.document.name, "scan.pdf");
    assert_eq!(created.document.folder_id, Some(folder.id.clone()));
    assert_eq!(read.bytes, BODY);
    assert_eq!(sent.last().copied(), u64::try_from(BODY.len()).ok());
    assert_eq!(read.content_type.as_deref(), Some("application/pdf"));
    assert_eq!(
        read.revision.as_deref(),
        Some(created.document.head_revision_id.as_str())
    );
    assert_eq!(read.sha256.as_deref(), Some(content_hash(BODY).as_str()));
    assert_eq!(inside.documents, vec![created.document]);
}

#[tokio::test]
async fn a_document_is_renamed_moved_trashed_and_restored() {
    let detail = document(&TestUser::default().user_id);
    let id = detail.document.id.clone();
    let instance = ScriptedInstance::builder()
        .phone_document(DocumentScript::new(detail))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;
    let folder = client
        .create_document_folder(&CreateFolderRequest {
            name: "Archive".to_owned(),
            parent_id: None,
        })
        .await
        .unwrap();

    let renamed = client.rename_document(&id, "Plan B").await.unwrap();
    let moved = client.move_document(&id, Some(&folder.id)).await.unwrap();
    client.trash_document(&id).await.unwrap();
    let gone = client.read_document(&id).await;
    let restored = client.untrash_document(&id).await.unwrap();
    let back = client.move_document(&id, None).await.unwrap();

    assert_eq!(renamed.name, "Plan B");
    assert_eq!(renamed.folder_id, None);
    assert_eq!(moved.folder_id, Some(folder.id));
    assert_eq!(moved.name, "Plan B");
    assert!(matches!(gone, Err(PhoneError::NotFound(_))));
    assert_eq!(restored.id, id);
    assert_eq!(back.folder_id, None);
}

#[tokio::test]
async fn a_scoped_listing_names_its_scope_and_conversation() {
    let instance = drive().await;
    let (client, _token) = sign_in(&instance).await;
    let conversation = ContextId::generate();
    let scope = DriveScope::Context(conversation.clone());

    client
        .list_documents(&DocumentListing {
            scope: Some(&scope),
            ..DocumentListing::default()
        })
        .await
        .unwrap();
    client
        .list_documents(&DocumentListing {
            scope: Some(&DriveScope::Shared),
            ..DocumentListing::default()
        })
        .await
        .unwrap();

    let listings = requests_on(&instance, Route::Drive);
    assert_eq!(
        listings[0].query.as_deref(),
        Some(format!("scope=context&context_id={conversation}").as_str())
    );
    assert_eq!(listings[1].query.as_deref(), Some("scope=shared"));
}
