//! DB-backed tests for a session's context: registered to the session's
//! owner with its record, once, named with the session, and never taken
//! from another user. Each test seeds its own users and contexts. Tests fail
//! when `DATABASE_URL` is unset.

use systemprompt_agent_runs::SessionService;
use systemprompt_agent_runs::sessions::{NewSession, SessionRepository};
use systemprompt_database::DbPool;
use systemprompt_identifiers::engine::{IdClock, SessionId as EngineSessionId};
use systemprompt_identifiers::{AgentName, ContextId, InstanceId, UserId};
use systemprompt_models::sessions::{
    ExecutionMode, RemoteIsolation, SessionProvenance, WorkspaceSource,
};
use systemprompt_test_fixtures::test_db_pool;

use crate::credentials::seed_user;

const AGENT: &str = "developer_agent";

async fn start(
    service: &SessionService,
    owner: &UserId,
    context_id: &ContextId,
) -> Result<bool, systemprompt_agent_runs::sessions::SessionsError> {
    service
        .create(NewSession {
            context_id,
            owner,
            agent: &AgentName::new(AGENT),
            mode: ExecutionMode::Remote,
            provenance: &SessionProvenance::Instance,
            isolation: Some(RemoteIsolation::Sandbox),
            workspace: &WorkspaceSource::None,
            node_id: Some(&InstanceId::new("test-node")),
            model: None,
            effort: None,
        })
        .await
}

async fn registered(pool: &DbPool, context_id: &ContextId) -> Vec<(String, String, String)> {
    sqlx::query_as::<_, (String, String, String)>(
        "SELECT user_id, kind, name FROM user_contexts WHERE context_id = $1",
    )
    .bind(context_id.as_str())
    .fetch_all(pool.write_pool().as_ref())
    .await
    .expect("context rows")
}

#[tokio::test]
async fn a_started_sessions_context_is_its_owners_and_a_second_start_changes_nothing() {
    let pool = test_db_pool().await;
    let service = SessionService::new(SessionRepository::new(&pool), None);
    let owner = seed_user(&pool).await;
    let stranger = seed_user(&pool).await;
    let context_id = ContextId::generate();

    assert!(start(&service, &owner, &context_id).await.expect("started"));
    let expected = vec![(
        owner.as_str().to_owned(),
        "session".to_owned(),
        AGENT.to_owned(),
    )];
    assert_eq!(registered(&pool, &context_id).await, expected);

    assert!(!start(&service, &owner, &context_id).await.expect("again"));
    assert!(
        !start(&service, &stranger, &context_id)
            .await
            .expect("another user's start of the same context records nothing")
    );
    assert_eq!(registered(&pool, &context_id).await, expected);
}

#[tokio::test]
async fn a_start_over_another_users_context_fails_and_records_no_session() {
    let pool = test_db_pool().await;
    let service = SessionService::new(SessionRepository::new(&pool), None);
    let owner = seed_user(&pool).await;
    let stranger = seed_user(&pool).await;
    let context_id = ContextId::generate();
    sqlx::query(
        "INSERT INTO user_contexts (context_id, user_id, name) VALUES ($1, $2, 'Not yours')",
    )
    .bind(context_id.as_str())
    .bind(stranger.as_str())
    .execute(pool.write_pool().as_ref())
    .await
    .expect("the stranger's context");

    start(&service, &owner, &context_id)
        .await
        .expect_err("a context another user owns is not taken");
    service
        .owned(&owner, &context_id)
        .await
        .expect_err("the start left no record");
    assert_eq!(
        registered(&pool, &context_id).await,
        vec![(
            stranger.as_str().to_owned(),
            "user".to_owned(),
            "Not yours".to_owned()
        )]
    );
}

#[tokio::test]
async fn a_child_sessions_context_is_the_parent_owners() {
    let pool = test_db_pool().await;
    let service = SessionService::new(SessionRepository::new(&pool), None);
    let owner = seed_user(&pool).await;
    let parent = ContextId::generate();
    start(&service, &owner, &parent).await.expect("parent");
    let child =
        ContextId::derived_from_child_session(&parent, &EngineSessionId::mint(&IdClock::new()));

    assert!(service.open_child(&parent, &child).await.expect("opened"));
    assert!(!service.open_child(&parent, &child).await.expect("again"));
    assert_eq!(
        registered(&pool, &child).await,
        vec![(
            owner.as_str().to_owned(),
            "session".to_owned(),
            AGENT.to_owned()
        )]
    );
}

#[tokio::test]
async fn a_rename_names_the_sessions_context() {
    let pool = test_db_pool().await;
    let service = SessionService::new(SessionRepository::new(&pool), None);
    let owner = seed_user(&pool).await;
    let context_id = ContextId::generate();
    start(&service, &owner, &context_id).await.expect("started");

    service
        .rename(&owner, &context_id, "Quarterly plan")
        .await
        .expect("renamed");
    assert_eq!(
        registered(&pool, &context_id).await,
        vec![(
            owner.as_str().to_owned(),
            "session".to_owned(),
            "Quarterly plan".to_owned()
        )]
    );
}
