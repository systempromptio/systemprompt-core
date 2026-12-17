// MCP Events (SEP-3415) on the toolset host: the declared capability,
// `events/list` per caller, the refusals that open no stream, replay from a
// cursor with stable ids, per-person delivery and the stream cap.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use rmcp::model::{
    CallToolResult, ClientRequest, CustomNotification, CustomRequest, NotificationMetaObject, Tool,
};
use rmcp::service::NotificationContext;
use rmcp::{ErrorData as McpError, RoleClient, ServerHandler, ServiceError};
use serde_json::{Map, Value, json};
use systemprompt_identifiers::{McpEventKey, McpServerId, SessionId, UserId};
use systemprompt_mcp::host::{McpEventHub, McpEventPublisher, McpEventsConfig, ToolsetServer};
use systemprompt_mcp::repository::McpEventRepository;
use systemprompt_mcp::{McpDomainError, McpToolset, ToolsetCall};
use systemprompt_models::auth::{AuthenticatedUser, McpHopIdentity, Permission, UserType};
use systemprompt_models::mcp::{
    EVENTS_EXTENSION_ID, EventAudience, EventSubscription, MAX_EVENT_DATA_BYTES, ToolsetEvent,
    ToolsetEventType,
};
use systemprompt_test_fixtures::{FIXTURE_EXTERNAL_URL, mint_bridge_jwt, mint_mcp_hop_identity};
use systemprompt_traits::{
    BackgroundTasks, BoxedSource, CallerLiveness, DynCallerLiveness, LiveCaller,
};

use crate::toolset_server_gate::{connect, connect_with};
use crate::toolset_server_live::{SERVER, admin_caller, allow, caller_as, parts, user_caller};

#[derive(Debug)]
struct EventToolset {
    id: &'static str,
    tools: &'static [&'static str],
    event: String,
}

#[async_trait]
impl McpToolset for EventToolset {
    fn id(&self) -> &str {
        self.id
    }

    fn tools(&self) -> Vec<Tool> {
        self.tools
            .iter()
            .map(|name| Tool::new(*name, "fake", Arc::new(Map::new())))
            .collect()
    }

    async fn call(&self, _call: ToolsetCall<'_>) -> Result<CallToolResult, McpError> {
        Ok(CallToolResult::success(vec![]))
    }

    fn event_types(&self) -> Vec<ToolsetEventType> {
        vec![ToolsetEventType {
            name: self.event.clone(),
            description: "a test event".to_owned(),
            input_schema: Map::new(),
            payload_schema: Map::new(),
        }]
    }

    fn validate_subscription(&self, subscription: &EventSubscription<'_>) -> Result<(), McpError> {
        if subscription.arguments.contains_key("bad") {
            return Err(McpError::invalid_params("bad argument", None));
        }
        Ok(())
    }

    fn accepts(&self, subscription: &EventSubscription<'_>, event: &ToolsetEvent) -> bool {
        subscription
            .arguments
            .get("only")
            .is_none_or(|only| event.data.get("kind") == Some(only))
    }
}

struct Hosted {
    server: ToolsetServer,
    open_event: String,
    admin_event: String,
    publisher: McpEventPublisher,
}

fn limits(max_streams_per_user: usize) -> McpEventsConfig {
    McpEventsConfig {
        heartbeat: Duration::from_millis(100),
        max_stream_lifetime: Duration::from_millis(600),
        max_streams_per_user,
        max_streams_per_service_account: max_streams_per_user,
    }
}

fn key() -> McpEventKey {
    McpEventKey::new(uuid::Uuid::new_v4().simple().to_string())
}

#[derive(Debug)]
struct Switch(Arc<AtomicBool>);

#[async_trait]
impl CallerLiveness for Switch {
    async fn attest(
        &self,
        _user: &UserId,
        _session: &SessionId,
    ) -> Result<Option<LiveCaller>, BoxedSource> {
        Ok(self.0.load(Ordering::SeqCst).then_some(LiveCaller {
            service_account: false,
        }))
    }
}

