//! The live-page state in Postgres: manifests, consents, one-shot approvals,
//! cached reads and the call audit.
//!
//! The database is the one `LIVE_PAGES_TEST_DATABASE_URL` names, else
//! `DATABASE_URL`, with the `live_page_*` tables installed. Without one, or
//! without the tables, each test returns early: the store needs Postgres, and
//! the unit run has none.

use std::sync::Arc;

use chrono::{Duration, Utc};
use serde_json::json;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use systemprompt_database::Database;
use systemprompt_documents::live_pages::{
    ApprovalKey, CallKey, CallPath, ConsentRecord, LivePageRepository, LivePageStore,
    StoredManifest, ToolCallAudit,
};
use systemprompt_identifiers::{DocumentId, McpServerId, McpToolName, UserId};
use systemprompt_models::documents::live_pages::{CONTRACT_VERSION, Capabilities};

struct Fixture {
    pool: PgPool,
    store: LivePageRepository,
}

async fn open() -> Option<Fixture> {
    let url = std::env::var("LIVE_PAGES_TEST_DATABASE_URL")
        .or_else(|_unset| std::env::var("DATABASE_URL"))
        .ok()?;
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await
        .ok()?;
    let installed: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('live_page_consents')::text")
            .fetch_one(&pool)
            .await
            .ok()?;
    installed?;
    let shared = Arc::new(pool.clone());
    let database = Arc::new(Database::from_pools(shared, None));
    Some(Fixture {
        pool,
        store: LivePageRepository::new(&database),
    })
}

fn person() -> UserId {
    UserId::new(format!("live-page-{}", DocumentId::generate()))
}

fn call(user: &UserId, document: &DocumentId, tool: &str, input: &str) -> CallKey {
    CallKey {
        user: user.clone(),
        document: document.clone(),
        server: McpServerId::new("crm"),
        tool: McpToolName::new(tool),
        input_hash: input.to_owned(),
    }
}

