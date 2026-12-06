//! The `document-folder-ids` handle the files member's issuer hands out: a live
//! root folder resolves by its owner and name and by nothing else, and a
//! folder's subtree lists the folder and its live descendants, never a trashed
//! one.

use std::sync::Arc;

use systemprompt_files::documents::DocumentFolderIdsIssuer;
use systemprompt_files::documents::service::NewFolderRequest;
use systemprompt_identifiers::{DocumentFolderId, ExtensionId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::document_folder_ids::DocumentFolderIds;
use systemprompt_traits::{ConferralIssuer, MemberGrant};

use crate::documents_service_fixture::{
    GroupSource, Harness, allow, harness, person, trace, unique,
};

async fn folder(
    h: &Harness,
    owner: &AuthenticatedUser,
    parent: Option<&DocumentFolderId>,
    name: &str,
) -> DocumentFolderId {
    h.service
        .create_folder(
            owner,
            NewFolderRequest {
                parent: parent.cloned(),
                name: name.to_owned(),
            },
            &trace(),
        )
        .await
        .expect("folder")
        .id
}

fn lookup(h: &Harness) -> Arc<dyn DocumentFolderIds> {
    DocumentFolderIdsIssuer::new((*h.repos.folders).clone()).issue(&MemberGrant {
        member: ExtensionId::new("folder-ids-test"),
        token_audiences: Arc::from([]),
    })
}

#[tokio::test]
async fn a_root_folder_resolves_by_its_owner_and_name_only() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("folders-owner");
    let other = person("folders-other");
    let name = unique("Root");
    let root = folder(&h, &owner, None, &name).await;
    let child_name = unique("Child");
    folder(&h, &owner, Some(&root), &child_name).await;
    let folders = lookup(&h);

    assert_eq!(
        folders.find_root(&owner.id, &name).await.expect("find"),
        Some(root.clone())
    );
    assert_eq!(
        folders.find_root(&other.id, &name).await.expect("find"),
        None
    );
    assert_eq!(
        folders
            .find_root(&owner.id, &child_name)
            .await
            .expect("find"),
        None
    );

    assert!(h.repos.folders.soft_delete(&root).await.expect("trash"));
    assert_eq!(
        folders.find_root(&owner.id, &name).await.expect("find"),
        None
    );
}

#[tokio::test]
async fn a_subtree_lists_the_folder_and_its_live_descendants() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("folders-tree");
    let root = folder(&h, &owner, None, &unique("Tree")).await;
    let child = folder(&h, &owner, Some(&root), "child").await;
    let grandchild = folder(&h, &owner, Some(&child), "grandchild").await;
    let trashed = folder(&h, &owner, Some(&root), "trashed").await;
    assert!(h.repos.folders.soft_delete(&trashed).await.expect("trash"));
    let folders = lookup(&h);

    assert_eq!(
        folders.list_subtree(&root).await.expect("subtree"),
        vec![root.clone(), child.clone(), grandchild.clone()]
    );
    assert_eq!(
        folders.list_subtree(&child).await.expect("subtree"),
        vec![child, grandchild]
    );
    assert!(
        folders
            .list_subtree(&trashed)
            .await
            .expect("subtree")
            .is_empty()
    );
}