#[derive(Debug)]
struct ServiceAccount;

#[async_trait]
impl CallerLiveness for ServiceAccount {
    async fn attest(
        &self,
        _user: &UserId,
        _session: &SessionId,
    ) -> Result<Option<LiveCaller>, BoxedSource> {
        Ok(Some(LiveCaller {
            service_account: true,
        }))
    }
}

fn hop_caller(user_type: UserType, credential_exp: Option<i64>) -> Vec<(String, String)> {
    let email = "events-hop@test.invalid";
    let user = AuthenticatedUser::new(
        UserId::new(uuid::Uuid::new_v4().to_string()),
        email.to_owned(),
        email.to_owned(),
        vec![Permission::User],
    );
    let relay = mint_bridge_jwt(&user.id, email, FIXTURE_EXTERNAL_URL);
    let identity = McpHopIdentity {
        user_id: user.id.clone(),
        user: Some(user),
        session_id: SessionId::generate(),
        user_type,
        client_id: None,
        act_chain: Vec::new(),
        purpose: None,
        interaction: None,
        mcp_session: None,
        credential_exp,
    };
    let hop = mint_mcp_hop_identity(&McpServerId::new(SERVER), &identity, FIXTURE_EXTERNAL_URL);
    vec![
        ("x-systemprompt-mcp-hop".to_owned(), hop),
        (
            "authorization".to_owned(),
            format!("Bearer {}", relay.as_str()),
        ),
    ]
}

async fn hosted(config: Option<McpEventsConfig>) -> Hosted {
    hosted_with(config, None).await
}

async fn hosted_with(
    config: Option<McpEventsConfig>,
    liveness: Option<DynCallerLiveness>,
) -> Hosted {
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let open_event = format!("tick.{suffix}");
    let admin_event = format!("ticket.{suffix}");
    let sets: Vec<Box<dyn McpToolset>> = vec![
        Box::new(EventToolset {
            id: "issues",
            tools: &[],
            event: open_event.clone(),
        }),
        Box::new(EventToolset {
            id: "admin",
            tools: &["grant_role"],
            event: admin_event.clone(),
        }),
    ];
    let (mut parts, _recorded) = parts(SERVER, allow(), None, sets).await;
    if let Some(liveness) = liveness {
        parts.authz.liveness = liveness;
    }
    let db = systemprompt_test_fixtures::test_db_pool().await;
    let server_id = McpServerId::new(SERVER);
    let server = ToolsetServer::new(parts).expect("server builds");
    let server = match config {
        Some(config) => server.with_events(McpEventHub::start(
            McpEventRepository::new(&db),
            db.pool(),
            &server_id,
            config,
            &BackgroundTasks::new(),
        )),
        None => server,
    };
    Hosted {
        server,
        open_event,
        admin_event,
        publisher: McpEventPublisher::new(McpEventRepository::new(&db), server_id),
    }
}

#[derive(Debug, Clone, Default)]
struct Collector(Arc<Mutex<Vec<(String, Value, bool)>>>);

impl Collector {
    fn seen(&self) -> Vec<(String, Value, bool)> {
        self.0.lock().expect("lock").clone()
    }

    fn of(&self, method: &str) -> Vec<Value> {
        self.seen()
            .into_iter()
            .filter(|(seen, _, _)| seen == method)
            .map(|(_, params, _)| params)
            .collect()
    }
}

impl rmcp::ClientHandler for Collector {
    async fn on_custom_notification(
        &self,
        notification: CustomNotification,
        context: NotificationContext<RoleClient>,
    ) {
        let tagged = context
            .extensions
            .get::<NotificationMetaObject>()
            .is_some_and(|meta| meta.subscription_id().is_some());
        self.0.lock().expect("lock").push((
            notification.method,
            notification.params.unwrap_or(Value::Null),
            tagged,
        ));
    }
}

