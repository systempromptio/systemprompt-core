//! Folder-project membership against real tables: the owner, direct,
//! inherited and role grants admit; a revoked grant, a deleted folder and an
//! unknown or malformed key admit nobody; an agent also needs the folder's
//! agent cap.

use std::sync::Arc;

use systemprompt_extension::brain::ProjectMembership;
use systemprompt_files::DocumentsConfig;
use systemprompt_files::documents::FolderProjectMembership;
use systemprompt_files::documents::agents::AgentCap;
use systemprompt_files::documents::models::{GrantTarget, NewGrant};
use systemprompt_files::documents::service::{NewFolderRequest, ShareRequest};
use systemprompt_identifiers::{AgentName, DocumentFolderId, TraceId, UserId};
use systemprompt_models::auth::{AuthenticatedUser, RequestActor};
use systemprompt_models::documents::AccessLevel;
use systemprompt_test_fixtures::test_db_pool;
use tempfile::TempDir;
use uuid::Uuid;

use crate::documents_agent_fixture::agent_harness;
use crate::documents_service_fixture::{
    GroupSource, Harness, RoleDirectory, allow, harness, harness_with, person, trace, unique,
};

fn membership(h: &Harness) -> FolderProjectMembership {
    FolderProjectMembership::new(Arc::clone(&h.access), Arc::clone(&h.repos))
}

fn agent() -> RequestActor {
    RequestActor::Agent {
        name: AgentName::new("claude-code"),
        attended: true,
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
                name: unique("project"),
            },
            &trace(),
        )
        .await
        .expect("folder")
        .id
}

async fn grant(
    h: &Harness,
    owner: &AuthenticatedUser,
    folder: &DocumentFolderId,
    who: &AuthenticatedUser,
) -> Uuid {
    h.service
        .share(
            owner,
            ShareRequest {
                target: GrantTarget::Folder(folder.clone()),
                subject_kind: "user".to_owned(),
                subject_value: who.id.as_str().to_owned(),
                subject_display: None,
                level: AccessLevel::View,
                valid_until: None,
                message: None,
                via_agent: None,
            },
            &trace(),
        )
        .await
        .expect("share")
        .id
}

async fn members(
    h: &Harness,
    project: &str,
    readers: &[&AuthenticatedUser],
    actor: &RequestActor,
) -> Vec<bool> {
    let readers: Vec<UserId> = readers.iter().map(|reader| reader.id.clone()).collect();
    membership(h)
        .members(project, &readers, actor)
        .await
        .expect("membership")
}

#[tokio::test]
async fn the_owner_is_a_member_without_a_grant_row() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("project-owner");
    let id = folder(&h, &owner, None).await;
    assert_eq!(
        members(&h, id.as_str(), &[&owner], &RequestActor::Human).await,
        [true]
    );
}

#[tokio::test]
async fn a_direct_grant_admits_and_the_answers_keep_reader_order() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("project-direct-owner");
    let granted = person("project-direct-granted");
    let stranger = person("project-direct-stranger");
    let id = folder(&h, &owner, None).await;
    grant(&h, &owner, &id, &granted).await;
    assert_eq!(
        members(
            &h,
            id.as_str(),
            &[&stranger, &granted],
            &RequestActor::Human
        )
        .await,
        [false, true]
    );
}

#[tokio::test]
async fn a_grant_on_the_parent_admits_to_the_child() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("project-inherit-owner");
    let reader = person("project-inherit-reader");
    let parent = folder(&h, &owner, None).await;
    let child = folder(&h, &owner, Some(&parent)).await;
    grant(&h, &owner, &parent, &reader).await;
    assert_eq!(
        members(&h, child.as_str(), &[&reader], &RequestActor::Human).await,
        [true]
    );
}

#[tokio::test]
async fn a_revoked_grant_no_longer_admits() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("project-revoke-owner");
    let reader = person("project-revoke-reader");
    let id = folder(&h, &owner, None).await;
    let grant_id = grant(&h, &owner, &id, &reader).await;
    assert_eq!(
        members(&h, id.as_str(), &[&reader], &RequestActor::Human).await,
        [true]
    );
    h.service
        .revoke(&owner, &GrantTarget::Folder(id.clone()), grant_id, &trace())
        .await
        .expect("revoke");
    assert_eq!(
        members(&h, id.as_str(), &[&reader], &RequestActor::Human).await,
        [false]
    );
}

#[tokio::test]
async fn a_deleted_folder_has_no_members_and_is_not_an_error() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("project-deleted-owner");
    let reader = person("project-deleted-reader");
    let id = folder(&h, &owner, None).await;
    grant(&h, &owner, &id, &reader).await;
    h.service
        .delete_folder(&owner, &id, true, &trace())
        .await
        .expect("delete");
    assert_eq!(
        members(&h, id.as_str(), &[&owner, &reader], &RequestActor::Human).await,
        [false, false]
    );
}

#[tokio::test]
async fn an_unknown_or_malformed_key_has_no_members() {
    let h = harness(allow(), GroupSource::new(&[])).await;
    let owner = person("project-unknown-owner");
    folder(&h, &owner, None).await;
    let unknown = DocumentFolderId::generate();
    assert_eq!(
        members(&h, unknown.as_str(), &[&owner], &RequestActor::Human).await,
        [false]
    );
    assert_eq!(
        members(&h, "not-a-uuid", &[&owner], &RequestActor::Human).await,
        [false]
    );
}

#[tokio::test]
async fn an_agent_needs_the_folders_agent_cap() {
    for (cap, admitted) in [(AgentCap::None, false), (AgentCap::Read, true)] {
        let h = agent_harness(
            cap,
            Vec::new(),
            RoleDirectory::default(),
            DocumentsConfig::default(),
        )
        .await;
        let owner = person("project-agent-owner");
        let reader = person("project-agent-reader");
        let id = folder(&h, &owner, None).await;
        grant(&h, &owner, &id, &reader).await;
        assert_eq!(
            members(&h, id.as_str(), &[&reader], &agent()).await,
            [admitted],
            "an agent under {cap:?}"
        );
        assert_eq!(
            members(&h, id.as_str(), &[&reader], &RequestActor::Human).await,
            [true],
            "a person is never capped"
        );
    }
}

#[tokio::test]
async fn a_role_grant_admits_the_roles_holders() {
    let role = unique("project-role");
    let holder = person("project-role-holder");
    let other = person("project-role-other");
    let h = harness_with(
        allow(),
        GroupSource::new(&[]),
        Arc::new(TempDir::new().expect("tempdir")),
        RoleDirectory::default().with_role(&role, &[&holder.id]),
    )
    .await;
    let owner = person("project-role-owner");
    let id = folder(&h, &owner, None).await;
    let pool = test_db_pool().await;
    let mut conn = pool.write_pool().acquire().await.expect("acquire");
    h.repos
        .grants
        .insert(
            &mut conn,
            NewGrant {
                target: GrantTarget::Folder(id.clone()),
                subject_kind: "role".to_owned(),
                subject_value: role.clone(),
                subject_display: None,
                access_level: AccessLevel::View,
                granted_by: owner.id.clone(),
                valid_until: None,
                trace_id: TraceId::generate(),
                reason: None,
                via_agent: None,
            },
        )
        .await
        .expect("role grant");
    drop(conn);
    assert_eq!(
        members(&h, id.as_str(), &[&holder, &other], &RequestActor::Human).await,
        [true, false]
    );
}
