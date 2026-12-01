//! DB-backed behavioural tests for [`GovernanceDecisionRepository`].
//!
//! The repository is the single writer for `governance_decisions`. These tests
//! assert both halves of its contract: a healthy pool persists an audit row
//! that reads back with the values written, and a dead pool propagates the
//! typed `sqlx::Error` rather than silently swallowing it.

use std::sync::LazyLock;

use systemprompt_governance::authz::{
    DecisionTag, GovernanceDecisionRecord, GovernanceDecisionRepository,
    list_trace_ids_with_decision, list_user_governance_decisions,
};
use systemprompt_identifiers::{Actor, ContextId, SessionId, TraceId, UserId};
use systemprompt_test_fixtures::{DisposableDb, closed_db_pool, seed_user_row, test_db_pool};
use uuid::Uuid;

static SESSION: LazyLock<SessionId> = LazyLock::new(|| SessionId::new("sess-audit"));
static CONTEXT: LazyLock<ContextId> = LazyLock::new(|| ContextId::from_uuid(Uuid::from_u128(1)));

fn record<'a>(
    id: &'a str,
    actor: &'a Actor,
    evaluated: &'a serde_json::Value,
) -> GovernanceDecisionRecord<'a> {
    GovernanceDecisionRecord {
        id,
        actor,
        session_id: Some(&SESSION),
        tool_name: "audit-tool",
        agent_id: None,
        agent_scope: None,
        decision: DecisionTag::Deny,
        policy: "authz_default_deny",
        reason: "unit-test",
        evaluated_rules: evaluated,
        plugin_id: None,
        act_chain: &[],
        context_id: &CONTEXT,
        task_id: None,
        trace_id: None,
        client_id: None,
        tool_use_id: None,
    }
}

fn error_subscriber_guard() -> tracing::subscriber::DefaultGuard {
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::ERROR)
        .with_test_writer()
        .finish();
    tracing::subscriber::set_default(subscriber)
}

#[tokio::test]
async fn insert_through_closed_pool_propagates_sqlx_error() {
    // An ERROR-level subscriber is active so the audit-drop log fields (actor
    // id, session id, policy, decision) are evaluated on the failure path.
    let _guard = error_subscriber_guard();
    let db = closed_db_pool().await;
    let pool = db.write_pool();
    let repo = GovernanceDecisionRepository::from_pool(pool);

    let id = Uuid::new_v4().to_string();
    let actor = Actor::user(UserId::new("audit-user"));
    let evaluated = serde_json::json!([]);
    let err = repo
        .insert(&record(&id, &actor, &evaluated))
        .await
        .expect_err("a closed pool must surface the failure, not drop the audit row");
    assert!(
        matches!(
            err,
            systemprompt_models::errors::RepositoryError::Database { sqlstate: None, .. }
        ),
        "expected the closed pool as an unclassified database error, got {err:?}"
    );
}

#[tokio::test]
async fn insert_persists_a_decision_row() {
    let pool = test_db_pool().await.write_pool();
    let repo = GovernanceDecisionRepository::from_pool(pool.clone());

    // pool() exposes the same handle the repository writes through.
    assert!(!repo.pool().is_closed(), "live repository pool is open");

    let id = Uuid::new_v4().to_string();
    let actor = Actor::user(UserId::new("audit-user-live"));
    let evaluated = serde_json::json!({"source": "unit-test"});
    repo.insert(&record(&id, &actor, &evaluated))
        .await
        .expect("insert succeeds against a live pool");

    let row: (String, String, String, String) = sqlx::query_as(
        "SELECT policy, decision, reason, actor_kind FROM governance_decisions WHERE id = $1",
    )
    .bind(&id)
    .fetch_one(&*pool)
    .await
    .expect("row is queryable after insert");
    assert_eq!(row.0, "authz_default_deny");
    assert_eq!(row.1, "deny");
    assert_eq!(row.2, "unit-test");
    assert_eq!(row.3, "user");

    sqlx::query("DELETE FROM governance_decisions WHERE id = $1")
        .bind(&id)
        .execute(&*pool)
        .await
        .expect("cleanup");
}