fn request(method: &str, params: Value) -> ClientRequest {
    ClientRequest::CustomRequest(CustomRequest::new(method, Some(params)))
}

fn code(error: ServiceError) -> i32 {
    match error {
        ServiceError::McpError(error) => error.code.0,
        other => panic!("expected a JSON-RPC error, got {other}"),
    }
}

fn data(kind: &str) -> Map<String, Value> {
    match json!({ "kind": kind }) {
        Value::Object(object) => object,
        _ => Map::new(),
    }
}

#[tokio::test]
async fn the_events_extension_is_declared_only_with_a_hub() {
    let without = hosted(None).await;
    assert!(without.server.declares_events());
    assert!(without.server.get_info().capabilities.extensions.is_none());

    let with = hosted(Some(limits(4))).await;
    let extensions = with
        .server
        .get_info()
        .capabilities
        .extensions
        .expect("extensions");
    assert!(extensions.contains_key(EVENTS_EXTENSION_ID));
}

#[tokio::test]
async fn events_list_answers_only_the_types_the_caller_may_use() {
    let fx = hosted(Some(limits(4))).await;
    let listed = |caller| {
        let server = fx.server.clone();
        async move {
            let client = connect(&server, caller).await;
            let result = client
                .send_request(request("events/list", json!({})))
                .await
                .expect("list");
            let value = serde_json::to_value(result).expect("json");
            value["events"]
                .as_array()
                .expect("events array")
                .iter()
                .map(|event| {
                    assert_eq!(event["delivery"], json!(["push"]));
                    event["name"].as_str().expect("name").to_owned()
                })
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(listed(user_caller()).await, [fx.open_event.clone()]);
    assert_eq!(
        listed(admin_caller()).await,
        [fx.open_event.clone(), fx.admin_event.clone()]
    );
}

#[tokio::test]
async fn a_stream_that_cannot_open_is_a_json_rpc_error() {
    let fx = hosted(Some(limits(4))).await;
    let client = connect(&fx.server, user_caller()).await;
    let open = |params| client.send_request(request("events/stream", params));

    let unknown = open(json!({ "name": "absent" }))
        .await
        .expect_err("unknown");
    assert_eq!(code(unknown), -32023);
    let forbidden = open(json!({ "name": fx.admin_event }))
        .await
        .expect_err("forbidden");
    assert_eq!(code(forbidden), -32024);
    let invalid = open(json!({ "name": fx.open_event, "arguments": { "bad": 1 } }))
        .await
        .expect_err("invalid");
    assert_eq!(code(invalid), -32602);
    let malformed = open(json!({ "arguments": {} })).await.expect_err("no name");
    assert_eq!(code(malformed), -32602);
}

#[tokio::test]
async fn a_server_without_a_hub_refuses_push_and_one_at_its_cap_is_exhausted() {
    let none = hosted(None).await;
    let client = connect(&none.server, user_caller()).await;
    let unsupported = client
        .send_request(request("events/stream", json!({ "name": none.open_event })))
        .await
        .expect_err("no hub");
    assert_eq!(code(unsupported), -32026);

    let capped = hosted(Some(limits(0))).await;
    let client = connect(&capped.server, user_caller()).await;
    let exhausted = client
        .send_request(request(
            "events/stream",
            json!({ "name": capped.open_event }),
        ))
        .await
        .expect_err("cap");
    assert_eq!(code(exhausted), -32025);
}

#[tokio::test]
async fn a_stream_replays_from_its_cursor_with_stable_ids_and_closes_at_its_lifetime() {
    let fx = hosted(Some(limits(4))).await;
    let everyone = EventAudience::Everyone;
    let before = fx
        .publisher
        .publish(&fx.open_event, &key(), &everyone, data("before"))
        .await
        .expect("publish");
    let first = fx
        .publisher
        .publish(&fx.open_event, &key(), &everyone, data("keep"))
        .await
        .expect("publish");
    fx.publisher
        .publish(&fx.open_event, &key(), &everyone, data("drop"))
        .await
        .expect("publish");

    let run = |cursor: String| {
        let server = fx.server.clone();
        let name = fx.open_event.clone();
        async move {
            let collector = Collector::default();
            let client = connect_with(&server, user_caller(), collector.clone()).await;
            let closed = client
                .send_request(request(
                    "events/stream",
                    json!({ "name": name, "cursor": cursor, "arguments": { "only": "keep" } }),
                ))
                .await
                .expect("stream closes with a result");
            (collector, serde_json::to_value(closed).expect("json"))
        }
    };

    let publisher = fx.publisher.clone();
    let live_event = fx.open_event.clone();
    let live = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        publisher
            .publish(&live_event, &key(), &EventAudience::Everyone, data("keep"))
            .await
            .expect("publish")
    });
    let (collector, closed) = run(before.cursor.to_string()).await;
    let live = live.await.expect("join");

    assert_eq!(closed["resultType"], "complete");
    assert!(collector.seen().iter().all(|(_, _, tagged)| *tagged));
    let active = collector.of("notifications/events/active");
    assert_eq!(active.len(), 1);
    assert_eq!(active[0]["cursor"], before.cursor.to_string());
    assert_eq!(active[0]["truncated"], false);
    assert_eq!(active[0]["heartbeatMs"], 100);
    let events = collector.of("notifications/events/event");
    let ids: Vec<&str> = events
        .iter()
        .map(|event| event["eventId"].as_str().expect("id"))
        .collect();
    assert_eq!(ids, [first.id.as_str(), live.id.as_str()]);
    assert_eq!(events[0]["cursor"], first.cursor.to_string());
    assert_eq!(events[0]["data"]["kind"], "keep");
    assert!(!collector.of("notifications/events/heartbeat").is_empty());

    let (again, _) = run(before.cursor.to_string()).await;
    let replayed = again.of("notifications/events/event");
    assert_eq!(replayed[0]["eventId"], first.id.as_str());
    assert_eq!(replayed[1]["eventId"], live.id.as_str());

    let (unknown, _) = run("not-a-cursor".to_owned()).await;
    assert_eq!(
        unknown.of("notifications/events/active")[0]["truncated"],
        true
    );
    assert!(unknown.of("notifications/events/event").is_empty());
}

