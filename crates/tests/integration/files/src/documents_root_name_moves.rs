use systemprompt_files::documents::DocumentsError;
use systemprompt_files::documents::service::TransferRequest;
use systemprompt_identifiers::DriveDeviceId;
use systemprompt_models::documents::{DriveCommitMeta, DriveCommitResponse, content_hash};

use crate::documents_root_names::{create_named, root_folder};
use crate::documents_service_fixture::{GroupSource, allow, harness, person, trace, unique};

#[tokio::test]
async fn renaming_to_a_root_name_the_caller_holds_is_name_taken() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("doc-rename-taken");
    let held = create_named(&h, &owner, None, &unique("Plan"))
        .await
        .expect("held root document");
    let other = create_named(&h, &owner, None, &unique("Draft"))
        .await
        .expect("second root document");

    let refused = h
        .service
        .rename(&owner, &other.id, &held.name, &trace())
        .await
        .expect_err("the caller's root already holds the name");

    assert!(
        matches!(&refused, DocumentsError::NameTaken { name } if *name == held.name),
        "{refused:?}"
    );
}

#[tokio::test]
async fn moving_to_the_root_onto_a_name_the_caller_holds_is_name_taken() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("doc-move-taken");
    let folder = root_folder(&h, &owner).await;
    let held = create_named(&h, &owner, None, &unique("Report"))
        .await
        .expect("held root document");
    let child = create_named(&h, &owner, Some(&folder), &held.name)
        .await
        .expect("a child named like the root document");

    let refused = h
        .service
        .move_to(&owner, &child.id, None, &trace())
        .await
        .expect_err("the caller's root already holds the name");

    assert!(
        matches!(&refused, DocumentsError::NameTaken { name } if *name == held.name),
        "{refused:?}"
    );
}

#[tokio::test]
async fn moving_to_the_root_onto_another_users_root_name_succeeds() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("doc-move-owner");
    let stranger = person("doc-move-stranger");
    let theirs = create_named(&h, &owner, None, &unique("Report"))
        .await
        .expect("the owner's root document");
    let folder = root_folder(&h, &stranger).await;
    let child = create_named(&h, &stranger, Some(&folder), &theirs.name)
        .await
        .expect("the stranger's child document");

    let moved = h
        .service
        .move_to(&stranger, &child.id, None, &trace())
        .await
        .expect("a root name only another user holds is free");

    assert_eq!(moved.folder_id, None);
    assert_eq!(moved.name, theirs.name);
}

#[tokio::test]
async fn restoring_at_the_root_keeps_a_name_only_another_user_holds() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("doc-restore-owner");
    let stranger = person("doc-restore-stranger");
    let trashed = create_named(&h, &owner, None, &unique("Minutes"))
        .await
        .expect("the owner's root document");
    h.service
        .trash(&owner, &trashed.id, &trace())
        .await
        .expect("trash");
    create_named(&h, &stranger, None, &trashed.name)
        .await
        .expect("the stranger's root document taking the name");

    let restored = h
        .service
        .untrash(&owner, &trashed.id, &trace())
        .await
        .expect("restore");

    assert_eq!(restored.name, trashed.name);
}

#[tokio::test]
async fn a_transfer_onto_a_held_root_name_renames_the_document() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("doc-transfer-owner");
    let next = person("doc-transfer-next");
    let given = create_named(&h, &owner, None, &unique("Budget"))
        .await
        .expect("the owner's root document");
    create_named(&h, &next, None, &given.name)
        .await
        .expect("the recipient's root document holding the name");

    let moved = h
        .service
        .transfer_ownership(
            &owner,
            &given.id,
            TransferRequest {
                to: next.id.clone(),
                to_display: Some(next.username.clone()),
            },
            &trace(),
        )
        .await
        .expect("transfer");

    assert_eq!(moved.owner_user_id, next.id);
    assert_eq!(
        moved.name,
        format!("{} (from {})", given.name, owner.id.as_str())
    );
}

#[tokio::test]
async fn a_drive_commit_by_root_path_ignores_another_users_document() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("drive-root-owner");
    let stranger = person("drive-root-stranger");
    let name = format!("{}.md", unique("synced"));
    let bytes = b"hello\n".to_vec();
    let meta = || DriveCommitMeta {
        document_id: None,
        path: name.clone(),
        base_revision: None,
        content_sha256: content_hash(&bytes),
        size_bytes: bytes.len() as u64,
        device_id: DriveDeviceId::new("laptop"),
        message: None,
    };
    h.service
        .drive_commit(&owner, meta(), bytes.clone(), &trace())
        .await
        .expect("the owner's commit by path");

    let created = h
        .service
        .drive_commit(&stranger, meta(), bytes.clone(), &trace())
        .await
        .expect("the stranger's commit by path");

    assert!(
        matches!(created, DriveCommitResponse::Committed { .. }),
        "{created:?}"
    );
    let theirs = h
        .repos
        .documents
        .find_in_folder(None, &owner.id, &name)
        .await
        .expect("find")
        .expect("the owner's document");
    let mine = h
        .repos
        .documents
        .find_in_folder(None, &stranger.id, &name)
        .await
        .expect("find")
        .expect("the stranger's own document");
    assert_ne!(theirs.id, mine.id);
}
