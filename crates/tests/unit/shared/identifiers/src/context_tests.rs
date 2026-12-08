use std::collections::HashSet;
use systemprompt_identifiers::engine::{IdClock, SessionId as EngineSessionId};
use systemprompt_identifiers::{
    ClientSessionId, ContextId, DbValue, GatewayConversationId, McpServerId, ServiceName,
    SessionId, TaskId, ToDbValue,
};

#[test]
fn generate_produces_uuid_format() {
    let id = ContextId::generate();
    assert_eq!(id.as_str().len(), 36);
    uuid::Uuid::parse_str(id.as_str()).expect("generate must produce a valid UUID");
}

#[test]
fn generate_round_trips_through_try_new() {
    let id = ContextId::generate();
    let id2 = ContextId::try_new(id.as_str()).unwrap();
    assert_eq!(id, id2);
}

#[test]
fn generate_unique_across_calls() {
    let ids: HashSet<String> = (0..50)
        .map(|_| ContextId::generate().as_str().to_string())
        .collect();
    assert_eq!(ids.len(), 50);
}

#[test]
fn try_new_accepts_valid_uuid() {
    let uuid = "550e8400-e29b-41d4-a716-446655440000";
    let id = ContextId::try_new(uuid).unwrap();
    assert_eq!(id.as_str(), uuid);
}

#[test]
fn try_new_rejects_empty_string() {
    assert!(ContextId::try_new("").is_err());
}

#[test]
fn try_new_rejects_sentinel_system() {
    assert!(ContextId::try_new("system").is_err());
}

#[test]
fn try_new_rejects_plain_string() {
    assert!(ContextId::try_new("not-a-uuid").is_err());
}

#[test]
fn try_new_rejects_prefixed_id() {
    assert!(ContextId::try_new("ctx_abc123").is_err());
}

#[test]
fn display_format() {
    let uuid = "550e8400-e29b-41d4-a716-446655440000";
    let id = ContextId::try_new(uuid).unwrap();
    assert_eq!(format!("{}", id), uuid);
}

#[test]
fn serde_round_trip() {
    let id = ContextId::generate();
    let json = serde_json::to_string(&id).unwrap();
    let deserialized: ContextId = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized, id);
}

#[test]
fn serde_rejects_malformed_string() {
    let result: Result<ContextId, _> = serde_json::from_str("\"not-a-uuid\"");
    assert!(result.is_err());
}

#[test]
fn derived_from_client_session_equals_the_hook_pipelines_owned_derivation() {
    let raw = "9d2c4e6f-1a3b-4c5d-8e7f-0a1b2c3d4e5f";
    let client = ClientSessionId::try_new(raw).expect("valid uuid");
    let owner = systemprompt_identifiers::UserId::new("owner-a");
    assert_eq!(
        ContextId::derived_from_client_session(&owner, &client),
        ContextId::derived_from_owned_session(&owner, raw),
        "a gateway request and the hook events of one run must share a context"
    );
}

#[test]
fn derived_from_client_session_differs_per_user() {
    let client =
        ClientSessionId::try_new("9d2c4e6f-1a3b-4c5d-8e7f-0a1b2c3d4e5f").expect("valid uuid");
    let a = ContextId::derived_from_client_session(
        &systemprompt_identifiers::UserId::new("owner-a"),
        &client,
    );
    let b = ContextId::derived_from_client_session(
        &systemprompt_identifiers::UserId::new("owner-b"),
        &client,
    );
    assert_ne!(
        a, b,
        "one client session named by two users must not collide"
    );
    assert_eq!(
        a,
        ContextId::derived_from_client_session(
            &systemprompt_identifiers::UserId::new("owner-a"),
            &client
        )
    );
    uuid::Uuid::parse_str(a.as_str()).expect("derivation must yield a parseable UUID");
}

#[test]
fn derived_from_gateway_conversation_is_a_valid_uuid() {
    let gw = GatewayConversationId::from_prefix_hash(0xdead_beef_cafe_f00d);
    let ctx = ContextId::derived_from_gateway_conversation(
        &systemprompt_identifiers::UserId::new("owner-a"),
        &gw,
    );
    assert_eq!(ctx.as_str().len(), 36);
    uuid::Uuid::parse_str(ctx.as_str()).expect("derivation must yield a parseable UUID");
}

#[test]
fn derived_from_gateway_conversation_is_deterministic() {
    let gw = GatewayConversationId::from_prefix_hash(0x1234_5678_9abc_def0);
    let a = ContextId::derived_from_gateway_conversation(
        &systemprompt_identifiers::UserId::new("owner-a"),
        &gw,
    );
    let b = ContextId::derived_from_gateway_conversation(
        &systemprompt_identifiers::UserId::new("owner-a"),
        &gw,
    );
    assert_eq!(a, b);
}

#[test]
fn derived_from_gateway_conversation_diverges_on_input() {
    let a = ContextId::derived_from_gateway_conversation(
        &systemprompt_identifiers::UserId::new("owner-a"),
        &GatewayConversationId::from_prefix_hash(0),
    );
    let b = ContextId::derived_from_gateway_conversation(
        &systemprompt_identifiers::UserId::new("owner-a"),
        &GatewayConversationId::from_prefix_hash(1),
    );
    assert_ne!(a, b);
}

