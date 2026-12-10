//! The operator's `remote:` profile switch over the real launcher.
//!
//! `Remote` is off unless the profile switches it on; on with a delegated
//! cgroup parent the mode report carries exactly the node's sandbox answer, so
//! a node that passes every check is offered `Remote`; on with no parent every
//! start is refused `IsolationUnavailable` before anything is recorded. The
//! operator's per-user and per-node session caps reach the runtime config.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use systemprompt::remote::HeadlessRoleLauncher;
use systemprompt_agent_runs::approvals::ApprovalLinkRepository;
use systemprompt_agent_runs::credentials::RunCredentialService;
use systemprompt_agent_runs::remote::{HeldTargets, RemoteRunParts, SessionGrants, StartOrigin};
use systemprompt_agent_runs::repository::RunCredentialRepositories;
use systemprompt_agent_runs::sessions::SessionRepository;
use systemprompt_agent_runs::{
    ApprovalService, RemoteRunHandler, RemoteRuntimeConfig, RemoteSessions, RemoteStartError,
    SessionService,
};
use systemprompt_database::DbPool;
use systemprompt_engine::environment::sandbox::{self, REMOTE_GUARANTEES};
use systemprompt_governance::policy::ApprovalRepository;
use systemprompt_identifiers::{AgentName, InstanceId, MessageId, UserId};
use systemprompt_manifest::profile::RemoteProfile;
use systemprompt_models::sessions::{
    ClientSurface, ExecutionMode, ModeAvailability, ModeUnavailable, RemoteIsolation,
    StartRemoteSessionRequest, WorkspaceSource,
};
use systemprompt_test_fixtures::{
    fixture_services_view, oauth_fixture_repository, test_config, test_token_authority,
};
use systemprompt_traits::BackgroundTasks;
use systemprompt_users::{ApiKeyLifetime, UserRepository};

use super::common::setup_ctx;

const CGROUP_PARENT_ENV: &str = "SYSTEMPROMPT_TEST_CGROUP_PARENT";

fn launcher(pool: &DbPool, config: &RemoteRuntimeConfig) -> HeadlessRoleLauncher {
    let credentials = RunCredentialService::new(
        RunCredentialRepositories::new(pool, oauth_fixture_repository(pool)),
        ApiKeyLifetime::unbounded(),
        test_token_authority("https://issuer.remote-opt-in.test"),
        &test_config(),
    );
    HeadlessRoleLauncher::new(
        PathBuf::from("/bin/true"),
        Vec::new(),
        "http://127.0.0.1:8080",
        credentials,
        config.cgroup_parent.clone(),
    )
    .expect("the instance URL names a host and port")
}

fn handler(pool: &DbPool, config: RemoteRuntimeConfig) -> RemoteRunHandler {
    let running = RemoteSessions::new(config.per_node_sessions);
    let sessions = SessionService::new(SessionRepository::new(pool), None);
    let store = ApprovalRepository::new(pool.write_pool().as_ref().clone());
    let approvals = ApprovalService::new(
        sessions.clone(),
        ApprovalLinkRepository::new(pool),
        store.clone(),
        Arc::new(UserRepository::new(pool)),
        None,
    )
    .sealing_with(
        systemprompt_agent_runs::approvals::DecisionSealer::from_store(
            &*systemprompt_test_fixtures::fixture_secret_store(),
        ),
    );
    let launcher = launcher(pool, &config);
    RemoteRunHandler::new(RemoteRunParts {
        config,
        sessions,
        approvals,
        store,
        running,
        launcher: Some(Arc::new(launcher)),
        targets: HeldTargets::new(fixture_services_view()),
        tasks: BackgroundTasks::default(),
        schedule_notices: None,
        agent_prompt: None,
        agent_override: None,
    })
}

fn remote_offer(handler: &RemoteRunHandler) -> ModeAvailability {
    handler
        .modes(ClientSurface::Phone)
        .modes
        .into_iter()
        .find(|offer| offer.mode == ExecutionMode::Remote)
        .expect("the report names Remote")
        .availability
}

fn chat() -> StartRemoteSessionRequest {
    StartRemoteSessionRequest {
        model: None,
        effort: None,
        approval: None,
        message_id: MessageId::generate(),
        agent: Some(AgentName::new("developer_agent")),
        resume_agent: None,
        prompt: "hello".to_owned(),
        workspace: WorkspaceSource::None,
        context: Vec::new(),
        activate: Vec::new(),
    }
}

fn operator(enabled: bool, cgroup_parent: Option<PathBuf>) -> RemoteProfile {
    RemoteProfile {
        enabled,
        cgroup_parent,
        ..RemoteProfile::default()
    }
}

