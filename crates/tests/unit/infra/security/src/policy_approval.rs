//! `ApprovalRepository` and `wait_for_decision` — the rendezvous behind
//! `Decision::Pending`.
//!
//! `require_approval` is registered but not enabled by
//! `GovernanceConfig::defaults`, so nothing exercises this path accidentally.
//! Its two failure modes are both silent: releasing a call that was never
//! approved, or wedging one that was. These drive every outcome of the wait
//! against a real row rather than a stub.
//!
//! `hold` is set to a few milliseconds throughout. The poll sleeps
//! `POLL_INTERVAL.min(deadline - now)`, so a short hold costs one query rather
//! than the full 500ms interval, and the wait's own bound is what is under test
//! rather than the clock.

#![allow(clippy::all, clippy::pedantic, clippy::nursery, clippy::cargo)]

use std::time::Duration;

use chrono::{SubsecRound, Utc};
use systemprompt_governance::policy::{
    ApprovalOutcome, ApprovalRepository, ApprovalRequest, ApprovalStatus, ApprovalVerdict,
    NewApprovalRequest, SealedAllow, args_digest, wait_for_decision,
};
use systemprompt_identifiers::{CallId, McpServerId, McpToolName, SessionId, TraceId, UserId};
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_db_pool};

async fn repo() -> ApprovalRepository {
    ensure_test_bootstrap();
    let db = test_db_pool().await;
    let pool = db.pool();
    ApprovalRepository::new((*pool).clone())
}

fn call_id() -> CallId {
    CallId::generate()
}

fn arguments() -> serde_json::Value {
    serde_json::json!({ "to": "someone@example.com", "subject": "hello" })
}

fn requester() -> UserId {
    UserId::new("approval-test-user")
}

async fn open_pending(repo: &ApprovalRepository, call: &CallId, expires_in_seconds: u64) {
    let args = arguments();
    let user = requester();
    let session = SessionId::new("sess-approval-test");
    let tool = McpToolName::new("email_send");
    let server = McpServerId::new("test-server");
    let trace = TraceId::new("trace-approval-test");
    repo.open(&NewApprovalRequest {
        call_id: call,
        tool_name: &tool,
        server_name: &server,
        target: None,
        arguments: &args,
        requested_by: &user,
        session_id: Some(&session),
        trace_id: Some(&trace),
        rule: "require_approval",
        expires_in_seconds,
    })
    .await
    .expect("open the hold");
}

async fn record(
    call: &CallId,
    status: ApprovalStatus,
    approver: &UserId,
    window: chrono::Duration,
) -> Option<ApprovalRequest> {
    let db = test_db_pool().await;
    let mut conn = db.pool().acquire().await.expect("acquire a connection");
    let decided_at = Utc::now().trunc_subsecs(6);
    ApprovalRepository::record_decision_in(
        &mut conn,
        call,
        &ApprovalVerdict {
            status,
            approver_id: approver,
            approver_username: "approver",
            note: Some("test verdict"),
            decided_at,
            admits: status.allows().then(|| SealedAllow {
                admits_until: decided_at + window,
                seal: "test-seal",
            }),
        },
    )
    .await
    .expect("record the decision")
}

async fn answer(_repo: &ApprovalRepository, call: &CallId, status: ApprovalStatus) {
    record(call, status, &requester(), chrono::Duration::seconds(60)).await;
}

const SHORT_HOLD: Duration = Duration::from_millis(50);

#[tokio::test]
async fn an_approved_call_is_released_and_carries_its_approver() {
    let repo = repo().await;
    let call = call_id();
    open_pending(&repo, &call, 60).await;
    answer(&repo, &call, ApprovalStatus::Approved).await;

    match wait_for_decision(&repo, &call, SHORT_HOLD, &requester()).await {
        ApprovalOutcome::Approved(request) => {
            assert_eq!(
                request.approver_username.as_deref(),
                Some("approver"),
                "the release must name who approved it, or the audit trail cannot"
            );
            assert!(request.decided_at.is_some());
        },
        other => panic!("expected Approved, got {other:?}"),
    }
}

