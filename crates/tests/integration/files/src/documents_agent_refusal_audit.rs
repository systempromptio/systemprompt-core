//! An agent hard-rule refusal on a document write is recorded once as a deny
//! decision; the ask-time check and an allowed write record none.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;

use systemprompt_files::DocumentsConfig;
use systemprompt_files::documents::agents::{
    AgentAccessPolicy, AgentActor, AgentCap, AgentCapability, AgentRefusal, DocumentContext,
};
use systemprompt_files::documents::service::{NewFolderRequest, PublicLinkRequest};
use systemprompt_identifiers::{
    DocumentFolderId, DocumentId, DocumentInviteId, PublicLinkId, TraceId,
};
use systemprompt_models::documents::EditOp;
use systemprompt_models::sessions::DriveWrite;
use systemprompt_test_fixtures::test_db_pool;

use crate::documents_agent_fixture::{agent_harness, agent_refusal, as_agent, document};
use crate::documents_agent_moves::Hooks;
use crate::documents_service_fixture::{
    GroupSource, Harness, RoleDirectory, allow, create, harness_with_policy, person, trace, unique,
};

struct Recorded {
    decision: String,
    actor_kind: String,
    actor_id: String,
    reason: String,
    rules: String,
}

async fn recorded(h: &Harness, trace: &TraceId) -> Vec<Recorded> {
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT decision::text, actor_kind::text, actor_id, reason, evaluated_rules::text FROM \
         governance_decisions WHERE trace_id = $1 AND policy = 'agent_hard_rule'",
    )
    .bind(trace.as_str())
    .fetch_all(h.db.write_pool().as_ref())
    .await
    .expect("read decisions");
    rows.into_iter()
        .map(|(decision, actor_kind, actor_id, reason, rules)| Recorded {
            decision,
            actor_kind,
            actor_id,
            reason,
            rules,
        })
        .collect()
}

async fn refusing(allows: Vec<AgentCapability>) -> Harness {
    agent_harness(
        AgentCap::Edit,
        allows,
        RoleDirectory::default(),
        DocumentsConfig::default(),
    )
    .await
}

#[tokio::test]
async fn a_refused_agent_trash_is_recorded_once_without_content() {
    let h = refusing(Vec::new()).await;
    let owner = person("audit-trash-owner");
    let marker = unique("audit-content-marker");
    let mut request = create("blank-text", None);
    request.ops = vec![EditOp::SetText {
        text: format!("{marker}\n"),
    }];
    let id = h
        .service
        .create_from_template(&owner, request, &trace())
        .await
        .expect("create")
        .0
        .id;
    let trace = trace();

    let refused = as_agent(h.service.trash(&owner, &id, &trace))
        .await
        .expect_err("the policy allows no trash");
    assert!(matches!(
        agent_refusal(&refused),
        Some(AgentRefusal::HardRule {
            capability: AgentCapability::Trash,
            ..
        })
    ));

    let rows = recorded(&h, &trace).await;
    assert_eq!(rows.len(), 1, "one record per refusal");
    let row = &rows[0];
    assert_eq!(row.decision, "deny");
    assert_eq!(row.actor_kind, "agent");
    assert!(row.actor_id.contains("claude-code"), "{}", row.actor_id);
    assert!(row.reason.contains("trash"), "{}", row.reason);
    assert!(row.reason.contains("delete"), "{}", row.reason);
    assert!(row.rules.contains(id.as_str()), "{}", row.rules);
    assert!(!row.reason.contains(&marker), "{}", row.reason);
    assert!(!row.rules.contains(&marker), "{}", row.rules);
}

