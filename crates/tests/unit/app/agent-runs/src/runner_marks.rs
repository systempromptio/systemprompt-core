//! The run row records the workspace its run was prepared in and when the
//! origin's `after_run` hook settled, success or failure, so a member reads
//! both from the row instead of rebuilding the path or waiting out the hook
//! timeout. DB-backed; fails when `DATABASE_URL` is unset.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_agent_runs::repository::AgentRunRow;
use systemprompt_agent_runs::service::RunHandler;
use systemprompt_agent_runs::{
    AfterRun, BeforeRun, OriginRuntime, RunHookError, RunHooks, RunOriginDecl, RunStatus,
};

use crate::runner_handler::{Rig, claim, handler, rig};

struct Checkout {
    after_fails: bool,
}

#[async_trait]
impl RunHooks for Checkout {
    async fn before_run(&self, run: &BeforeRun) -> Result<Option<PathBuf>, RunHookError> {
        let checkout = run.layout.root.join("checkout");
        tokio::fs::create_dir_all(&checkout)
            .await
            .map_err(RunHookError::new)?;
        Ok(Some(checkout))
    }

    async fn after_run(&self, run: &AfterRun) -> Result<(), RunHookError> {
        assert!(
            run.row.after_hook_at.is_none(),
            "after_run runs before the mark"
        );
        if self.after_fails {
            return Err(RunHookError::new("the push was rejected"));
        }
        Ok(())
    }
}

fn origin(r: &Rig, after_fails: bool) -> OriginRuntime {
    OriginRuntime::new(
        RunOriginDecl::new(r.f.origin_kind.clone())
            .credential_name("marked")
            .purpose("farm")
            .hook_timeout(Duration::from_millis(500)),
    )
    .with_hooks(Arc::new(Checkout { after_fails }))
}

async fn run(r: &Rig, origin: Option<OriginRuntime>) -> AgentRunRow {
    let claimed = claim(r, None).await;
    let id = claimed.row.id.clone();
    let handler = handler(r, "true", None).await;
    let handler = match origin {
        Some(origin) => handler.for_origin(origin),
        None => handler,
    };
    handler.run(claimed).await.expect("run");
    r.f.repo.find_run(&id).await.expect("find").expect("row")
}

#[tokio::test]
async fn a_hooked_run_records_its_checkout_and_when_after_run_settled() {
    let r = rig().await;
    let row = run(&r, Some(origin(&r, false))).await;

    assert_eq!(row.status, RunStatus::Succeeded);
    let checkout = PathBuf::from(row.run_dir.as_deref().expect("run dir")).join("checkout");
    let recorded = PathBuf::from(row.workspace_path.as_deref().expect("workspace path"));
    assert_eq!(
        recorded,
        std::fs::canonicalize(&checkout).expect("checkout exists")
    );
    let settled = row.after_hook_at.expect("after_hook_at");
    assert!(settled >= row.finished_at.expect("finished"));
}

#[tokio::test]
async fn a_failed_after_run_still_settles() {
    let r = rig().await;
    let row = run(&r, Some(origin(&r, true))).await;

    assert_eq!(row.status, RunStatus::Succeeded);
    assert!(row.after_hook_at.is_some(), "a failed hook has settled");
}

#[tokio::test]
async fn an_unhooked_run_records_its_request_workspace_and_no_settle_mark() {
    let r = rig().await;
    let row = run(&r, None).await;

    assert_eq!(
        row.workspace_path.as_deref(),
        Some(r.workspace.path().to_string_lossy().as_ref())
    );
    assert_eq!(row.after_hook_at, None);
}

#[tokio::test]
async fn a_run_cancelled_before_start_records_no_workspace() {
    let r = rig().await;
    let claimed = claim(&r, None).await;
    let id = claimed.row.id.clone();
    r.f.repo.update_cancel_requested(&id).await.expect("cancel");
    handler(&r, "true", None)
        .await
        .run(claimed)
        .await
        .expect("run");

    let row = r.f.repo.find_run(&id).await.expect("find").expect("row");
    assert_eq!(row.status, RunStatus::Cancelled);
    assert_eq!(row.workspace_path, None);
}