#[tokio::test]
async fn a_denied_call_is_refused_and_carries_its_approver() {
    let repo = repo().await;
    let call = call_id();
    open_pending(&repo, &call, 60).await;
    answer(&repo, &call, ApprovalStatus::Denied).await;

    match wait_for_decision(&repo, &call, SHORT_HOLD, &requester()).await {
        ApprovalOutcome::Denied(request) => {
            assert_eq!(request.approver_username.as_deref(), Some("approver"));
        },
        other => panic!("expected Denied, got {other:?}"),
    }
}

// Why: the deadline on the row decides, not the status column. The sweep job
// that flips Pending to Expired may not have run, and a call whose approval
// window has closed must not keep waiting on a human who can no longer answer.
#[tokio::test]
async fn a_pending_row_past_its_deadline_is_expired_without_waiting_for_the_sweep() {
    let repo = repo().await;
    let call = call_id();
    open_pending(&repo, &call, 0).await;

    let found = repo.find(&call).await.expect("find").expect("row");
    assert_eq!(
        found.status,
        ApprovalStatus::Pending,
        "control: the sweep has not run, so the column still says pending"
    );

    match wait_for_decision(&repo, &call, SHORT_HOLD, &requester()).await {
        ApprovalOutcome::Expired(_) => {},
        other => panic!("expected Expired from the row's own deadline, got {other:?}"),
    }
}

// Why: an unanswered call is handed back to the client as an MRTR round and
// re-enters the wait on retry, so the hold expiring is not a refusal — it must
// stay distinguishable from Denied and from Expired.
#[tokio::test]
async fn an_unanswered_call_is_still_pending_when_the_hold_runs_out() {
    let repo = repo().await;
    let call = call_id();
    open_pending(&repo, &call, 3600).await;

    match wait_for_decision(&repo, &call, SHORT_HOLD, &requester()).await {
        ApprovalOutcome::StillPending(request) => {
            assert_eq!(request.status, ApprovalStatus::Pending);
            assert!(request.approver_id.is_none(), "nobody answered it");
        },
        other => panic!("expected StillPending, got {other:?}"),
    }
}

// Why: a call waiting on a row that no longer exists must fail closed. The row
// vanishing is not consent, and releasing the call would let an unapproved tool
// run because a delete happened at the wrong moment.
#[tokio::test]
async fn a_call_id_that_was_never_opened_is_not_released() {
    let repo = repo().await;
    let call = call_id();

    match wait_for_decision(&repo, &call, SHORT_HOLD, &requester()).await {
        ApprovalOutcome::Missing => {},
        other => panic!("a call with no approval row must not be released, got {other:?}"),
    }
}

#[tokio::test]
async fn expire_due_sweeps_only_rows_past_their_deadline() {
    let repo = repo().await;
    let overdue = call_id();
    let live = call_id();
    open_pending(&repo, &overdue, 0).await;
    open_pending(&repo, &live, 3600).await;

    let swept = repo.expire_due(10_000).await.expect("sweep");
    assert!(swept.iter().any(|expired| expired.call_id == overdue));
    assert!(swept.iter().all(|expired| expired.call_id != live));

    let overdue_row = repo.find(&overdue).await.expect("find").expect("row");
    let live_row = repo.find(&live).await.expect("find").expect("row");
    assert_eq!(overdue_row.status, ApprovalStatus::Expired);
    assert_eq!(
        live_row.status,
        ApprovalStatus::Pending,
        "a hold still inside its window must survive the sweep"
    );
}

