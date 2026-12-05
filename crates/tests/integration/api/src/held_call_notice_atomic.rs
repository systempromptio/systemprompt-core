//! A held call no session holds and its owner notice are written together:
//! when the notice cannot be recorded, the hold answers an error and no held
//! call is left behind for a retry to rejoin without a notice.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use async_trait::async_trait;
use systemprompt_agent_runs::approvals::ApprovalLinkRepository;
use systemprompt_agent_runs::sessions::SessionRepository;
use systemprompt_agent_runs::{ApprovalService, SessionService};
use systemprompt_extension::notifications::{
    DynNotificationSink, NotificationSink, NotificationSinkError,
};
use systemprompt_governance::policy::ApprovalRepository;
use systemprompt_identifiers::{McpServerId, McpToolName, UserId};
use systemprompt_models::notifications::{NotificationEvent, SubjectRef};
use systemprompt_test_fixtures::seed_admin_credential;
use systemprompt_traits::HoldRequest;
use systemprompt_users::UserRepository;

use super::common::setup_ctx;
use super::role_held_calls::{SERVER, TOOL, arguments};

struct FailingSink;

#[async_trait]
impl NotificationSink for FailingSink {
    fn is_available(&self) -> bool {
        true
    }

    async fn emit(
        &self,
        _conn: &mut sqlx::PgConnection,
        _event: &NotificationEvent,
    ) -> Result<(), NotificationSinkError> {
        Err(NotificationSinkError::Unavailable)
    }

    async fn settle_subject(
        &self,
        _conn: &mut sqlx::PgConnection,
        _recipient: &UserId,
        _subject: &SubjectRef,
    ) -> Result<u64, NotificationSinkError> {
        Ok(0)
    }
}

#[tokio::test]
async fn a_notice_that_cannot_be_recorded_leaves_no_held_call() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let owner = seed_admin_credential(&pool, "notice-atomic").await?.user_id;
    let sink: DynNotificationSink = Arc::new(FailingSink);
    let approvals = ApprovalService::new(
        SessionService::new(SessionRepository::new(&pool), None),
        ApprovalLinkRepository::new(&pool),
        ApprovalRepository::new(pool.write_pool().as_ref().clone()),
        Arc::new(UserRepository::new(&pool)),
        Some(sink),
    );
    let server = McpServerId::new(SERVER);
    let tool = McpToolName::new(TOOL);
    let input = arguments();

    let held = approvals
        .hold_for_caller(&HoldRequest {
            owner: &owner,
            server: &server,
            tool: &tool,
            arguments: &input,
            rule: "require_approval",
            wait: Duration::from_millis(50),
            expiry: Duration::from_secs(900),
        })
        .await;

    assert!(held.is_err(), "a failed notice fails the hold: {held:?}");
    let rows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM approval_requests WHERE requested_by = $1")
            .bind(owner.as_str())
            .fetch_one(pool.write_pool().as_ref())
            .await?;
    assert_eq!(rows, 0, "the held call rolled back with its notice");
    Ok(())
}