async fn seeded_user(prefix: &str) -> UserId {
    let id = systemprompt_test_fixtures::unique_user_id(prefix);
    let db = systemprompt_test_fixtures::test_db_pool().await;
    sqlx::query(
        "INSERT INTO users (id, name, email, roles) VALUES ($1, $1, $2, '{}'::TEXT[]) ON CONFLICT \
         DO NOTHING",
    )
    .bind(id.as_str())
    .bind(format!("{}@events.invalid", id.as_str()))
    .execute(db.pool().as_ref())
    .await
    .expect("seed user");
    id
}

#[tokio::test]
async fn an_event_addressed_to_one_person_reaches_no_other_stream() {
    let fx = hosted(Some(limits(4))).await;
    let owner = seeded_user("events-owner").await;
    let other = seeded_user("events-other").await;
    let start = fx
        .publisher
        .publish(
            &fx.open_event,
            &key(),
            &EventAudience::Everyone,
            data("start"),
        )
        .await
        .expect("publish");
    let private = fx
        .publisher
        .publish(
            &fx.open_event,
            &key(),
            &EventAudience::User(owner.clone()),
            data("private"),
        )
        .await
        .expect("publish");

    let received = |user: UserId| {
        let server = fx.server.clone();
        let name = fx.open_event.clone();
        let cursor = start.cursor.to_string();
        async move {
            let collector = Collector::default();
            let caller = caller_as(user, "events-person@test.invalid", vec![Permission::User]);
            let client = connect_with(&server, caller, collector.clone()).await;
            client
                .send_request(request(
                    "events/stream",
                    json!({ "name": name, "cursor": cursor }),
                ))
                .await
                .expect("stream closes");
            collector
                .of("notifications/events/event")
                .iter()
                .map(|event| event["eventId"].as_str().expect("id").to_owned())
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(received(owner).await, [private.id.as_str().to_owned()]);
    assert!(received(other).await.is_empty());
}

#[tokio::test]
async fn a_repeated_key_is_the_same_event_and_oversized_data_is_refused() {
    let fx = hosted(Some(limits(4))).await;
    let everyone = EventAudience::Everyone;
    let repeated = key();
    let first = fx
        .publisher
        .publish(&fx.open_event, &repeated, &everyone, data("first"))
        .await
        .expect("publish");
    let again = fx
        .publisher
        .publish(&fx.open_event, &repeated, &everyone, data("second"))
        .await
        .expect("publish");
    assert_eq!(again.id, first.id);
    assert_eq!(again.cursor, first.cursor);
    assert_eq!(again.data["kind"], "first");

    let other = fx
        .publisher
        .publish(&fx.open_event, &key(), &everyone, data("second"))
        .await
        .expect("publish");
    assert_ne!(other.id, first.id);
    assert!(other.cursor > first.cursor);

    let mut oversized = data("big");
    oversized.insert(
        "blob".to_owned(),
        Value::String("x".repeat(MAX_EVENT_DATA_BYTES)),
    );
    let refused = fx
        .publisher
        .publish(&fx.open_event, &key(), &everyone, oversized)
        .await
        .expect_err("oversized data");
    assert!(matches!(
        refused,
        McpDomainError::EventTooLarge { max, .. } if max == MAX_EVENT_DATA_BYTES
    ));
}

#[tokio::test]
async fn a_service_account_is_counted_against_its_own_cap() {
    let fx = hosted(Some(McpEventsConfig {
        heartbeat: Duration::from_millis(100),
        max_stream_lifetime: Duration::from_millis(300),
        max_streams_per_user: 0,
        max_streams_per_service_account: 1,
    }))
    .await;
    let stream = || request("events/stream", json!({ "name": fx.open_event }));

    let person = connect(&fx.server, hop_caller(UserType::User, None)).await;
    let exhausted = person.send_request(stream()).await.expect_err("cap");
    assert_eq!(code(exhausted), -32025);

    let service = connect(&fx.server, hop_caller(UserType::Service, None)).await;
    service
        .send_request(stream())
        .await
        .expect("a service account opens a stream");
}

#[tokio::test]
async fn a_service_account_holding_the_user_role_is_counted_against_its_own_cap() {
    let fx = hosted_with(
        Some(McpEventsConfig {
            heartbeat: Duration::from_millis(100),
            max_stream_lifetime: Duration::from_millis(300),
            max_streams_per_user: 0,
            max_streams_per_service_account: 1,
        }),
        Some(Arc::new(ServiceAccount)),
    )
    .await;
    let account = connect(&fx.server, hop_caller(UserType::User, None)).await;
    account
        .send_request(request("events/stream", json!({ "name": fx.open_event })))
        .await
        .expect("an account attested as a service account opens a stream");
}

#[tokio::test]
async fn a_caller_who_is_not_live_opens_no_stream() {
    let fx = hosted_with(
        Some(limits(4)),
        Some(Arc::new(Switch(Arc::new(AtomicBool::new(false))))),
    )
    .await;
    let collector = Collector::default();
    let client = connect_with(&fx.server, user_caller(), collector.clone()).await;
    let refused = client
        .send_request(request("events/stream", json!({ "name": fx.open_event })))
        .await
        .expect_err("a caller who is not live is refused");

    assert_eq!(code(refused), -32024);
    assert!(collector.of("notifications/events/active").is_empty());
}

#[tokio::test]
async fn a_caller_who_is_no_longer_live_is_terminated_on_the_heartbeat() {
    let live = Arc::new(AtomicBool::new(true));
    let fx = hosted_with(
        Some(McpEventsConfig {
            heartbeat: Duration::from_millis(100),
            max_stream_lifetime: Duration::from_secs(30),
            max_streams_per_user: 4,
            max_streams_per_service_account: 4,
        }),
        Some(Arc::new(Switch(Arc::clone(&live)))),
    )
    .await;
    let collector = Collector::default();
    let client = connect_with(&fx.server, user_caller(), collector.clone()).await;
    let revoke = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(250)).await;
        live.store(false, Ordering::SeqCst);
    });
    let started = Instant::now();
    client
        .send_request(request("events/stream", json!({ "name": fx.open_event })))
        .await
        .expect("stream closes");
    revoke.await.expect("join");

    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(!collector.of("notifications/events/heartbeat").is_empty());
    let terminated = collector.of("notifications/events/terminated");
    assert_eq!(terminated.len(), 1);
    assert_eq!(
        terminated[0]["error"]["data"]["reason"],
        "Credential no longer valid"
    );
}

