//! Breaking grant inheritance at a folder: a folder whose `inherit_grants`
//! is false takes no grant from above, for itself, the folders below it and
//! their documents, in level resolution, listings and the access view.

use systemprompt_files::documents::models::{GrantTarget, ListScope, ListSort};
use systemprompt_files::documents::service::{ListFolderRequest, NewFolderRequest, ShareRequest};
use systemprompt_identifiers::{DocumentFolderId, DocumentId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{AccessLevel, EditOp};

use crate::documents_service_fixture::{
    GroupSource, Harness, allow, create, harness, person, trace, unique,
};

async fn folder(
    h: &Harness,
    owner: &AuthenticatedUser,
    parent: Option<&DocumentFolderId>,
) -> DocumentFolderId {
    h.service
        .create_folder(
            owner,
            NewFolderRequest {
                parent: parent.cloned(),
                name: unique("inherit"),
            },
            &trace(),
        )
        .await
        .expect("folder")
        .id
}

async fn document(h: &Harness, owner: &AuthenticatedUser, folder: &DocumentFolderId) -> DocumentId {
    let mut request = create("blank-text", Some(folder));
    request.ops = vec![EditOp::SetText {
        text: "body\n".to_owned(),
    }];
    h.service
        .create_from_template(owner, request, &trace())
        .await
        .expect("create")
        .0
        .id
}

async fn grant(
    h: &Harness,
    owner: &AuthenticatedUser,
    folder: &DocumentFolderId,
    who: &AuthenticatedUser,
    level: AccessLevel,
) {
    h.service
        .share(
            owner,
            ShareRequest {
                target: GrantTarget::Folder(folder.clone()),
                subject_kind: "user".to_owned(),
                subject_value: who.id.as_str().to_owned(),
                subject_display: None,
                level,
                valid_until: None,
                message: None,
                via_agent: None,
            },
            &trace(),
        )
        .await
        .expect("share");
}

fn listing(scope: ListScope, folder: Option<&DocumentFolderId>) -> ListFolderRequest {
    ListFolderRequest {
        scope,
        folder: folder.cloned(),
        context_id: None,
        query: None,
        sort: ListSort::Updated,
        cursor: None,
        limit: 200,
    }
}

struct Tree {
    owner: AuthenticatedUser,
    parent: DocumentFolderId,
    child: DocumentFolderId,
    doc: DocumentId,
}

async fn tree(h: &Harness, reader: &AuthenticatedUser) -> Tree {
    let owner = person("inherit-owner");
    let parent = folder(h, &owner, None).await;
    let child = folder(h, &owner, Some(&parent)).await;
    let doc = document(h, &owner, &child).await;
    grant(h, &owner, &parent, reader, AccessLevel::Edit).await;
    Tree {
        owner,
        parent,
        child,
        doc,
    }
}

#[tokio::test]
async fn a_folder_inherits_its_parent_grants_by_default() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let reader = person("inherit-reader");
    let t = tree(&h, &reader).await;
    assert!(
        h.service
            .folder_inherit(&t.owner, &t.child, &trace())
            .await
            .expect("read")
    );
    h.service
        .get(&reader, &t.doc, &trace())
        .await
        .expect("inherited view");
    let access = h
        .service
        .folder_access_of(&t.owner, &t.child, false, &trace())
        .await
        .expect("access");
    assert!(access.inherit_grants);
    assert!(access.inherited.iter().any(|i| i.folder_id == t.parent));
}

