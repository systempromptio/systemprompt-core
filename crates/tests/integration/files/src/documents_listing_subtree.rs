use std::sync::Arc;

use systemprompt_files::DocumentsConfig;
use systemprompt_files::documents::agents::AgentCap;
use systemprompt_files::documents::service::{NewFolderRequest, SubtreeRequest};
use systemprompt_governance::authz::{
    AuthzDecision, AuthzDecisionHook, AuthzRequest, DenyReason, EntityRef, SharedAuthzHook,
};
use systemprompt_identifiers::{DocumentFolderId, DocumentId};
use systemprompt_models::auth::AuthenticatedUser;

use crate::documents_agent_fixture::{agent_harness, as_agent};
use crate::documents_service_fixture::{
    GroupSource, Harness, RoleDirectory, allow, create, harness, person, trace, unique,
};

fn subtree(root: &DocumentFolderId, after: Option<DocumentId>, limit: i64) -> SubtreeRequest {
    SubtreeRequest {
        root_folder: root.clone(),
        after,
        limit,
    }
}

#[derive(Debug)]
struct FolderDenyHook {
    closed: DocumentFolderId,
}

#[async_trait::async_trait]
impl AuthzDecisionHook for FolderDenyHook {
    async fn evaluate(&self, req: AuthzRequest) -> AuthzDecision {
        self.probe(req).await
    }

    async fn probe(&self, req: AuthzRequest) -> AuthzDecision {
        match &req.entity {
            EntityRef::Folder(id) if *id == self.closed => AuthzDecision::Deny {
                reason: DenyReason::HookUnavailable {
                    policy: "subtree-deny".to_owned(),
                    detail: "closed folder".to_owned(),
                },
                policy: "subtree-deny".to_owned(),
            },
            _ => AuthzDecision::Allow,
        }
    }
}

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
                name: unique("Subtree"),
            },
            &trace(),
        )
        .await
        .expect("folder")
        .id
}

async fn document(
    h: &Harness,
    owner: &AuthenticatedUser,
    folder: Option<&DocumentFolderId>,
) -> DocumentId {
    let mut request = create("blank-text", folder);
    request.name = unique("subtree-doc");
    h.service
        .create_from_template(owner, request, &trace())
        .await
        .expect("create")
        .0
        .id
}

#[tokio::test]
async fn subtree_listing_pages_every_depth_and_refuses_a_stranger() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("subtree-owner");
    let stranger = person("subtree-stranger");
    let root = folder(&h, &owner, None).await;
    let child = folder(&h, &owner, Some(&root)).await;
    let grandchild = folder(&h, &owner, Some(&child)).await;
    let mut expected = vec![
        document(&h, &owner, Some(&root)).await,
        document(&h, &owner, Some(&child)).await,
        document(&h, &owner, Some(&grandchild)).await,
    ];
    let outside = document(&h, &owner, None).await;
    expected.sort_by(|a, b| a.as_str().cmp(b.as_str()));

    let mut seen: Vec<DocumentId> = Vec::new();
    let mut after: Option<DocumentId> = None;
    for _ in 0..10 {
        let page = h
            .service
            .list_subtree_documents(&owner, &subtree(&root, after.clone(), 2), &trace())
            .await
            .expect("subtree page");
        seen.extend(page.documents.iter().map(|d| d.id.clone()));
        match page.next_after {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    assert!(
        !seen.contains(&outside),
        "a document outside the root is not listed"
    );
    let mut sorted = seen.clone();
    sorted.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    assert_eq!(sorted, expected, "every depth is listed once");

    let refused = h
        .service
        .list_subtree_documents(&stranger, &subtree(&root, None, 50), &trace())
        .await;
    assert!(refused.is_err(), "a stranger may not list the subtree");
}

#[tokio::test]
async fn subtree_listing_drops_a_document_the_hook_denies_and_still_advances() {
    let setup = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("subtree-hook-owner");
    let root = folder(&setup, &owner, None).await;
    let child = folder(&setup, &owner, Some(&root)).await;
    let grandchild = folder(&setup, &owner, Some(&child)).await;
    let kept = document(&setup, &owner, Some(&root)).await;
    let hidden = document(&setup, &owner, Some(&grandchild)).await;

    let h = harness(
        Arc::new(FolderDenyHook {
            closed: grandchild.clone(),
        }) as SharedAuthzHook,
        GroupSource::new(&[]),
    )
    .await;
    let mut seen: Vec<DocumentId> = Vec::new();
    let mut after: Option<DocumentId> = None;
    let mut pages = 0;
    for _ in 0..10 {
        let page = h
            .service
            .list_subtree_documents(&owner, &subtree(&root, after.clone(), 1), &trace())
            .await
            .expect("subtree page");
        pages += 1;
        seen.extend(page.documents.iter().map(|d| d.id.clone()));
        match page.next_after {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    assert!(seen.contains(&kept), "the admitted document is listed");
    assert!(
        !seen.contains(&hidden),
        "the denied folder's document is dropped"
    );
    assert!(
        pages >= 2,
        "the cursor advances past a page the hook thinned"
    );
}

#[tokio::test]
async fn subtree_listing_drops_a_document_an_agent_is_capped_out_of() {
    let h = agent_harness(
        AgentCap::None,
        Vec::new(),
        RoleDirectory::default(),
        DocumentsConfig::default(),
    )
    .await;
    let owner = person("subtree-agent-owner");
    let root = folder(&h, &owner, None).await;
    let id = document(&h, &owner, Some(&root)).await;

    let owners = h
        .service
        .list_subtree_documents(&owner, &subtree(&root, None, 50), &trace())
        .await
        .expect("owner lists");
    assert!(owners.documents.iter().any(|d| d.id == id));

    let agents = as_agent(h.service.list_subtree_documents(
        &owner,
        &subtree(&root, None, 50),
        &trace(),
    ))
    .await;
    if let Ok(page) = agents {
        assert!(
            page.documents.iter().all(|d| d.id != id),
            "a document under cap none is dropped for an agent"
        );
    }
}
