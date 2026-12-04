//! `ApprovalRepository::update_spent`: an allowed held call is spent once,
//! and only by a spend naming its session, requester, server, tool and
//! argument digest exactly; a pending or denied call is never spent.

#![allow(clippy::all, clippy::pedantic, clippy::nursery, clippy::cargo)]

use systemprompt_governance::policy::{
    ApprovalRepository, ApprovalStatus, ApprovalVerdict, HeldSpend, NewApprovalRequest, args_digest,
};
use systemprompt_identifiers::{CallId, ContextId, McpServerId, McpToolName, UserId};
use systemprompt_models::sessions::HeldTarget;
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_db_pool};

struct Held {
    repo: ApprovalRepository,
    call_id: CallId,
    context_id: ContextId,
    requester: UserId,
    target: HeldTarget,
    digest: String,
}

impl Held {
    fn spend(&self) -> HeldSpend<'_> {
        HeldSpend {
            call_id: &self.call_id,
            context_id: &self.context_id,
            requested_by: &self.requester,
            server: &self.target.server,
            tool: &self.target.tool,
            args_digest: &self.digest,
        }
    }
}

async fn held(decision: Option<ApprovalStatus>) -> Held {
    ensure_test_bootstrap();
    let db = test_db_pool().await;
    let pool = db.pool();
    let repo = ApprovalRepository::new((*pool).clone());
    let call_id = CallId::generate();
    let context_id = ContextId::generate();
    let requester = UserId::new("spend-test-user");
    let target = HeldTarget {
        server: McpServerId::new("calendar"),
        tool: McpToolName::new("create_event"),
    };
    let arguments = serde_json::json!({ "title": "standup" });
    repo.open_unique(&NewApprovalRequest {
        call_id: &call_id,
        tool_name: &target.governed_name(),
        server_name: &McpServerId::new("engine"),
        target: Some(&target),
        arguments: &arguments,
        requested_by: &requester,
        session_id: None,
        trace_id: None,
        rule: "remote_session_ask",
        expires_in_seconds: 900,
    })
    .await
    .expect("open the hold");
    let mut conn = pool.acquire().await.expect("acquire a connection");
    assert!(
        ApprovalRepository::update_context_in(&mut conn, &call_id, &context_id, &requester)
            .await
            .expect("link the session")
    );
    if let Some(status) = decision {
        let approver = UserId::new("spend-test-approver");
        repo.resolve(
            &call_id,
            &ApprovalVerdict {
                status,
                approver_id: &approver,
                approver_username: "approver",
                note: None,
            },
        )
        .await
        .expect("decide the hold")
        .expect("the hold was pending");
    }
    Held {
        repo,
        call_id,
        context_id,
        requester,
        target,
        digest: args_digest(&arguments),
    }
}

#[tokio::test]
async fn an_allow_is_spent_once() {
    for status in [ApprovalStatus::Approved, ApprovalStatus::AllowedForSession] {
        let held = held(Some(status)).await;
        assert!(held.repo.update_spent(&held.spend()).await.expect("spend"));
        assert!(
            !held
                .repo
                .update_spent(&held.spend())
                .await
                .expect("spend again")
        );
    }
}

#[tokio::test]
async fn concurrent_spends_of_one_allow_spend_it_once() {
    let held = held(Some(ApprovalStatus::Approved)).await;
    let first = held.spend();
    let second = held.spend();
    let (a, b) = tokio::join!(
        held.repo.update_spent(&first),
        held.repo.update_spent(&second),
    );
    let spent = [a.expect("spend"), b.expect("spend")]
        .iter()
        .filter(|s| **s)
        .count();
    assert_eq!(spent, 1);
}

#[tokio::test]
async fn a_spend_differing_in_any_field_spends_nothing() {
    let held = held(Some(ApprovalStatus::Approved)).await;
    let other_call = CallId::generate();
    let other_context = ContextId::generate();
    let other_user = UserId::new("spend-test-intruder");
    let other_server = McpServerId::new("calendar2");
    let other_tool = McpToolName::new("delete_event");
    let other_digest = args_digest(&serde_json::json!({ "title": "retro" }));
    let base = held.spend();
    let mismatched = [
        HeldSpend {
            call_id: &other_call,
            ..base
        },
        HeldSpend {
            context_id: &other_context,
            ..base
        },
        HeldSpend {
            requested_by: &other_user,
            ..base
        },
        HeldSpend {
            server: &other_server,
            ..base
        },
        HeldSpend {
            tool: &other_tool,
            ..base
        },
        HeldSpend {
            args_digest: &other_digest,
            ..base
        },
    ];
    for spend in &mismatched {
        assert!(!held.repo.update_spent(spend).await.expect("spend"));
    }
    assert!(
        held.repo
            .update_spent(&base)
            .await
            .expect("the exact spend")
    );
}

#[tokio::test]
async fn a_call_not_allowed_is_never_spent() {
    for decision in [None, Some(ApprovalStatus::Denied)] {
        let held = held(decision).await;
        assert!(!held.repo.update_spent(&held.spend()).await.expect("spend"));
    }
}