#[tokio::test]
async fn trace_lookup_is_distinct_and_filters_by_decision_and_time()
-> Result<(), Box<dyn std::error::Error>> {
    let owned = DisposableDb::with_schema("governance_trace_lookup").await;
    let db = owned.test_pool().await;
    let pool = db.write_pool();
    let actor = Actor::user(UserId::new("audit-trace-user"));
    seed_user_row(&db, &actor.user_id, "audit-trace-user@example.invalid").await?;
    let evaluated = serde_json::json!([]);
    let cutoff = chrono::Utc::now() - chrono::Duration::hours(1);

    let recent = TraceId::new("trace-recent");
    let allow = TraceId::new("trace-allow");
    for (id, decision, trace_id) in [
        ("recent-deny-a", DecisionTag::Deny, Some(&recent)),
        ("recent-deny-b", DecisionTag::Deny, Some(&recent)),
        ("recent-allow", DecisionTag::Allow, Some(&allow)),
        ("null-deny", DecisionTag::Deny, None),
    ] {
        let mut row = record(id, &actor, &evaluated);
        row.decision = decision;
        row.trace_id = trace_id;
        GovernanceDecisionRepository::from_pool(pool.clone())
            .insert(&row)
            .await?;
    }
    sqlx::query(
        "INSERT INTO governance_decisions(\
         id,user_id,session_id,tool_name,decision,policy,reason,evaluated_rules,\
         actor_kind,actor_id,act_chain,context_id,trace_id,created_at) \
         VALUES($1,$2,'sess-audit','audit-tool','deny','authz_default_deny','unit-test',\
         '[]'::jsonb,'user',$2,'[]'::jsonb,'ctx_unit_test','trace-old',$3)",
    )
    .bind("old-deny")
    .bind(actor.user_id.as_str())
    .bind(cutoff - chrono::Duration::hours(1))
    .execute(pool.as_ref())
    .await?;

    let mut all = list_trace_ids_with_decision(pool.as_ref(), "deny", None).await?;
    all.sort();
    assert_eq!(all, vec!["trace-old".to_owned(), "trace-recent".to_owned()]);
    let recent = list_trace_ids_with_decision(pool.as_ref(), "deny", Some(cutoff)).await?;
    assert_eq!(recent, vec!["trace-recent".to_owned()]);
    let allowed = list_trace_ids_with_decision(pool.as_ref(), "allow", None).await?;
    assert_eq!(allowed, vec!["trace-allow".to_owned()]);

    pool.close().await;
    drop(pool);
    drop(db);
    owned.drop_now().await;
    Ok(())
}

// A user's decision list holds the govern hook's tool-call rows only: an
// entity authz check's row (no call in its audit blob) and the gateway's
// prompt verdict are never listed, across sessions or within one.
#[tokio::test]
async fn the_users_decision_list_holds_tool_calls_only() {
    let pool = test_db_pool().await.write_pool();
    let repo = GovernanceDecisionRepository::from_pool(pool.clone());
    let user = UserId::new(format!("audit-list-{}", Uuid::new_v4()));
    let actor = Actor::user(user.clone());
    let authz = serde_json::json!({"entity_type": "mcp_server", "entity_id": "drive"});
    let call = serde_json::json!({"call_id": "call_1", "origin": "governed"});
    let (authz_id, tool_id, prompt_id) = (
        Uuid::new_v4().to_string(),
        Uuid::new_v4().to_string(),
        Uuid::new_v4().to_string(),
    );
    repo.insert(&record(&authz_id, &actor, &authz))
        .await
        .expect("authz row");
    let mut tool = record(&tool_id, &actor, &call);
    tool.tool_name = "bash";
    tool.policy = "blocklist";
    repo.insert(&tool).await.expect("tool row");
    let mut prompt = record(&prompt_id, &actor, &call);
    prompt.tool_name = "user_prompt";
    repo.insert(&prompt).await.expect("prompt row");

    for session in [None, Some(SESSION.as_str())] {
        let rows = list_user_governance_decisions(&pool, &user, session, None, 50)
            .await
            .expect("the list reads");
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, [tool_id.as_str()], "session filter {session:?}");
        assert_eq!(rows[0].tool_name, "bash");
        assert_eq!(rows[0].policy, "blocklist");
    }

    for id in [&authz_id, &tool_id, &prompt_id] {
        sqlx::query("DELETE FROM governance_decisions WHERE id = $1")
            .bind(id)
            .execute(&*pool)
            .await
            .expect("cleanup");
    }
}