#[tokio::test]
async fn pending_holds_are_listed_for_a_human_to_answer() {
    let repo = repo().await;
    let call = call_id();
    open_pending(&repo, &call, 3600).await;

    let pending = repo.list_pending(200).await.expect("list_pending");

    assert!(
        pending.iter().any(|r| r.call_id == call),
        "an open hold must appear in the queue, or nobody can approve it"
    );
}

#[tokio::test]
async fn recording_a_call_that_does_not_exist_reports_rather_than_inventing_one() {
    let resolved = record(
        &CallId::new("call-that-was-never-opened"),
        ApprovalStatus::Approved,
        &requester(),
        chrono::Duration::seconds(60),
    )
    .await;

    assert!(
        resolved.is_none(),
        "approving a call that was never held must not create one"
    );
}

#[tokio::test]
async fn another_callers_wait_reads_the_held_call_as_missing() {
    let repo = repo().await;
    let call = call_id();
    open_pending(&repo, &call, 60).await;
    answer(&repo, &call, ApprovalStatus::Approved).await;

    match wait_for_decision(&repo, &call, SHORT_HOLD, &UserId::new("someone-else")).await {
        ApprovalOutcome::Missing => {},
        other => panic!("another caller must learn nothing of the held call, got {other:?}"),
    }
}

#[tokio::test]
async fn an_allow_recorded_by_anyone_but_the_requester_is_not_released() {
    let repo = repo().await;
    let call = call_id();
    open_pending(&repo, &call, 60).await;
    record(
        &call,
        ApprovalStatus::Approved,
        &UserId::new("approver-test-user"),
        chrono::Duration::seconds(60),
    )
    .await
    .expect("the hold was pending");

    match wait_for_decision(&repo, &call, SHORT_HOLD, &requester()).await {
        ApprovalOutcome::Denied(_) => {},
        other => panic!("an allow by another decider must not release the call, got {other:?}"),
    }
}

#[tokio::test]
async fn an_allow_past_its_window_reads_as_expired() {
    let repo = repo().await;
    let call = call_id();
    open_pending(&repo, &call, 60).await;
    record(
        &call,
        ApprovalStatus::Approved,
        &requester(),
        chrono::Duration::seconds(-1),
    )
    .await
    .expect("the hold was pending");

    match wait_for_decision(&repo, &call, SHORT_HOLD, &requester()).await {
        ApprovalOutcome::Expired(_) => {},
        other => panic!("an allow past its window must not release the call, got {other:?}"),
    }
}

#[tokio::test]
async fn an_allow_without_its_window_and_seal_is_refused_by_the_table() {
    let repo = repo().await;
    let call = call_id();
    open_pending(&repo, &call, 60).await;
    let db = test_db_pool().await;
    let raw = sqlx::query(
        "UPDATE approval_requests SET status = 'approved', approver_id = requested_by, \
         decided_at = NOW() WHERE call_id = $1",
    )
    .bind(call.as_str())
    .execute(db.pool().as_ref())
    .await;
    assert!(
        raw.is_err(),
        "the CHECK refuses an allow with no marker, window or seal"
    );
    let row = repo.find(&call).await.expect("find").expect("row");
    assert_eq!(row.status, ApprovalStatus::Pending);
}

// Why: the digest is what ties an approval to the exact arguments a human saw.
// If it varied with key order, a re-serialised payload would look like a
// different call and the approval would not match it.
#[tokio::test]
async fn the_argument_digest_ignores_key_order_but_not_values() {
    let a = serde_json::json!({ "to": "x@example.com", "subject": "hi" });
    let b = serde_json::json!({ "subject": "hi", "to": "x@example.com" });
    let different = serde_json::json!({ "to": "y@example.com", "subject": "hi" });

    assert_eq!(
        args_digest(&a),
        args_digest(&b),
        "the same arguments in a different key order are the same call"
    );
    assert_ne!(
        args_digest(&a),
        args_digest(&different),
        "different arguments must not share an approval"
    );
}