#[tokio::test]
async fn a_cut_hides_the_folder_and_its_documents_from_a_parent_grantee() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let reader = person("inherit-cut-reader");
    let t = tree(&h, &reader).await;
    let before = h
        .service
        .list_folder(
            &reader,
            listing(ListScope::Folder, Some(&t.parent)),
            &trace(),
        )
        .await
        .expect("list before");
    assert!(before.folders.iter().any(|f| f.id == t.child));
    h.service
        .set_folder_inherit(&t.owner, &t.child, false, &trace())
        .await
        .expect("cut");
    assert!(h.service.get(&reader, &t.doc, &trace()).await.is_err());
    assert!(
        h.service
            .folder_access_of(&reader, &t.child, false, &trace())
            .await
            .is_err()
    );
    let after = h
        .service
        .list_folder(
            &reader,
            listing(ListScope::Folder, Some(&t.parent)),
            &trace(),
        )
        .await
        .expect("list after");
    assert!(!after.folders.iter().any(|f| f.id == t.child));
    let shared = h
        .service
        .list_folder(&reader, listing(ListScope::Shared, None), &trace())
        .await
        .expect("shared");
    assert!(!shared.documents.iter().any(|d| d.document.id == t.doc));
    h.service
        .get(&t.owner, &t.doc, &trace())
        .await
        .expect("owner keeps it");
}

#[tokio::test]
async fn an_own_grant_below_the_cut_still_reaches_its_documents() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let reader = person("inherit-own-reader");
    let member = person("inherit-own-member");
    let t = tree(&h, &reader).await;
    let grandchild = folder(&h, &t.owner, Some(&t.child)).await;
    let deep = document(&h, &t.owner, &grandchild).await;
    h.service
        .set_folder_inherit(&t.owner, &t.child, false, &trace())
        .await
        .expect("cut");
    grant(&h, &t.owner, &t.child, &member, AccessLevel::View).await;
    h.service
        .get(&member, &t.doc, &trace())
        .await
        .expect("own grant");
    h.service
        .get(&member, &deep, &trace())
        .await
        .expect("below the cut");
    assert!(h.service.get(&reader, &deep, &trace()).await.is_err());
    let shared = h
        .service
        .list_folder(&member, listing(ListScope::Shared, None), &trace())
        .await
        .expect("shared");
    assert!(shared.documents.iter().any(|d| d.document.id == deep));
}

#[tokio::test]
async fn changing_inheritance_needs_share_on_the_folder() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let editor = person("inherit-editor");
    let sharer = person("inherit-sharer");
    let t = tree(&h, &editor).await;
    grant(&h, &t.owner, &t.parent, &sharer, AccessLevel::Share).await;
    assert!(
        h.service
            .set_folder_inherit(&editor, &t.child, false, &trace())
            .await
            .is_err()
    );
    assert!(
        h.service
            .folder_inherit(&editor, &t.child, &trace())
            .await
            .expect("an editor reads it")
    );
    let set = h
        .service
        .set_folder_inherit(&sharer, &t.child, false, &trace())
        .await
        .expect("a sharer sets it");
    assert!(!set);
}

#[tokio::test]
async fn the_access_view_tells_own_grants_from_inherited_ones() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let reader = person("inherit-view-reader");
    let member = person("inherit-view-member");
    let t = tree(&h, &reader).await;
    let grandchild = folder(&h, &t.owner, Some(&t.child)).await;
    grant(&h, &t.owner, &t.child, &member, AccessLevel::Comment).await;
    h.service
        .set_folder_inherit(&t.owner, &t.child, false, &trace())
        .await
        .expect("cut");
    let child = h
        .service
        .folder_access_of(&t.owner, &t.child, false, &trace())
        .await
        .expect("child");
    assert!(!child.inherit_grants);
    assert_eq!(child.my_access, AccessLevel::Own);
    assert!(
        child
            .grants
            .iter()
            .any(|g| g.subject_value == member.id.as_str())
    );
    assert!(child.inherited.is_empty());
    let below = h
        .service
        .folder_access_of(&t.owner, &grandchild, false, &trace())
        .await
        .expect("grandchild");
    assert!(below.inherit_grants);
    assert!(
        below
            .grants
            .iter()
            .all(|g| g.subject_value == t.owner.id.as_str())
    );
    assert!(below.inherited.iter().all(|i| i.folder_id == t.child));
    assert!(
        below
            .inherited
            .iter()
            .any(|i| i.grant.subject_value == member.id.as_str())
    );
    let doc = h
        .service
        .access_of(&t.owner, &t.doc, false, &trace())
        .await
        .expect("doc");
    assert!(doc.inherited.iter().all(|i| i.folder_id == t.child));
}