#[tokio::test]
async fn a_stream_closes_when_the_credential_that_opened_it_expires() {
    let fx = hosted(Some(McpEventsConfig {
        heartbeat: Duration::from_millis(100),
        max_stream_lifetime: Duration::from_secs(30),
        max_streams_per_user: 4,
        max_streams_per_service_account: 4,
    }))
    .await;
    let collector = Collector::default();
    let expiry = chrono::Utc::now().timestamp() + 1;
    let caller = hop_caller(UserType::User, Some(expiry));
    let client = connect_with(&fx.server, caller, collector.clone()).await;
    let started = Instant::now();
    let closed = client
        .send_request(request("events/stream", json!({ "name": fx.open_event })))
        .await
        .expect("stream closes with a result");

    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(
        serde_json::to_value(closed).expect("json")["resultType"],
        "complete"
    );
    assert!(collector.of("notifications/events/terminated").is_empty());
}

#[tokio::test]
async fn a_stream_is_not_truncated_by_retention_of_another_event_type() {
    let fx = hosted(Some(limits(4))).await;
    let everyone = EventAudience::Everyone;
    let seen = fx
        .publisher
        .publish(&fx.open_event, &key(), &everyone, data("seen"))
        .await
        .expect("publish");
    let mut expired = vec![seen.cursor];
    for _ in 0..3 {
        let noise = fx
            .publisher
            .publish(&fx.admin_event, &key(), &everyone, data("noise"))
            .await
            .expect("publish");
        expired.push(noise.cursor);
    }
    let db = systemprompt_test_fixtures::test_db_pool().await;
    sqlx::query("UPDATE mcp_events SET occurred_at = '1970-01-01T00:00:00Z' WHERE seq = ANY($1)")
        .bind(&expired)
        .execute(db.pool().as_ref())
        .await
        .expect("backdate");
    let cutoff = chrono::DateTime::from_timestamp(365 * 24 * 3600, 0).expect("cutoff");
    while McpEventRepository::new(&db)
        .delete_older_than(cutoff)
        .await
        .expect("purge")
        > 0
    {}
    let next = fx
        .publisher
        .publish(&fx.open_event, &key(), &everyone, data("next"))
        .await
        .expect("publish");

    let collector = Collector::default();
    let client = connect_with(&fx.server, user_caller(), collector.clone()).await;
    client
        .send_request(request(
            "events/stream",
            json!({ "name": fx.open_event, "cursor": seen.cursor.to_string() }),
        ))
        .await
        .expect("stream closes");

    assert_eq!(
        collector.of("notifications/events/active")[0]["truncated"],
        false
    );
    let events = collector.of("notifications/events/event");
    assert_eq!(events[0]["eventId"], next.id.as_str());
}
