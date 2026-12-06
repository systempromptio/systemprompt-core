//! The start-up sweep withdraws a `Remote` session exactly when no live
//! process holds its directory: a session whose lock is held is left alone,
//! one whose lock was released has its cgroup leaf killed, its keys revoked
//! and its data root removed, and no file time decides either. Every unheld
//! session, finished or abandoned, has its workspace removed.

use std::time::{Duration, SystemTime};

use systemprompt_agent_runs::credentials::RunCredentialService;
use systemprompt_agent_runs::remote::{
    SessionDirs, SessionOwner, checkout_cgroup_leaf, role_cgroup_leaf, sweep_abandoned,
};
use systemprompt_agent_runs::repository::RunCredentialRepositories;
use systemprompt_agent_runs::sessions::{NewSession, SessionRepository};
use systemprompt_agent_runs::{RemoteRuntimeConfig, SessionService};
use systemprompt_identifiers::{AgentName, ContextId, InstanceId, MessageId, UserId};
use systemprompt_models::agui::{AgUiEvent, MessageRole, TextMessageStartPayload};
use systemprompt_models::sessions::{
    ExecutionMode, RemoteIsolation, SessionProvenance, SessionState, TurnIndex, WorkspaceSource,
    role_purpose,
};
use systemprompt_test_fixtures::DisposableDb;
use systemprompt_users::{ApiKeyService, UserRepository};

use crate::credentials::{ISSUER, request, seed_user};

struct Node {
    database: DisposableDb,
    pool: systemprompt_database::DbPool,
    user: UserId,
    credentials: RunCredentialService,
    sessions: SessionService,
    root: tempfile::TempDir,
    config: RemoteRuntimeConfig,
}

impl Node {
    async fn new(schema: &str) -> Self {
        let database = DisposableDb::with_schema(schema).await;
        let pool = database.test_pool().await;
        let user = seed_user(&pool).await;
        let credentials = RunCredentialService::new(
            RunCredentialRepositories::new(
                &pool,
                systemprompt_test_fixtures::oauth_fixture_repository(&pool),
            ),
            systemprompt_users::ApiKeyLifetime::unbounded(),
            systemprompt_test_fixtures::test_token_authority(ISSUER),
            &systemprompt_test_fixtures::test_config(),
        );
        let sessions = SessionService::new(SessionRepository::new(&pool), None);
        let root = tempfile::tempdir().unwrap();
        let config = RemoteRuntimeConfig::provisional(root.path(), InstanceId::new("test-node"));
        Self {
            database,
            pool,
            user,
            credentials,
            sessions,
            root,
            config,
        }
    }

    async fn running_role(&self) -> (ContextId, SessionDirs, String) {
        let context_id = ContextId::generate();
        let mut issued = request(&self.user, None);
        issued.purpose = Some(role_purpose(&context_id));
        let pat = self
            .credentials
            .issue(issued)
            .await
            .expect("issue a role's PAT");
        let dirs = SessionDirs::under(self.config.session_root(&context_id));
        std::fs::create_dir_all(&dirs.data).unwrap();
        (context_id, dirs, pat.pat.as_str().to_owned())
    }

    async fn recorded(&self, context_id: &ContextId, state: SessionState) {
        self.sessions
            .create(NewSession {
                context_id,
                owner: &self.user,
                agent: &AgentName::new("developer_agent"),
                mode: ExecutionMode::Remote,
                provenance: &SessionProvenance::Instance,
                isolation: Some(RemoteIsolation::Sandbox),
                workspace: &WorkspaceSource::None,
                node_id: Some(&self.config.node_id),
                model: None,
                effort: None,
            })
            .await
            .expect("create the session record");
        self.sessions
            .update_state(context_id, state)
            .await
            .expect("record the session's state");
    }

    async fn released_dir(&self, state: SessionState) -> (ContextId, SessionDirs, String) {
        let (context_id, dirs, pat) = self.running_role().await;
        self.recorded(&context_id, state).await;
        drop(SessionOwner::hold(&dirs).expect("the released pump held it once"));
        std::fs::write(dirs.released_marker(), b"").unwrap();
        std::fs::write(dirs.engine_session(), "ses_kept").unwrap();
        (context_id, dirs, pat)
    }