#[test]
fn derived_from_messaging_is_a_valid_uuid() {
    let ctx = ContextId::derived_from_messaging("slack", "T123", "C456");
    assert_eq!(ctx.as_str().len(), 36);
    uuid::Uuid::parse_str(ctx.as_str()).expect("derivation must yield a parseable UUID");
}

#[test]
fn derived_from_messaging_is_deterministic() {
    let a = ContextId::derived_from_messaging("teams", "tenant-1", "conv-1");
    let b = ContextId::derived_from_messaging("teams", "tenant-1", "conv-1");
    assert_eq!(a, b);
}

#[test]
fn derived_from_messaging_diverges_on_platform_org_and_channel() {
    let base = ContextId::derived_from_messaging("slack", "org", "chan");
    assert_ne!(
        base,
        ContextId::derived_from_messaging("teams", "org", "chan")
    );
    assert_ne!(
        base,
        ContextId::derived_from_messaging("slack", "org2", "chan")
    );
    assert_ne!(
        base,
        ContextId::derived_from_messaging("slack", "org", "chan2")
    );
}

#[test]
fn to_db_value_owned_and_ref() {
    let uuid = "550e8400-e29b-41d4-a716-446655440000";
    let id = ContextId::try_new(uuid).unwrap();
    assert!(matches!(id.to_db_value(), DbValue::String(ref s) if s == uuid));
    assert!(matches!((&id).to_db_value(), DbValue::String(ref s) if s == uuid));
}

#[test]
fn derived_from_session_is_pinned_to_its_namespace_forever() {
    let ctx = ContextId::derived_from_session(&SessionId::new("sess-1"));
    assert_eq!(
        ctx.as_str(),
        "0cb9c4c8-6b84-5c1a-b6e6-a148690fa761",
        "a different value re-homes every historical session-derived context"
    );
    assert_eq!(
        ctx,
        ContextId::derived_from_session(&SessionId::new("sess-1"))
    );
    assert_ne!(
        ctx,
        ContextId::derived_from_session(&SessionId::new("sess-2"))
    );
}

#[test]
fn derived_from_cli_probe_is_pinned_and_deterministic() {
    let ctx = ContextId::derived_from_cli_probe(&McpServerId::new("server-a"));
    assert_eq!(ctx.as_str(), "f85364b9-1f5b-527b-935f-22e274e31de7");
    assert_ne!(
        ctx,
        ContextId::derived_from_cli_probe(&McpServerId::new("server-b"))
    );
}

#[test]
fn derived_from_mcp_validation_is_pinned_and_deterministic() {
    let ctx = ContextId::derived_from_mcp_validation(&ServiceName::new("svc-a"));
    assert_eq!(ctx.as_str(), "c16920e8-3662-5e00-b45f-373ff2ee14e3");
    assert_ne!(
        ctx,
        ContextId::derived_from_mcp_validation(&ServiceName::new("svc-b"))
    );
}

#[test]
fn derived_from_task_is_pinned_and_deterministic() {
    let ctx = ContextId::derived_from_task(&TaskId::new("task-1"));
    assert_eq!(ctx.as_str(), "d305f9fe-290a-5ca5-856a-b1f69f08c495");
    assert_ne!(ctx, ContextId::derived_from_task(&TaskId::new("task-2")));
}

#[test]
fn the_legacy_context_is_a_fixed_parseable_uuid() {
    let a = ContextId::legacy_context_row();
    assert_eq!(a.as_str(), "00000000-0000-0000-0000-4c4547414359");
    uuid::Uuid::parse_str(a.as_str()).expect("legacy context must be a valid UUID");
    assert_eq!(a, ContextId::legacy_context_row());
}

#[test]
fn every_derivation_namespace_is_disjoint_for_the_same_key() {
    let key = "same-key";
    let ids = [
        ContextId::derived_from_session(&SessionId::new(key)),
        ContextId::derived_from_cli_probe(&McpServerId::new(key)),
        ContextId::derived_from_mcp_validation(&ServiceName::new(key)),
        ContextId::derived_from_task(&TaskId::new(key)),
    ];
    let unique: HashSet<&str> = ids.iter().map(ContextId::as_str).collect();
    assert_eq!(unique.len(), ids.len());
}

#[test]
fn derived_from_child_session_is_stable_and_distinct() {
    let clock = IdClock::new();
    let parent = ContextId::generate();
    let other_parent = ContextId::generate();
    let child = EngineSessionId::mint(&clock);
    let sibling = EngineSessionId::mint(&clock);
    let derived = ContextId::derived_from_child_session(&parent, &child);
    uuid::Uuid::parse_str(derived.as_str()).expect("a derived child context is a UUID");
    assert_eq!(
        derived,
        ContextId::derived_from_child_session(&parent, &child)
    );
    assert_ne!(
        derived,
        ContextId::derived_from_child_session(&parent, &sibling)
    );
    assert_ne!(
        derived,
        ContextId::derived_from_child_session(&other_parent, &child)
    );
    assert_ne!(derived, parent);
}
