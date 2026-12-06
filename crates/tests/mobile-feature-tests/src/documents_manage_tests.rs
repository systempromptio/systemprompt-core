//! Documents managed from the phone: a folder made and a file uploaded into
//! it, the document renamed, read back for a viewer, trashed and restored,
//! and the list switched to another scope.

use systemprompt_mobile::{
    ContentFormat, DocumentScope, DocumentUpload, FeatureFault, MobileError,
};
use systemprompt_models::bridge::clients::AttachmentLimits;
use systemprompt_scripted_instance::ScriptedInstance;

use crate::fixture::signed_in;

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
async fn a_file_is_uploaded_renamed_read_trashed_and_restored() {
    let instance = drive().await;
    let phone = signed_in(&instance).await;
    let documents = phone.app.documents().unwrap();
    let list = documents.list().unwrap();

    let folder = documents
        .create_folder("Scans".to_owned(), None)
        .await
        .unwrap();
    let created = documents
        .upload(
            DocumentUpload {
                name: "scan.pdf".to_owned(),
                mime: "application/pdf".to_owned(),
                content: BODY.to_vec(),
                folder: Some(folder.id.clone()),
                conversation: None,
            },
            None,
        )
        .await
        .unwrap();
    let id = created.document.id.clone();
    let renamed = documents
        .rename(id.clone(), "Scan of the lease".to_owned())
        .await
        .unwrap();
    let read = documents
        .content(id.clone(), ContentFormat::Stored, None)
        .await
        .unwrap();
    list.open_folder(Some(folder.id.clone())).await.unwrap();
    let inside = list.state();
    documents.trash(id.clone()).await.unwrap();
    list.refresh().await.unwrap();
    let emptied = list.state();
    let restored = documents.restore(id.clone()).await.unwrap();
    let moved = documents.move_to(id, None).await.unwrap();

    assert_eq!(created.document.folder_id, Some(folder.id));
    assert_eq!(renamed.name, "Scan of the lease");
    assert_eq!(read.bytes, BODY);
    assert_eq!(read.content_type.as_deref(), Some("application/pdf"));
    assert_eq!(inside.documents, vec![renamed]);
    assert!(emptied.documents.is_empty());
    assert_eq!(restored.name, "Scan of the lease");
    assert_eq!(moved.folder_id, None);
}

#[tokio::test]
async fn the_list_switches_scope_and_a_missing_document_is_a_fault() {
    let instance = drive().await;
    let phone = signed_in(&instance).await;
    let documents = phone.app.documents().unwrap();
    let list = documents.list().unwrap();
    let unknown = systemprompt_identifiers::DocumentId::generate();

    list.show(Some(DocumentScope::Shared)).await.unwrap();
    let shared = list.state();
    list.show(None).await.unwrap();
    let refused = documents.rename(unknown, "Nothing".to_owned()).await;

    assert_eq!(shared.scope, Some(DocumentScope::Shared));
    assert_eq!(list.state().scope, None);
    assert!(matches!(
        refused,
        Err(MobileError::Faulted {
            fault: FeatureFault::NotFound { .. }
        })
    ));
}
