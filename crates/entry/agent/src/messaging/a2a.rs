//! The A2A backend leg of the messaging pipeline.
//!
//! Mints a per-user bearer (`A2aTokenIssuer`) over a session the server
//! issued for that user (`UserSessions`), builds the blocking
//! `SendMessage` request the proxy forwards to the agent service, sends it
//! through the kernel's sealed agent dispatch (the API's agent proxy), and
//! extracts the agent's reply text. `A2aLeg` is that whole leg for one
//! resolved user; the chat-platform dispatcher and the conferred agent
//! invoker ([`super::invoker`]) both send through it.
//!
//! This is the only part of dispatch that speaks the A2A wire protocol; the
//! orchestration in [`super`] stays platform- and protocol-agnostic.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_agent::models::a2a::jsonrpc::{JsonRpcResponse, RequestId};
use systemprompt_agent::models::a2a::{
    A2aJsonRpcRequest, Message, MessageRole, Part, SendMessageConfiguration, SendMessageParams,
    SendMessageResult,
};
use systemprompt_identifiers::{
    Actor, AgentName, ContextId, JwtToken, MessageId, SessionId, TraceId,
};
use systemprompt_models::RequestContext;
use systemprompt_models::a2a::dispatch::{AgentDispatch, AgentDispatchCell, body_excerpt};
use systemprompt_models::a2a::methods;
use systemprompt_models::auth::{AuthenticatedUser, BaseRoles, JwtAudience, Permission};
use systemprompt_oauth::services::{JwtConfig, JwtSigningParams, generate_jwt};
use systemprompt_security::keys::SigningKeys;
use systemprompt_users::User;

use super::MessagingError;
use super::session::UserSessions;

pub fn authenticated_user(user: &User) -> AuthenticatedUser {
    AuthenticatedUser {
        id: user.id.clone(),
        username: user.name.clone(),
        email: user.email.clone(),
        permissions: vec![Permission::A2a, BaseRoles::permission_for(&user.roles)],
        roles: user.roles.clone(),
        attributes: std::collections::BTreeMap::new(),
        account_kind: user.account_kind,
    }
}

pub struct A2aTokenIssuer {
    pub issuer: String,
    pub keys: SigningKeys,
}

impl std::fmt::Debug for A2aTokenIssuer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("A2aTokenIssuer")
            .field("issuer", &self.issuer)
            .finish_non_exhaustive()
    }
}

impl A2aTokenIssuer {
    pub fn mint(
        &self,
        authed: &AuthenticatedUser,
        session_id: &SessionId,
    ) -> Result<String, MessagingError> {
        let config = JwtConfig {
            permissions: authed.permissions.clone(),
            audience: vec![JwtAudience::A2a, JwtAudience::Mcp],
            expires_in: chrono::Duration::hours(1),
            resource: None,
            plugin_id: None,
            client_id: None,
            purpose: None,
            interaction: None,
            browser_session: false,
            ui_session: false,
            auth_time: None,
        };
        let signing = JwtSigningParams {
            issuer: &self.issuer,
            keys: &self.keys,
        };
        generate_jwt(
            authed,
            config,
            systemprompt_identifiers::AccessTokenId::generate(),
            session_id,
            &signing,
        )
        .map_err(MessagingError::Token)
    }
}

#[derive(Debug)]
pub struct AgentTurn<'a> {
    pub user: &'a User,
    pub agent: &'a AgentName,
    pub context_id: &'a ContextId,
    pub text: &'a str,
    pub trace_id: TraceId,
}

/// The A2A leg for one resolved user: a server-issued session, a bearer
/// minted over it, and the blocking `SendMessage` through the agent dispatch.
pub struct A2aLeg {
    pub tokens: A2aTokenIssuer,
    pub sessions: UserSessions,
    pub dispatch: AgentDispatchCell,
}

impl std::fmt::Debug for A2aLeg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("A2aLeg").finish_non_exhaustive()
    }
}

impl A2aLeg {
    pub async fn send(&self, turn: AgentTurn<'_>) -> Result<String, MessagingError> {
        let dispatch = self
            .dispatch
            .get()
            .cloned()
            .ok_or(MessagingError::DispatchUnbound)?;
        let authed = authenticated_user(turn.user);
        let session_id = self.sessions.session_for(&authed.id).await?;
        let token = self.tokens.mint(&authed, &session_id)?;
        let request = build_a2a_request(&RequestParts {
            text: turn.text,
            agent: turn.agent,
            authed: &authed,
            session_id: &session_id,
            token: &token,
            context_id: turn.context_id,
            trace_id: turn.trace_id,
        })?;
        run_agent(dispatch.as_ref(), turn.agent, request).await
    }
}

struct RequestParts<'a> {
    text: &'a str,
    agent: &'a AgentName,
    authed: &'a AuthenticatedUser,
    session_id: &'a SessionId,
    token: &'a str,
    context_id: &'a ContextId,
    trace_id: TraceId,
}

fn build_a2a_request(
    parts: &RequestParts<'_>,
) -> Result<(Vec<u8>, RequestContext), MessagingError> {
    let message = Message {
        role: MessageRole::User,
        parts: vec![Part::text(parts.text.to_owned())],
        message_id: MessageId::generate(),
        task_id: None,
        context_id: parts.context_id.clone(),
        metadata: None,
        extensions: None,
        reference_task_ids: None,
    };
    let params = SendMessageParams {
        tenant: None,
        message,
        configuration: Some(SendMessageConfiguration {
            accepted_output_modes: None,
            history_length: None,
            return_immediately: false,
        }),
        metadata: None,
    };
    let rpc = A2aJsonRpcRequest {
        jsonrpc: "2.0".to_owned(),
        method: methods::SEND_MESSAGE.to_owned(),
        params: serde_json::to_value(&params).map_err(MessagingError::Encode)?,
        id: RequestId::String(uuid::Uuid::new_v4().to_string()),
    };
    let body = serde_json::to_vec(&rpc).map_err(MessagingError::Encode)?;

    let req_context = RequestContext::new(
        parts.session_id.clone(),
        parts.trace_id.clone(),
        parts.context_id.clone(),
        parts.agent.clone(),
        Actor::user(parts.authed.id.clone()),
    )
    .with_user(parts.authed.clone())
    .with_auth_token(JwtToken::new(parts.token));
    Ok((body, req_context))
}

async fn run_agent(
    dispatch: &dyn AgentDispatch,
    agent: &AgentName,
    request: (Vec<u8>, RequestContext),
) -> Result<String, MessagingError> {
    let (body, context) = request;
    let bytes = dispatch
        .send(agent, body, context)
        .await
        .map_err(MessagingError::Dispatch)?;
    let parsed: JsonRpcResponse<SendMessageResult> =
        serde_json::from_slice(&bytes).map_err(|source| MessagingError::Response {
            excerpt: body_excerpt(&bytes),
            source,
        })?;

    if let Some(err) = parsed.error {
        return Err(MessagingError::AgentRejected {
            code: err.code,
            message: err.message,
        });
    }
    Ok(reply_text(parsed.result.as_ref()))
}

pub fn reply_text(result: Option<&SendMessageResult>) -> String {
    let message = match result {
        Some(SendMessageResult::Task(task)) => task.status.message.as_ref(),
        Some(SendMessageResult::Message(message)) => Some(&**message),
        None => None,
    };
    let Some(message) = message else {
        return String::new();
    };
    message
        .parts
        .iter()
        .filter_map(Part::as_text)
        .collect::<Vec<_>>()
        .join("\n")
}