// Why: the engine that runs a held call checks an allow against
// `input_hash` of its input, and the store binds it with `args_digest`; if
// the two drifted, every allow would be refused.
#[tokio::test]
async fn the_engine_input_hash_is_the_stored_argument_digest() {
    let nested = serde_json::json!({ "b": [1, { "z": null, "a": "x" }], "a": true, "n": 1.5 });
    assert_eq!(
        systemprompt_models::sessions::input_hash(&nested),
        args_digest(&nested)
    );
    assert_eq!(
        systemprompt_models::sessions::input_hash(&arguments()),
        args_digest(&arguments())
    );
}

#[tokio::test]
async fn coverage_recent_decisions_preserve_audit_fields_and_exclude_pending_calls() {
    let repo = repo().await;
    let approved = call_id();
    let pending = call_id();
    open_pending(&repo, &approved, 60).await;
    open_pending(&repo, &pending, 60).await;
    answer(&repo, &approved, ApprovalStatus::Approved).await;
    let rows = repo.list_decided(100_000).await.expect("recent decisions");
    let row = rows
        .iter()
        .find(|r| r.call_id == approved)
        .expect("approved row");
    assert_eq!(row.status, ApprovalStatus::Approved);
    assert_eq!(row.tool_name, "email_send");
    assert_eq!(row.server_name, "test-server");
    assert_eq!(row.arguments, arguments());
    assert_eq!(row.args_digest, args_digest(&arguments()));
    assert_eq!(row.requested_by.as_str(), "approval-test-user");
    assert_eq!(
        row.session_id.as_ref().map(SessionId::as_str),
        Some("sess-approval-test")
    );
    assert_eq!(
        row.trace_id.as_ref().map(TraceId::as_str),
        Some("trace-approval-test")
    );
    assert_eq!(row.rule, "require_approval");
    assert_eq!(
        row.approver_id.as_ref().map(UserId::as_str),
        Some("approval-test-user")
    );
    assert_eq!(row.approver_username.as_deref(), Some("approver"));
    assert_eq!(row.decision_note.as_deref(), Some("test verdict"));
    assert!(row.decided_at.is_some());
    assert!(!rows.iter().any(|r| r.call_id == pending));
    assert!(repo.list_decided(0).await.unwrap().is_empty());
    answer(&repo, &pending, ApprovalStatus::Denied).await;
}

#[tokio::test]
async fn coverage_reopening_a_call_preserves_its_original_arguments_and_decision() {
    let repo = repo().await;
    let call = call_id();
    open_pending(&repo, &call, 60).await;
    answer(&repo, &call, ApprovalStatus::Denied).await;
    let before = repo.find(&call).await.unwrap().unwrap();
    open_pending(&repo, &call, 3600).await;
    let after = repo.find(&call).await.unwrap().unwrap();
    assert_eq!(after.status, ApprovalStatus::Denied);
    assert_eq!(after.expires_at, before.expires_at);
    assert_eq!(after.created_at, before.created_at);
    assert_eq!(after.decided_at, before.decided_at);
    assert_eq!(after.args_digest, before.args_digest);
}

#[tokio::test]
async fn coverage_an_expired_or_already_decided_call_cannot_be_approved() {
    let repo = repo().await;
    for expired in [false, true] {
        let call = call_id();
        open_pending(&repo, &call, if expired { 0 } else { 60 }).await;
        if !expired {
            answer(&repo, &call, ApprovalStatus::Denied).await;
        }
        let approver = UserId::new("late-approver");
        let changed = record(
            &call,
            ApprovalStatus::Approved,
            &approver,
            chrono::Duration::seconds(60),
        )
        .await;
        assert!(changed.is_none());
        let row = repo.find(&call).await.unwrap().unwrap();
        assert_ne!(row.status, ApprovalStatus::Approved);
        assert_ne!(
            row.approver_id.as_ref().map(UserId::as_str),
            Some("late-approver")
        );
    }
}
