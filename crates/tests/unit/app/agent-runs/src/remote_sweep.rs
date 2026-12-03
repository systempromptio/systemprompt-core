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
use systemprompt_agent_runs::sessions::SessionRepository;
use systemprompt_agent_runs::{RemoteRuntimeConfig, SessionService};
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::sessions::role_purpose;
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
        let config = RemoteRuntimeConfig::provisional(root.path());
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
