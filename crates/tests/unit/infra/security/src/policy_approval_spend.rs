//! `ApprovalRepository::update_spent`: an allowed held call is spent once,
//! and only by a spend naming its session, requester, server, tool, argument
//! digest and sealed decision (its status included) exactly, inside the allow's
//! window; a pending or denied call, an allow past its window and an allow
//! recorded by anyone but its requester are never spent.

#![allow(clippy::all, clippy::pedantic, clippy::nursery, clippy::cargo)]

use chrono::{DateTime, SubsecRound, Utc};
use systemprompt_governance::policy::{
    ApprovalRepository, ApprovalStatus, ApprovalVerdict, HeldSpend, NewApprovalRequest,
    SealedAllow, VerifiedAllow, args_digest,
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
    status: ApprovalStatus,
    decided_at: DateTime<Utc>,
    admits_until: DateTime<Utc>,
}

const SEAL: &str = "test-seal";

impl Held {
    fn spend(&self) -> HeldSpend<'_> {
        HeldSpend {
            call_id: &self.call_id,
            context_id: Some(&self.context_id),
            requested_by: &self.requester,
            server: &self.target.server,
            tool: &self.target.tool,
            args_digest: &self.digest,
            allow: VerifiedAllow {
                status: self.status,
                decided_at: self.decided_at,
                admits_until: self.admits_until,
                seal: SEAL,
            },
        }
    }
}

async fn held(decision: Option<ApprovalStatus>) -> Held {
    held_by(decision, None, chrono::Duration::seconds(900)).await
}

async fn held_by(
    decision: Option<ApprovalStatus>,
    approver: Option<UserId>,
    window: chrono::Duration,
) -> Held {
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
    let decided_at = Utc::now().trunc_subsecs(6);
    let admits_until = decided_at + window;
    if let Some(status) = decision {
        let approver = approver.unwrap_or_else(|| requester.clone());
        ApprovalRepository::record_decision_in(
            &mut conn,
            &call_id,
            &ApprovalVerdict {
                status,
                approver_id: &approver,
                approver_username: "approver",
                note: None,
                decided_at,
                admits: status.allows().then(|| SealedAllow {
                    admits_until,
                    seal: SEAL,
                }),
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
        status: decision.unwrap_or(ApprovalStatus::Pending),
        decided_at,
        admits_until,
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
            context_id: Some(&other_context),
            ..base
        },
        HeldSpend {
            context_id: None,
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
        HeldSpend {
            allow: VerifiedAllow {
                status: ApprovalStatus::AllowedForSession,
                ..base.allow
            },
            ..base
        },
        HeldSpend {
            allow: VerifiedAllow {
                seal: "forged-seal",
                ..base.allow
            },
            ..base
        },
        HeldSpend {
            allow: VerifiedAllow {
                decided_at: base.allow.decided_at + chrono::Duration::seconds(1),
                ..base.allow
            },
            ..base
        },
        HeldSpend {
            allow: VerifiedAllow {
                admits_until: base.allow.admits_until + chrono::Duration::seconds(60),
                ..base.allow
            },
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

#[tokio::test]
async fn an_allow_past_its_window_is_never_spent() {
    let held = held_by(
        Some(ApprovalStatus::Approved),
        None,
        chrono::Duration::seconds(-1),
    )
    .await;
    assert!(!held.repo.update_spent(&held.spend()).await.expect("spend"));
}

#[tokio::test]
async fn an_allow_recorded_by_anyone_but_its_requester_is_never_spent() {
    let held = held_by(
        Some(ApprovalStatus::Approved),
        Some(UserId::new("spend-test-admin")),
        chrono::Duration::seconds(900),
    )
    .await;
    assert!(!held.repo.update_spent(&held.spend()).await.expect("spend"));
}
