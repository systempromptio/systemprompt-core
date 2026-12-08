//! Execution-context identifier — UUID v4 only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::engine::SessionId as EngineSessionId;
use crate::error::IdValidationError;
use crate::{
    ClientSessionId, GatewayConversationId, McpServerId, ServiceName, SessionId, TaskId, UserId,
};

crate::define_id!(ContextId, validated, schema, validate_uuid_v4);

fn validate_uuid_v4(s: &str) -> Result<(), IdValidationError> {
    uuid::Uuid::parse_str(s).map_err(|e| IdValidationError::uuid("ContextId", e))?;
    Ok(())
}

const GATEWAY_CONVERSATION_NAMESPACE: uuid::Uuid =
    uuid::Uuid::from_u128(0x993f_3f2c_f4d9_463b_853a_d3f0_3e19_0898);

const MESSAGING_NAMESPACE: uuid::Uuid =
    uuid::Uuid::from_u128(0x6b1d_2a7e_9c84_4f31_b5e0_71a2_4d8c_3f06);

const SESSION_NAMESPACE: uuid::Uuid =
    uuid::Uuid::from_u128(0x4c1e_8b02_7a63_4d51_9f2c_0e58_a7d4_31bb);

const OWNED_SESSION_NAMESPACE: uuid::Uuid =
    uuid::Uuid::from_u128(0x7e3a_c519_06d4_4b8f_a2c7_19f5_d0b8_6e42);

const CLI_PROBE_NAMESPACE: uuid::Uuid =
    uuid::Uuid::from_u128(0x2d84_9f60_1c3b_4a72_8e15_b7d0_63f9_a541);

const MCP_VALIDATION_NAMESPACE: uuid::Uuid =
    uuid::Uuid::from_u128(0x91b6_04ce_7d2f_4380_b8a9_5e16_c74d_2f08);

const TASK_NAMESPACE: uuid::Uuid = uuid::Uuid::from_u128(0x5ae0_37b9_8f14_4c26_9d7b_e842_06c1_fd35);

const CHILD_SESSION_NAMESPACE: uuid::Uuid =
    uuid::Uuid::from_u128(0x0c7f_52a1_e6b4_4d93_a815_3f2e_9b60_d47c);

const LEGACY_CONTEXT_UUID: &str = "00000000-0000-0000-0000-4c4547414359";

impl ContextId {
    pub fn generate() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }

    #[must_use]
    pub fn from_uuid(uuid: uuid::Uuid) -> Self {
        Self(uuid.to_string())
    }

    #[must_use]
    pub fn derived_from_gateway_conversation(user_id: &UserId, gw: &GatewayConversationId) -> Self {
        let owner =
            uuid::Uuid::new_v5(&GATEWAY_CONVERSATION_NAMESPACE, user_id.as_str().as_bytes());
        Self(uuid::Uuid::new_v5(&owner, gw.as_str().as_bytes()).to_string())
    }

    #[must_use]
    pub fn derived_from_messaging(platform: &str, org: &str, channel: &str) -> Self {
        let key = format!("{platform}:{org}:{channel}");
        Self(uuid::Uuid::new_v5(&MESSAGING_NAMESPACE, key.as_bytes()).to_string())
    }

    #[must_use]
    pub fn derived_from_session(session_id: &SessionId) -> Self {
        Self(uuid::Uuid::new_v5(&SESSION_NAMESPACE, session_id.as_str().as_bytes()).to_string())
    }

    // Why: a session id the client chose is not unique across users, so the
    // owner is part of the key; two users naming the same session must not
    // derive one context row that only the first of them can bind.
    #[must_use]
    pub fn derived_from_owned_session(user_id: &UserId, session: &str) -> Self {
        let owner = uuid::Uuid::new_v5(&OWNED_SESSION_NAMESPACE, user_id.as_str().as_bytes());
        Self(uuid::Uuid::new_v5(&owner, session.as_bytes()).to_string())
    }

    // Why: equal to `derived_from_owned_session` over the bare UUID, so a
    // gateway request and the hook events of one Claude Code run resolve to
    // the same context row when the hook side derives the same way.
    #[must_use]
    pub fn derived_from_client_session(user_id: &UserId, session: &ClientSessionId) -> Self {
        Self::derived_from_owned_session(user_id, session.as_str())
    }

    #[must_use]
    pub fn derived_from_cli_probe(server_name: &McpServerId) -> Self {
        Self(uuid::Uuid::new_v5(&CLI_PROBE_NAMESPACE, server_name.as_str().as_bytes()).to_string())
    }

    #[must_use]
    pub fn derived_from_mcp_validation(service_name: &ServiceName) -> Self {
        let name = service_name.as_str().as_bytes();
        Self(uuid::Uuid::new_v5(&MCP_VALIDATION_NAMESPACE, name).to_string())
    }

    #[must_use]
    pub fn derived_from_task(task_id: &TaskId) -> Self {
        Self(uuid::Uuid::new_v5(&TASK_NAMESPACE, task_id.as_str().as_bytes()).to_string())
    }

    // Why: an engine session id is unique only inside the run that made it,
    // so the parent context is part of the key; one sub-task run twice under
    // the same parent resolves to the same child context row.
    #[must_use]
    pub fn derived_from_child_session(parent: &Self, child: &EngineSessionId) -> Self {
        let owner = uuid::Uuid::new_v5(&CHILD_SESSION_NAMESPACE, parent.as_str().as_bytes());
        Self(uuid::Uuid::new_v5(&owner, child.as_str().as_bytes()).to_string())
    }

    // Why: migrations 012 (security) and 014 (ai) backfilled NULL
    // `context_id` columns with this fixed UUID, and `user_contexts` carries
    // the matching row so those FKs resolve. It names that one row; it is
    // not a fallback for an absent or unparseable context id.
    #[must_use]
    pub fn legacy_context_row() -> Self {
        Self(LEGACY_CONTEXT_UUID.to_owned())
    }
}