    async fn sweep(&self) -> (usize, Vec<String>) {
        let killed = std::sync::Mutex::new(Vec::new());
        let leftover = |name: &str| {
            killed.lock().unwrap().push(name.to_owned());
            Ok(true)
        };
        let swept = sweep_abandoned(&self.config, &self.sessions, &self.credentials, leftover)
            .await
            .unwrap();
        (swept, killed.into_inner().unwrap())
    }

    async fn verifies(&self, pat: &str) -> bool {
        ApiKeyService::new(
            std::sync::Arc::new(UserRepository::new(&self.pool)),
            systemprompt_users::ApiKeyLifetime::unbounded(),
        )
        .verify(pat)
        .await
        .expect("verify")
        .is_some()
    }

    async fn close(self) {
        drop(self.root);
        self.pool.write_pool().close().await;
        self.database.drop_now().await;
    }
}

fn stamp(dirs: &SessionDirs, at: SystemTime) {
    std::fs::File::open(&dirs.data)
        .and_then(|data| data.set_modified(at))
        .expect("set the data root's modification time");
}

#[tokio::test]
async fn a_session_whose_lock_is_held_is_not_swept_and_a_released_one_is() {
    let node = Node::new("remote_sweep_held").await;
    let (live, live_dirs, live_pat) = node.running_role().await;
    let live_owner = SessionOwner::hold(&live_dirs).expect("the instance holds the live session");
    let (abandoned, abandoned_dirs, abandoned_pat) = node.running_role().await;
    drop(SessionOwner::hold(&abandoned_dirs).expect("the stopped instance held it once"));
    let finished = ContextId::generate();
    std::fs::create_dir_all(node.config.session_root(&finished)).unwrap();

    let (swept, killed) = node.sweep().await;
    assert_eq!(swept, 1);
    assert_eq!(
        killed,
        vec![
            role_cgroup_leaf(&abandoned),
            checkout_cgroup_leaf(&abandoned)
        ],
        "only the abandoned leaf is killed"
    );
    assert!(
        !node.verifies(&abandoned_pat).await,
        "the abandoned role's PAT is revoked"
    );
    assert!(
        !abandoned_dirs.data.exists(),
        "the abandoned data root is removed"
    );
    assert!(
        node.verifies(&live_pat).await,
        "a held session keeps its PAT"
    );
    assert!(
        live_dirs.data.exists(),
        "a held session keeps its data root"
    );
    assert_ne!(live, abandoned);

    drop(live_owner);
    let (swept, killed) = node.sweep().await;
    assert_eq!(swept, 1, "once its holder is gone the session is swept");
    assert_eq!(
        killed,
        vec![role_cgroup_leaf(&live), checkout_cgroup_leaf(&live)]
    );
    assert!(!node.verifies(&live_pat).await);
    assert_eq!(node.sweep().await.0, 0);
    node.close().await;
}

#[tokio::test]
async fn a_stepped_clock_changes_nothing_the_sweep_decides() {
    let node = Node::new("remote_sweep_clock").await;
    let (_live, live_dirs, live_pat) = node.running_role().await;
    let _live_owner = SessionOwner::hold(&live_dirs).expect("hold the live session");
    let (abandoned, abandoned_dirs, abandoned_pat) = node.running_role().await;
    let day = Duration::from_secs(24 * 60 * 60);
    stamp(&live_dirs, SystemTime::now() - 365 * day);
    stamp(&abandoned_dirs, SystemTime::now() + 365 * day);

    let (swept, killed) = node.sweep().await;
    assert_eq!(swept, 1);
    assert_eq!(
        killed,
        vec![
            role_cgroup_leaf(&abandoned),
            checkout_cgroup_leaf(&abandoned)
        ]
    );
    assert!(
        node.verifies(&live_pat).await,
        "a held session long unchanged is not swept"
    );
    assert!(
        !node.verifies(&abandoned_pat).await,
        "an unheld session stamped in the future is swept"
    );
    node.close().await;
}