#[tokio::test]
async fn remote_is_off_unless_the_profile_switches_it_on() -> Result<()> {
    let absent: RemoteProfile = serde_json::from_str("{}")?;
    assert_eq!(absent, RemoteProfile::default());
    assert!(!absent.enabled);
    assert_eq!(absent.cgroup_parent, None);

    let (pool, _ctx) = setup_ctx().await?;
    let root = tempfile::tempdir()?;
    let parent = std::env::var_os(CGROUP_PARENT_ENV).map(PathBuf::from);
    let mut unswitched = absent.clone();
    unswitched.cgroup_parent = parent;
    let config = RemoteRuntimeConfig::provisional(root.path(), InstanceId::new("test-node"))
        .with_operator(&unswitched);
    assert!(!config.enabled);
    let remote = handler(&pool, config);

    assert_eq!(
        remote_offer(&remote),
        ModeAvailability::Unavailable {
            reason: ModeUnavailable::NotEnabledOnThisInstance
        }
    );
    let refused = remote
        .start(
            &UserId::new("remote-opt-in-off"),
            chat(),
            SessionGrants::OwnerDecides,
            StartOrigin::Route,
        )
        .await
        .expect_err("a start is refused while Remote is off");
    assert!(
        matches!(
            refused,
            RemoteStartError::ModeUnavailable(ModeUnavailable::NotEnabledOnThisInstance)
        ),
        "{refused:?}"
    );
    Ok(())
}

#[test]
fn the_operator_caps_reach_the_runtime_config() -> Result<()> {
    let root = tempfile::tempdir()?;
    let provisional = RemoteRuntimeConfig::provisional(root.path(), InstanceId::new("test-node"));
    assert_eq!(
        provisional.per_user_sessions,
        RemoteProfile::DEFAULT_PER_USER_SESSIONS
    );
    assert_eq!(
        provisional.per_node_sessions,
        RemoteProfile::DEFAULT_PER_NODE_SESSIONS
    );
    let configured = provisional.with_operator(&RemoteProfile {
        per_user_sessions: 3,
        per_node_sessions: 12,
        ..operator(true, None)
    });
    assert_eq!(configured.per_user_sessions, 3);
    assert_eq!(configured.per_node_sessions, 12);
    Ok(())
}

#[test]
fn the_switch_moves_only_the_operator_fields() -> Result<()> {
    let root = tempfile::tempdir()?;
    let provisional = RemoteRuntimeConfig::provisional(root.path(), InstanceId::new("test-node"));
    let parent = PathBuf::from("/sys/fs/cgroup/systemprompt");
    let switched = provisional
        .clone()
        .with_operator(&operator(true, Some(parent.clone())));
    assert!(switched.enabled);
    assert_eq!(switched.cgroup_parent, Some(parent));
    let mut unmoved = switched;
    unmoved.enabled = provisional.enabled;
    unmoved.cgroup_parent.clone_from(&provisional.cgroup_parent);
    assert_eq!(unmoved, provisional);
    Ok(())
}

#[tokio::test]
async fn an_opt_in_with_a_delegated_parent_offers_the_nodes_own_answer() -> Result<()> {
    let Some(parent) = std::env::var_os(CGROUP_PARENT_ENV).map(PathBuf::from) else {
        // skip-ok: the opt-in names a cgroup v2 parent the operator delegated;
        // a plain directory is not one, so this node has nothing to offer.
        return Ok(());
    };
    let (pool, _ctx) = setup_ctx().await?;
    let root = tempfile::tempdir()?;
    let config = RemoteRuntimeConfig::provisional(root.path(), InstanceId::new("test-node"))
        .with_operator(&operator(true, Some(parent.clone())));
    let remote = handler(&pool, config);

    let passes = sandbox::availability() == ModeAvailability::Available
        && sandbox::enforcement(Some(&parent))
            .missing(&REMOTE_GUARANTEES)
            .is_empty();
    let expected = if passes {
        ModeAvailability::Available
    } else {
        ModeAvailability::Unavailable {
            reason: ModeUnavailable::NoSandboxBackend,
        }
    };
    assert_eq!(
        remote_offer(&remote),
        expected,
        "passes the checks: {passes}"
    );
    Ok(())
}

#[tokio::test]
async fn an_opt_in_without_a_parent_refuses_every_start() -> Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let root = tempfile::tempdir()?;
    let config = RemoteRuntimeConfig::provisional(root.path(), InstanceId::new("test-node"))
        .with_operator(&operator(true, None));
    assert!(config.enabled);
    let remote = handler(&pool, config);

    assert_eq!(
        remote_offer(&remote),
        ModeAvailability::Unavailable {
            reason: ModeUnavailable::NoSandboxBackend
        }
    );
    let refused = remote
        .start(
            &UserId::new("remote-opt-in-no-parent"),
            chat(),
            SessionGrants::OwnerDecides,
            StartOrigin::Route,
        )
        .await
        .expect_err("a start with no cgroup parent is refused");
    assert!(
        matches!(
            refused,
            RemoteStartError::IsolationUnavailable {
                isolation: RemoteIsolation::Sandbox,
                ..
            }
        ),
        "{refused:?}"
    );
    assert!(
        !root.path().join("remote-sessions").exists(),
        "a refused start provisions nothing"
    );
    Ok(())
}
