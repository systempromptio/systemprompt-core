//! A document notice reaches a recipient only when the authz hook allows their
//! read: a comment-level recipient the policy denies receives nothing for a
//! share, a mention or an opened proposal, and an allowed one still does; a
//! folder share follows the same rule.

use std::sync::Arc;

use systemprompt_extension::{ResourceVisibility, Visibility};
use systemprompt_files::DocumentsConfig;
use systemprompt_files::documents::DocumentVisibility;
use systemprompt_files::documents::models::{CommentAnchor, GrantTarget};
use systemprompt_files::documents::service::{CommentRequest, ShareRequest};
use systemprompt_governance::authz::{AuthzDecision, AuthzDecisionHook, AuthzRequest, DenyReason};
use systemprompt_identifiers::{DocumentId, UserId};
use systemprompt_models::documents::AccessLevel;
use systemprompt_models::notifications::{
    NOTIFICATIONS_CONSUMER, NotificationEvent, NotificationKind, SubjectRef,
};
use systemprompt_test_fixtures::test_db_pool;
use tempfile::TempDir;

use crate::documents_proposals::{folder, grant, memo, outline, propose_as, rewrite};
use crate::documents_service_fixture::{
    GroupSource, Harness, RoleDirectory, api_author, harness_configured, person, trace,
};

#[derive(Debug)]
struct ReaderDenyHook {
    denied: UserId,
}

#[async_trait::async_trait]
impl AuthzDecisionHook for ReaderDenyHook {
    async fn evaluate(&self, req: AuthzRequest) -> AuthzDecision {
        self.probe(req).await
    }

    async fn probe(&self, req: AuthzRequest) -> AuthzDecision {
        if req.user_id == self.denied {
            AuthzDecision::Deny {
                reason: DenyReason::HookUnavailable {
                    policy: "reader-deny".to_owned(),
                    detail: "this reader may not read documents".to_owned(),
                },
                policy: "reader-deny".to_owned(),
            }
        } else {
            AuthzDecision::Allow
        }
    }
}

async fn facts_about(document: &DocumentId, kind: &str) -> Vec<NotificationEvent> {
    let db = test_db_pool().await;
    let rows: Vec<serde_json::Value> = sqlx::query_scalar(
        "SELECT fact->'data' FROM event_outbox \
         WHERE consumer = $1 AND channel = 'fact' \
         AND fact->'data'->>'kind' = $2 AND fact::text LIKE '%' || $3 || '%'",
    )
    .bind(NOTIFICATIONS_CONSUMER)
    .bind(kind)
    .bind(document.as_str())
    .fetch_all(db.write_pool().as_ref())
    .await
    .expect("outbox facts");
    rows.into_iter()
        .map(|row| serde_json::from_value(row).expect("the fact decodes as an event"))
        .collect()
}

async fn delivered(h: &Harness, event: &NotificationEvent, readers: &[UserId]) -> Vec<bool> {
    let visibility = DocumentVisibility::new(Arc::clone(&h.access), Arc::clone(&h.repos));
    let mut seen = vec![true; readers.len()];
    for subject in &event.subjects {
        let verdicts = visibility
            .visible_many(subject, readers)
            .await
            .expect("visibility");
        for (seen, verdict) in seen.iter_mut().zip(verdicts) {
            *seen &= matches!(verdict, Visibility::Visible { .. });
        }
    }
    seen
}

#[tokio::test]
async fn a_recipient_the_policy_denies_receives_no_share_mention_or_proposal_notice() {
    let owner = person("policy-notice-owner");
    let proposer = person("policy-notice-proposer");
    let allowed = person("policy-notice-allowed");
    let denied = person("policy-notice-denied");
    let h = harness_configured(
        Arc::new(ReaderDenyHook {
            denied: denied.id.clone(),
        }),
        GroupSource::new(&[]),
        Arc::new(TempDir::new().expect("tempdir")),
        RoleDirectory::default().with_role("admin", &[&allowed.id, &denied.id]),
        DocumentsConfig::default(),
    )
    .await;
    let (document, _) = memo(&h, &owner, None).await;
    for reader in [&allowed, &denied, &proposer] {
        grant(&h, &owner, &document, reader, AccessLevel::Comment).await;
    }
    let projection = outline(&h, &owner, &document, None).await;
    let node = projection
        .nodes()
        .find(|node| node.children.is_empty() && node.text.as_deref() == Some("alpha"))
        .expect("alpha block");
    h.service
        .create_comment(
            &owner,
            CommentRequest {
                document: document.clone(),
                anchor: Some(CommentAnchor {
                    node: node.id.clone(),
                    find: None,
                    nth: None,
                    cells: None,
                }),
                range: None,
                body: format!(
                    "please read @[A](user:{}) @[D](user:{})",
                    allowed.id, denied.id
                ),
                mentions: vec![allowed.id.clone(), denied.id.clone()],
                parent_id: None,
                mention_options: vec![],
            },
            &trace(),
        )
        .await
        .expect("comment");
    let proposed = propose_as(
        &h,
        &proposer,
        &document,
        vec![rewrite(&projection, "beta", "BETA")],
        api_author(),
    )
    .await
    .expect("propose");

    let readers = [allowed.id.clone(), denied.id.clone()];
    for kind in [
        NotificationKind::SHARED,
        NotificationKind::MENTIONED,
        NotificationKind::PROPOSAL_OPENED,
    ] {
        let facts = facts_about(&document, kind).await;
        assert!(!facts.is_empty(), "a {kind} fact was recorded");
        for event in &facts {
            assert_eq!(
                delivered(&h, event, &readers).await,
                vec![true, false],
                "{kind}: the allowed reader receives it and the denied one does not"
            );
        }
    }
    h.service
        .proposal(&allowed, &proposed.proposal.id, &trace())
        .await
        .expect("the allowed reader can open the proposal");
}

#[tokio::test]
async fn a_folder_grantee_the_policy_denies_receives_no_folder_share_notice() {
    let owner = person("policy-folder-owner");
    let allowed = person("policy-folder-allowed");
    let denied = person("policy-folder-denied");
    let h = harness_configured(
        Arc::new(ReaderDenyHook {
            denied: denied.id.clone(),
        }),
        GroupSource::new(&[]),
        Arc::new(TempDir::new().expect("tempdir")),
        RoleDirectory::default().with_role("admin", &[&allowed.id, &denied.id]),
        DocumentsConfig::default(),
    )
    .await;
    let shared = folder(&h, &owner, None).await;
    for reader in [&allowed, &denied] {
        h.service
            .share(
                &owner,
                ShareRequest {
                    target: GrantTarget::Folder(shared.clone()),
                    subject_kind: "user".to_owned(),
                    subject_value: reader.id.to_string(),
                    subject_display: None,
                    level: AccessLevel::Comment,
                    valid_until: None,
                    message: None,
                    via_agent: None,
                },
                &trace(),
            )
            .await
            .expect("share the folder");
    }

    let visibility = DocumentVisibility::new(Arc::clone(&h.access), Arc::clone(&h.repos));
    let verdicts = visibility
        .visible_many(
            &SubjectRef::new("folder", shared.as_str()),
            &[allowed.id.clone(), denied.id.clone()],
        )
        .await
        .expect("visibility");
    assert_eq!(
        verdicts
            .iter()
            .map(|verdict| matches!(verdict, Visibility::Visible { .. }))
            .collect::<Vec<_>>(),
        vec![true, false],
        "the allowed grantee sees the folder share and the denied one does not"
    );
}
