//! A declared origin's hooks around the run core executes: `before_run` may
//! hand the host a workspace under the run directory; an error, a panic, a
//! timeout or a workspace outside the run directory fails the run with no
//! credential issued; `after_run` sees the finished row and its failure never
//! changes it. The runner starts one claim loop per declared origin with that
//! origin's concurrency, and the launcher refuses an undeclared origin.
//! DB-backed except the launcher and claim-loop cases; fails when
//! `DATABASE_URL` is unset.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_agent_runs::repository::AgentRunRow;
use systemprompt_agent_runs::runner::{AgentRunnerService, a2a_origin};
use systemprompt_agent_runs::service::RunHandler;
use systemprompt_agent_runs::{
    AfterRun, AgentRunRepository, AgentRunsResult, BeforeRun, ErrorClass, ExitInfo, HeadlessHost,
    HostCapabilities, HostEvent, HostInvocation, HostKind, OriginRuntime, PrepareContext,
    RepositoryRunLauncher, RunEventPayload, RunHookError, RunHooks, RunOriginDecl, RunOutcome,
    RunRequest, RunStatus,
};
use systemprompt_identifiers::{AgentRunId, AgentRunOriginId, ContextId, TaskId};
use systemprompt_traits::{AgentRunLaunch, AgentRunLauncher};

use crate::execute_support::ShHost;
use crate::repository::{declared, request};
use crate::runner_handler::{Rig, claim, handler, rig};

struct InWorkspace(ShHost);

impl HeadlessHost for InWorkspace {
    fn kind(&self) -> HostKind {
        self.0.kind()
    }

    fn capabilities(&self) -> HostCapabilities {
        self.0.capabilities()
    }

    fn prepare(&self, ctx: &PrepareContext<'_>) -> AgentRunsResult<HostInvocation> {
        let mut invocation = self.0.prepare(ctx)?;
        invocation.cwd.clone_from(&ctx.request.workspace);
        Ok(invocation)
    }

    fn parse_line(&self, line: &str) -> Vec<HostEvent> {
        self.0.parse_line(line)
    }

    fn outcome(
        &self,
        exit: ExitInfo,
        events: &[RunEventPayload],
        request: &RunRequest,
    ) -> RunOutcome {
        self.0.outcome(exit, events, request)
    }
}

#[derive(Clone, Copy)]
enum Before {
    Checkout,
    Outside,
    Fails,
    Panics,
    Stalls,
}

struct Recorder {
    before: Before,
    after_fails: bool,
    seen: Mutex<Vec<AfterRun>>,
}

impl Recorder {
    fn new(before: Before) -> Arc<Self> {
        Arc::new(Self {
            before,
            after_fails: false,
            seen: Mutex::new(Vec::new()),
        })
    }

    fn failing_after() -> Arc<Self> {
        Arc::new(Self {
            before: Before::Checkout,
            after_fails: true,
            seen: Mutex::new(Vec::new()),
        })
    }

    fn seen(&self) -> Vec<AfterRun> {
        self.seen.lock().unwrap().clone()
    }
}

#[async_trait]
impl RunHooks for Recorder {
    async fn before_run(&self, run: &BeforeRun) -> Result<Option<PathBuf>, RunHookError> {
        match self.before {
            Before::Checkout => {
                let checkout = run.layout.root.join("checkout");
                tokio::fs::create_dir_all(&checkout)
                    .await
                    .map_err(RunHookError::new)?;
                Ok(Some(checkout))
            },
            Before::Outside => Ok(Some(std::env::temp_dir())),
            Before::Fails => Err(RunHookError::new("the checkout could not be cloned")),
            Before::Panics => panic!("before_run blew up"),
            Before::Stalls => {
                tokio::time::sleep(Duration::from_secs(30)).await;
                Ok(None)
            },
        }
    }

    async fn after_run(&self, run: &AfterRun) -> Result<(), RunHookError> {
        self.seen.lock().unwrap().push(run.clone());
        if self.after_fails {
            return Err(RunHookError::new("the push was rejected"));
        }
        Ok(())
    }
}

fn origin(r: &Rig, hooks: Arc<Recorder>) -> OriginRuntime {
    OriginRuntime::new(
        RunOriginDecl::new(r.f.origin_kind.clone())
            .credential_name("hooked")
            .purpose("farm")
            .hook_timeout(Duration::from_millis(500)),
    )
    .with_hooks(hooks)
}

async fn run_with(r: &Rig, script: &str, hooks: Arc<Recorder>) -> AgentRunRow {
    let claimed = claim(r, None).await;
    let id = claimed.row.id.clone();
    handler(r, script, None)
        .await
        .for_origin(origin(r, hooks))
        .with_host(Arc::new(InWorkspace(ShHost {
            script: script.to_owned(),
            keep: &[],
        })))
        .run(claimed)
        .await
        .expect("run");
    let row = r.f.repo.find_run(&id).await.expect("find").expect("row");
    assert!(row.finished_at.is_some(), "run {id} not finished");
    row
}

fn assert_refused(row: &AgentRunRow, class: ErrorClass, expected: &str) {
    assert_eq!(row.status, RunStatus::Failed);
    assert_eq!(row.error_class, Some(class));
    let error = row.error.as_deref().unwrap_or_default();
    assert!(error.contains(expected), "{error}");
    assert_eq!(row.api_key_id, None, "no credential is issued");
    assert_eq!(row.started_at, None, "the host never starts");
}