#[tokio::test]
async fn the_ask_time_check_records_nothing_and_refuses_as_the_write_does() {
    let h = refusing(Vec::new()).await;
    let owner = person("audit-check-owner");
    let id = document(&h, &owner).await;
    let write = DriveWrite::Trash {
        document_id: id.clone(),
    };
    let check_trace = trace();

    let checked = as_agent(h.service.check_drive_write(&owner, &write, &check_trace))
        .await
        .expect_err("the check refuses the trash");
    assert!(
        recorded(&h, &check_trace).await.is_empty(),
        "a check records nothing"
    );

    let write_trace = trace();
    let written = as_agent(h.service.trash(&owner, &id, &write_trace))
        .await
        .expect_err("the write refuses the trash");
    assert_eq!(agent_refusal(&checked), agent_refusal(&written));
    assert_eq!(recorded(&h, &write_trace).await.len(), 1);
}

#[tokio::test]
async fn an_allowed_agent_trash_records_nothing() {
    let h = refusing(vec![AgentCapability::Trash]).await;
    let owner = person("audit-allowed-owner");
    let id: DocumentId = document(&h, &owner).await;
    let trace = trace();

    as_agent(h.service.trash(&owner, &id, &trace))
        .await
        .expect("the policy allows the trash");
    assert!(recorded(&h, &trace).await.is_empty());
}

#[tokio::test]
async fn a_move_the_policy_refuses_is_recorded_once() {
    let hooks = Arc::new(Hooks::default());
    let h = harness_with_policy(
        test_db_pool().await,
        (allow(), GroupSource::new(&[]), RoleDirectory::default()),
        Arc::new(tempfile::TempDir::new().expect("tempdir")),
        DocumentsConfig::default(),
        Some(Arc::clone(&hooks)
            as Arc<
                dyn systemprompt_files::documents::agents::AgentAccessPolicy,
            >),
    );
    let owner = person("audit-move-owner");
    let fenced = h
        .service
        .create_folder(
            &owner,
            NewFolderRequest {
                parent: None,
                name: unique("audit-fenced"),
            },
            &trace(),
        )
        .await
        .expect("folder");
    if let Ok(mut blocked) = hooks.blocked.lock() {
        blocked.push(fenced.id.to_string());
    }
    let id = document(&h, &owner).await;
    let move_trace = trace();

    let refused = h
        .service
        .move_to(&owner, &id, Some(&fenced.id), &move_trace)
        .await
        .expect_err("the policy refuses the move");
    assert!(matches!(
        agent_refusal(&refused),
        Some(AgentRefusal::MoveRefused { .. })
    ));
    let rows = recorded(&h, &move_trace).await;
    assert_eq!(rows.len(), 1);
    assert!(rows[0].reason.contains("move_policy"), "{}", rows[0].reason);
    assert!(rows[0].reason.contains("move"), "{}", rows[0].reason);
}

#[derive(Default)]
struct FencedTrash {
    fenced: Mutex<Vec<DocumentFolderId>>,
}

#[async_trait]
impl AgentAccessPolicy for FencedTrash {
    fn name(&self) -> &'static str {
        "fenced-trash"
    }

    async fn cap(&self, _doc: &DocumentContext, _agent: &AgentActor) -> AgentCap {
        AgentCap::Edit
    }

    async fn allows(
        &self,
        capability: AgentCapability,
        doc: &DocumentContext,
        _agent: &AgentActor,
    ) -> bool {
        let fenced = self.fenced.lock().map(|f| f.clone()).unwrap_or_default();
        capability != AgentCapability::Trash || !doc.folders.iter().any(|f| fenced.contains(f))
    }
}