#[tokio::test]
async fn the_sweep_removes_what_finished_and_abandoned_sessions_left_on_disk() {
    let node = Node::new("remote_sweep_leftovers").await;
    let finished = SessionDirs::under(node.config.session_root(&ContextId::generate()));
    std::fs::create_dir_all(finished.workspace.join("src")).unwrap();
    std::fs::write(finished.patch(), "kept").unwrap();
    let (_abandoned, abandoned_dirs, _pat) = node.running_role().await;
    std::fs::create_dir_all(&abandoned_dirs.workspace).unwrap();
    let (_live, live_dirs, _live_pat) = node.running_role().await;
    std::fs::create_dir_all(&live_dirs.workspace).unwrap();
    let _live_owner = SessionOwner::hold(&live_dirs).expect("hold the live session");

    let (swept, _killed) = node.sweep().await;

    assert_eq!(swept, 1, "only the abandoned role is withdrawn");
    assert!(
        !finished.workspace.exists(),
        "a finished workspace is removed"
    );
    assert_eq!(std::fs::read_to_string(finished.patch()).unwrap(), "kept");
    assert!(!abandoned_dirs.workspace.exists());
    assert!(
        live_dirs.workspace.exists(),
        "a held session keeps its workspace"
    );
    node.close().await;
}

#[test]
fn a_session_lock_is_refused_to_a_second_holder() {
    let root = tempfile::tempdir().unwrap();
    let dirs = SessionDirs::under(root.path().join("session"));
    let first = SessionOwner::hold(&dirs).expect("first holder");
    let refused = SessionOwner::hold(&dirs).expect_err("a second holder is refused");
    assert_eq!(refused.kind(), std::io::ErrorKind::WouldBlock);
    drop(first);
    SessionOwner::hold(&dirs).expect("free again once released");
}

#[tokio::test]
async fn the_sweep_keeps_a_released_session_whose_record_is_released() {
    let node = Node::new("remote_sweep_released").await;
    let (_kept, dirs, pat) = node.released_dir(SessionState::Released).await;

    let (swept, killed) = node.sweep().await;

    assert_eq!(swept, 0, "a released session is not abandoned");
    assert!(
        killed.is_empty(),
        "no leaf is killed for a released session"
    );
    assert!(
        dirs.data.exists(),
        "its data root is kept for the next message"
    );
    assert!(dirs.released_marker().exists());
    assert!(dirs.engine_session().exists());
    assert!(node.verifies(&pat).await);
    node.close().await;
}

#[tokio::test]
async fn the_sweep_withdraws_a_released_directory_whose_record_left_released() {
    let node = Node::new("remote_sweep_stale_release").await;
    let (stale, dirs, pat) = node.released_dir(SessionState::Running).await;

    let (swept, killed) = node.sweep().await;

    assert_eq!(swept, 1, "a re-launch the server stopped in is withdrawn");
    assert_eq!(
        killed,
        vec![role_cgroup_leaf(&stale), checkout_cgroup_leaf(&stale)]
    );
    assert!(!dirs.data.exists());
    assert!(
        !dirs.released_marker().exists(),
        "the stale marker goes with it"
    );
    assert!(!dirs.engine_session().exists());
    assert!(!node.verifies(&pat).await);
    assert_eq!(
        node.sessions.record_state(&stale).await.unwrap(),
        Some(SessionState::Failed)
    );
    node.close().await;
}

#[tokio::test]
async fn the_next_turn_follows_the_last_recorded_one() {
    let node = Node::new("remote_next_turn").await;
    let context_id = ContextId::generate();
    node.recorded(&context_id, SessionState::Running).await;
    assert_eq!(
        node.sessions.next_turn(&context_id).await.unwrap(),
        TurnIndex(1),
        "an empty log opens turn 1"
    );
    let user_message = |id: &str| AgUiEvent::TextMessageStart {
        timestamp: chrono::Utc::now(),
        payload: TextMessageStartPayload {
            message_id: MessageId::new(id),
            role: MessageRole::User,
        },
    };
    node.sessions
        .append_next(&context_id, TurnIndex(1), vec![user_message("m-1")])
        .await
        .unwrap();
    assert_eq!(
        node.sessions.next_turn(&context_id).await.unwrap(),
        TurnIndex(2)
    );
    node.sessions
        .append_next(&context_id, TurnIndex(2), vec![user_message("m-2")])
        .await
        .unwrap();
    assert_eq!(
        node.sessions.next_turn(&context_id).await.unwrap(),
        TurnIndex(3)
    );
    node.close().await;
}