#[tokio::test]
async fn a_manifest_is_recorded_replaced_and_forgotten() {
    let Some(fixture) = open().await else { return };
    let document = DocumentId::generate();
    assert_eq!(fixture.store.find_manifest(&document).await.unwrap(), None);
    let first = StoredManifest {
        capabilities: Capabilities::parse(
            r#"{"mcp":{"servers":[{"server":"crm","tools":["lookup"]}]}}"#,
        )
        .unwrap(),
        contract_version: CONTRACT_VERSION.to_owned(),
    };
    fixture
        .store
        .set_manifest(&document, &first, &person())
        .await
        .unwrap();
    assert_eq!(
        fixture.store.find_manifest(&document).await.unwrap(),
        Some(first)
    );
    let second = StoredManifest {
        capabilities: Capabilities::parse(r#"{"artifact":{}}"#).unwrap(),
        contract_version: CONTRACT_VERSION.to_owned(),
    };
    fixture
        .store
        .set_manifest(&document, &second, &person())
        .await
        .unwrap();
    assert_eq!(
        fixture.store.find_manifest(&document).await.unwrap(),
        Some(second)
    );
    fixture.store.delete_manifest(&document).await.unwrap();
    assert_eq!(fixture.store.find_manifest(&document).await.unwrap(), None);
}

#[tokio::test]
async fn a_consent_is_one_standing_answer_per_scope_and_viewer() {
    let Some(fixture) = open().await else { return };
    let (viewer, other, document) = (person(), person(), DocumentId::generate());
    let decide = |scope: &str, granted| ConsentRecord {
        scope: scope.to_owned(),
        granted,
    };
    fixture
        .store
        .set_consent(&viewer, &document, &decide("mcp:crm", true))
        .await
        .unwrap();
    fixture
        .store
        .set_consent(&viewer, &document, &decide("mcp:crm", false))
        .await
        .unwrap();
    fixture
        .store
        .set_consent(&viewer, &document, &decide("mcp:erp", true))
        .await
        .unwrap();
    assert_eq!(
        fixture
            .store
            .list_consents(&viewer, &document)
            .await
            .unwrap(),
        vec![decide("mcp:crm", false), decide("mcp:erp", true)]
    );
    assert!(
        fixture
            .store
            .list_consents(&other, &document)
            .await
            .unwrap()
            .is_empty()
    );
    fixture
        .store
        .delete_consent(&viewer, &document, "mcp:crm")
        .await
        .unwrap();
    assert_eq!(
        fixture
            .store
            .list_consents(&viewer, &document)
            .await
            .unwrap(),
        vec![decide("mcp:erp", true)]
    );
}

#[tokio::test]
async fn an_approval_is_spent_once_and_only_by_its_exact_call() {
    let Some(fixture) = open().await else { return };
    let (viewer, document) = (person(), DocumentId::generate());
    let approval = ApprovalKey {
        id: format!("ap-{document}"),
        call: call(&viewer, &document, "update", "h1"),
    };
    fixture
        .store
        .insert_approval(&approval, Utc::now() + Duration::seconds(120))
        .await
        .unwrap();
    let other_input = ApprovalKey {
        id: approval.id.clone(),
        call: call(&viewer, &document, "update", "h2"),
    };
    let other_viewer = ApprovalKey {
        id: approval.id.clone(),
        call: call(&person(), &document, "update", "h1"),
    };
    assert!(!fixture.store.delete_approval(&other_input).await.unwrap());
    assert!(!fixture.store.delete_approval(&other_viewer).await.unwrap());
    assert!(fixture.store.delete_approval(&approval).await.unwrap());
    assert!(!fixture.store.delete_approval(&approval).await.unwrap());
}

#[tokio::test]
async fn an_expired_approval_is_never_spent() {
    let Some(fixture) = open().await else { return };
    let (viewer, document) = (person(), DocumentId::generate());
    let approval = ApprovalKey {
        id: format!("old-{document}"),
        call: call(&viewer, &document, "update", "h"),
    };
    fixture
        .store
        .insert_approval(&approval, Utc::now() - Duration::seconds(1))
        .await
        .unwrap();
    assert!(!fixture.store.delete_approval(&approval).await.unwrap());
}

#[tokio::test]
async fn a_cached_read_answers_until_it_expires_and_goes_with_its_server() {
    let Some(fixture) = open().await else { return };
    let (viewer, document) = (person(), DocumentId::generate());
    let fresh = call(&viewer, &document, "lookup", "h1");
    let stale = call(&viewer, &document, "lookup", "h2");
    let later = Utc::now() + Duration::seconds(60);
    fixture
        .store
        .set_cached_call(&fresh, &json!({"n": 1}), later)
        .await
        .unwrap();
    fixture
        .store
        .set_cached_call(&fresh, &json!({"n": 2}), later)
        .await
        .unwrap();
    fixture
        .store
        .set_cached_call(&stale, &json!({"n": 3}), Utc::now() - Duration::seconds(1))
        .await
        .unwrap();
    let cached = fixture
        .store
        .find_cached_call(&fresh)
        .await
        .unwrap()
        .expect("cached");
    assert_eq!(cached.result, json!({"n": 2}));
    assert!(
        fixture
            .store
            .find_cached_call(&stale)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        fixture
            .store
            .find_cached_call(&call(&person(), &document, "lookup", "h1"))
            .await
            .unwrap()
            .is_none()
    );
    fixture
        .store
        .delete_cached_calls(&viewer, &document, Some(&McpServerId::new("erp")))
        .await
        .unwrap();
    assert!(
        fixture
            .store
            .find_cached_call(&fresh)
            .await
            .unwrap()
            .is_some()
    );
    fixture
        .store
        .delete_cached_calls(&viewer, &document, Some(&McpServerId::new("crm")))
        .await
        .unwrap();
    assert!(
        fixture
            .store
            .find_cached_call(&fresh)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn every_call_leaves_one_audit_row_without_its_input() {
    let Some(fixture) = open().await else { return };
    let (viewer, document) = (person(), DocumentId::generate());
    for (outcome, path) in [
        ("ok", Some(CallPath::Read)),
        ("cached", Some(CallPath::Read)),
        ("approval_required", None),
        ("ok", Some(CallPath::Approved)),
    ] {
        let audit = ToolCallAudit {
            user: viewer.clone(),
            document: document.clone(),
            server: McpServerId::new("crm"),
            tool: McpToolName::new("lookup"),
            outcome,
            duration_ms: 7,
            input_hash: Some("hash-1".to_owned()),
            path,
        };
        fixture.store.insert_tool_call(&audit).await.unwrap();
    }
    let outcomes: Vec<String> = sqlx::query_scalar(
        "SELECT outcome FROM live_page_tool_calls WHERE user_id = $1 ORDER BY id",
    )
    .bind(viewer.as_str())
    .fetch_all(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(outcomes, ["ok", "cached", "approval_required", "ok"]);
    let paths: Vec<(Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT path, input_hash FROM live_page_tool_calls WHERE user_id = $1 ORDER BY id",
    )
    .bind(viewer.as_str())
    .fetch_all(&fixture.pool)
    .await
    .unwrap();
    let hash = Some("hash-1".to_owned());
    assert_eq!(
        paths,
        [
            (Some("read".to_owned()), hash.clone()),
            (Some("read".to_owned()), hash.clone()),
            (None, hash.clone()),
            (Some("approved".to_owned()), hash),
        ]
    );
}