#[tokio::test]
async fn before_run_hands_the_host_a_workspace_and_after_run_sees_the_finished_row() {
    let r = rig().await;
    let hooks = Recorder::new(Before::Checkout);
    let row = run_with(&r, "echo handed > marker", Arc::clone(&hooks)).await;

    assert_eq!(row.status, RunStatus::Succeeded);
    assert!(row.api_key_id.is_some(), "core issued the run's credential");
    let checkout = PathBuf::from(row.run_dir.as_deref().expect("run dir")).join("checkout");
    assert!(
        checkout.join("marker").exists(),
        "the host ran in the handed workspace"
    );
    let seen = hooks.seen();
    assert_eq!(seen.len(), 1);
    let after = &seen[0];
    assert_eq!(after.run_id, row.id);
    assert_eq!(after.origin, r.f.origin_kind);
    assert_eq!(after.row.status, RunStatus::Succeeded);
    assert!(
        after.row.finished_at.is_some(),
        "after_run sees the finished row"
    );
    assert_eq!(
        after.workspace,
        std::fs::canonicalize(&checkout).expect("checkout exists")
    );
}

#[tokio::test]
async fn a_before_run_error_fails_the_run_before_any_credential() {
    let r = rig().await;
    let hooks = Recorder::new(Before::Fails);
    let row = run_with(&r, "touch spawned", Arc::clone(&hooks)).await;
    assert_refused(
        &row,
        ErrorClass::HookDenied,
        "the checkout could not be cloned",
    );
    assert_eq!(hooks.seen().len(), 1, "after_run still sees the failed row");
    assert_eq!(hooks.seen()[0].row.status, RunStatus::Failed);
}

#[tokio::test]
async fn a_before_run_panic_fails_the_run() {
    let r = rig().await;
    let row = run_with(&r, "touch spawned", Recorder::new(Before::Panics)).await;
    assert_refused(&row, ErrorClass::HostCrashed, "before_run hook panicked");
}

#[tokio::test]
async fn a_before_run_timeout_fails_the_run() {
    let r = rig().await;
    let row = tokio::time::timeout(
        Duration::from_secs(20),
        run_with(&r, "touch spawned", Recorder::new(Before::Stalls)),
    )
    .await
    .expect("the stalled hook is abandoned");
    assert_refused(&row, ErrorClass::Timeout, "did not finish within");
}

#[tokio::test]
async fn a_workspace_outside_the_run_directory_fails_the_run() {
    let r = rig().await;
    let row = run_with(&r, "touch spawned", Recorder::new(Before::Outside)).await;
    assert_refused(&row, ErrorClass::HostCrashed, "not under the run directory");
}

#[tokio::test]
async fn an_after_run_failure_never_changes_the_row() {
    let r = rig().await;
    let hooks = Recorder::failing_after();
    let row = run_with(&r, "true", Arc::clone(&hooks)).await;
    assert_eq!(row.status, RunStatus::Succeeded);
    assert_eq!(row.error, None);
    assert_eq!(hooks.seen().len(), 1);
}

#[tokio::test]
async fn the_runner_starts_one_claim_loop_per_origin_with_its_concurrency() {
    let r = rig().await;
    let base = handler(&r, "true", None).await;
    let service = AgentRunnerService::from_handler(
        &base,
        vec![
            OriginRuntime::new(a2a_origin()),
            OriginRuntime::new(RunOriginDecl::new("blog_farm").max_concurrent(5)),
        ],
        r.f.repo.clone(),
        "claimer".to_owned(),
    );
    let loops: Vec<(String, usize, String)> = service
        .claim_loops()
        .into_iter()
        .map(|(claim, _)| (claim.origin_kind, claim.max_concurrent, claim.claimed_by))
        .collect();
    assert_eq!(
        loops,
        [
            ("a2a".to_owned(), 2, "claimer".to_owned()),
            ("blog_farm".to_owned(), 5, "claimer".to_owned()),
        ]
    );
}

#[tokio::test]
async fn a_runner_that_declines_claims_starts_no_claim_loop() {
    let r = rig().await;
    let base = handler(&r, "true", None).await;
    let service = AgentRunnerService::from_handler(
        &base,
        vec![OriginRuntime::new(a2a_origin())],
        r.f.repo.clone(),
        "claimer".to_owned(),
    );
    assert!(service.claims());
    assert_eq!(service.claim_loops().len(), 1);
    let declining = service.with_claims(false);
    assert!(!declining.claims());
    assert!(declining.claim_loops().is_empty());
}

#[tokio::test]
async fn the_launcher_refuses_an_undeclared_origin() {
    let pool = sqlx::PgPool::connect_lazy("postgres://unused@127.0.0.1:1/none").expect("lazy pool");
    let launcher = RepositoryRunLauncher::new(
        AgentRunRepository::from_pool(Arc::new(pool)),
        declared("declared_only"),
    );
    let task_id = TaskId::generate();
    let error = launcher
        .enqueue(AgentRunLaunch {
            user_id: systemprompt_identifiers::UserId::new("u-1"),
            task_id: task_id.clone(),
            context_id: ContextId::generate(),
            request: serde_json::to_value(request()).expect("request json"),
            origin_kind: "ghost".to_owned(),
            origin_id: AgentRunOriginId::new(task_id.to_string()),
        })
        .await
        .expect_err("an undeclared origin is refused before any write");
    let chain = format!("{error:?}");
    assert!(chain.contains("UndeclaredOrigin"), "{chain}");
}

#[test]
fn run_ids_name_their_credentials_per_origin() {
    let decl = RunOriginDecl::new("blog_farm")
        .credential_name("hooked")
        .purpose("farm");
    let id = AgentRunId::new("r-1");
    assert_eq!(decl.credential_name_for(&id), "hooked-r-1");
    assert_eq!(decl.purpose_for(&id).as_deref(), Some("farm:r-1"));
}