#[tokio::test]
async fn a_recursive_delete_refused_on_a_member_folder_is_recorded_once() {
    let policy = Arc::new(FencedTrash::default());
    let h = harness_with_policy(
        test_db_pool().await,
        (allow(), GroupSource::new(&[]), RoleDirectory::default()),
        Arc::new(tempfile::TempDir::new().expect("tempdir")),
        DocumentsConfig::default(),
        Some(Arc::clone(&policy) as Arc<dyn AgentAccessPolicy>),
    );
    let owner = person("audit-subtree-owner");
    let root = h
        .service
        .create_folder(
            &owner,
            NewFolderRequest {
                parent: None,
                name: unique("audit-subtree-root"),
            },
            &trace(),
        )
        .await
        .expect("root folder");
    let child = h
        .service
        .create_folder(
            &owner,
            NewFolderRequest {
                parent: Some(root.id.clone()),
                name: unique("audit-subtree-child"),
            },
            &trace(),
        )
        .await
        .expect("child folder");
    if let Ok(mut fenced) = policy.fenced.lock() {
        fenced.push(child.id.clone());
    }
    let delete_trace = trace();

    let refused = as_agent(
        h.service
            .delete_folder(&owner, &root.id, true, &delete_trace),
    )
    .await
    .expect_err("the policy refuses trash on the child folder");
    assert!(matches!(
        agent_refusal(&refused),
        Some(AgentRefusal::HardRule {
            capability: AgentCapability::Trash,
            ..
        })
    ));
    let rows = recorded(&h, &delete_trace).await;
    assert_eq!(rows.len(), 1, "one record for the refused member folder");
    assert_eq!(rows[0].decision, "deny");
    assert!(
        rows[0].reason.contains(child.id.as_str()),
        "{}",
        rows[0].reason
    );
}

fn refused_share(error: &systemprompt_files::documents::DocumentsError) -> bool {
    matches!(
        agent_refusal(error),
        Some(AgentRefusal::HardRule {
            capability: AgentCapability::Share,
            ..
        })
    )
}

#[tokio::test]
async fn refused_external_sharing_acts_are_recorded_once_and_listings_never() {
    let h = refusing(vec![AgentCapability::Share]).await;
    let owner = person("audit-external-owner");
    let id = document(&h, &owner).await;

    let create_trace = trace();
    let created = as_agent(h.service.create_public_link(
        &owner,
        &id,
        PublicLinkRequest::default(),
        &create_trace,
    ))
    .await
    .expect_err("no agent creates a public link");
    assert!(refused_share(&created));
    let rows = recorded(&h, &create_trace).await;
    assert_eq!(rows.len(), 1);
    assert!(
        rows[0].reason.contains("create_public_link"),
        "{}",
        rows[0].reason
    );
    assert!(rows[0].rules.contains(id.as_str()), "{}", rows[0].rules);

    let revoke_trace = trace();
    let revoked = as_agent(h.service.revoke_public_link(
        &owner,
        &id,
        &PublicLinkId::generate(),
        &revoke_trace,
    ))
    .await
    .expect_err("no agent revokes a public link");
    assert!(refused_share(&revoked));
    assert_eq!(recorded(&h, &revoke_trace).await.len(), 1);

    let invite_trace = trace();
    let revoked_invite = as_agent(h.service.revoke_invite(
        &owner,
        &id,
        &DocumentInviteId::generate(),
        &invite_trace,
    ))
    .await
    .expect_err("no agent revokes an invite");
    assert!(refused_share(&revoked_invite));
    assert_eq!(recorded(&h, &invite_trace).await.len(), 1);

    let claim_trace = trace();
    let claimed = as_agent(
        h.service
            .claim_invite(&owner, "unknown-token", None, &claim_trace),
    )
    .await
    .expect_err("no agent claims an invite");
    assert!(refused_share(&claimed));
    assert_eq!(recorded(&h, &claim_trace).await.len(), 1);

    let list_trace = trace();
    let links = as_agent(h.service.list_public_links(&owner, &id, &list_trace))
        .await
        .expect_err("no agent lists public links");
    assert!(refused_share(&links));
    let invites = as_agent(h.service.list_invites(&owner, &id, &list_trace))
        .await
        .expect_err("no agent lists invites");
    assert!(refused_share(&invites));
    assert!(
        recorded(&h, &list_trace).await.is_empty(),
        "a listing records nothing"
    );
}

#[tokio::test]
async fn a_person_sharing_externally_records_no_hard_rule() {
    let h = refusing(Vec::new()).await;
    let owner = person("audit-external-person");
    let id = document(&h, &owner).await;
    let list_trace = trace();

    h.service
        .list_public_links(&owner, &id, &list_trace)
        .await
        .expect("the owner lists their links");
    assert!(recorded(&h, &list_trace).await.is_empty());
}
