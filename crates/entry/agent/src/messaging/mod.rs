//! The agent capability's dispatch leg for chat-platform inbound messages.
//!
//! [`A2aMessagingDispatcher`] implements the shared
//! [`MessagingDispatcher`] seam: federated identity, the authorization hook,
//! the deterministic conversation context, a server-issued session and per-user
//! A2A token minting over it, the
//! blocking `SendMessage` through the agent dispatch, and reply extraction.
//! The platform surfaces (the Slack and Teams entry crates) never name this
//! module. The same A2A leg answers the `agent-invocations` conferral
//! ([`invoker`]), which lets an install member send a turn to an agent as a
//! named user of this instance.
//!
//! The `agent-http` member builds it in its provide fn and provides it
//! **sealed** (`Arc<dyn MessagingDispatcher>`): it mints a token for the user
//! it resolves and sends as them. It reads, there, the host's sealed authz
//! hook cell (decided through [`LateAuthzHook`], which refuses every request
//! until the host binds the composed hook), the signing keys and issuer it
//! mints with (`A2aTokenIssuer`), the oauth member's sealed session issuer
//! the agent attests each bearer's session against (`UserSessions`), the
//! sealed agent dispatch cell, and a user repository it builds over the
//! database. The kernel binds the sealed
//! messaging cell to it while the server builds its routes; with `agent-http`
//! not admitted the cell stays unbound and every dispatch is refused with
//! `MessagingDispatchError::Unavailable`.
//!
//! The pipeline is synchronous and spawned: the platform route acks within
//! its timeout, then a spawned task runs this blocking dispatch and posts the
//! reply. A stable [`ContextId`](systemprompt_identifiers::ContextId), derived
//! from the conversation, ties multi-turn history together.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod a2a;
pub mod identity;
pub mod invoker;
pub mod session;

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::json;
use systemprompt_governance::authz::{
    AuthzContext, AuthzDecision, AuthzDecisionHook, AuthzHookCell, AuthzRequest, EntityRef,
    LateAuthzHook,
};
use systemprompt_identifiers::{Actor, TraceId};
use systemprompt_models::a2a::dispatch::{AgentDispatchCell, AgentDispatchError};
use systemprompt_oauth::OauthError;
use systemprompt_security::keys::SigningKeys;
use systemprompt_traits::{
    DispatchOutcome, DynSessionIssuer, MessagingConversation, MessagingDispatchError,
    MessagingDispatcher, MessagingInbound, SessionIssueError,
};
use systemprompt_users::{UserError, UserRepository};

use a2a::{A2aLeg, A2aTokenIssuer, AgentTurn};
use identity::resolve_or_link_user;
use session::UserSessions;

/// Failures along the dispatch pipeline. This is an internal system surface;
/// messages are deliberately descriptive for operator debugging.
#[derive(Debug, thiserror::Error)]
pub enum MessagingError {
    #[error("identity resolution failed")]
    Identity(#[source] UserError),
    #[error("token minting failed")]
    Token(#[source] OauthError),
    #[error("no session could be issued for the user")]
    Session(#[source] SessionIssueError),
    #[error("could not encode the agent request")]
    Encode(#[source] serde_json::Error),
    #[error("agent dispatch failed")]
    Dispatch(#[source] AgentDispatchError),
    #[error("the agent dispatch is not bound")]
    DispatchUnbound,
    #[error("agent returned JSON-RPC error {code}: {message}")]
    AgentRejected { code: i32, message: String },
    #[error("malformed agent response: {excerpt}")]
    Response {
        excerpt: String,
        #[source]
        source: serde_json::Error,
    },
}

/// The collaborators [`A2aMessagingDispatcher`] is built from, each read by
/// the `agent-http` provide fn.
pub struct DispatcherInputs {
    pub users: Arc<UserRepository>,
    pub authz: AuthzHookCell,
    pub issuer: String,
    pub keys: SigningKeys,
    pub sessions: DynSessionIssuer,
    pub dispatch: AgentDispatchCell,
}

impl std::fmt::Debug for DispatcherInputs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DispatcherInputs").finish_non_exhaustive()
    }
}

/// The [`MessagingDispatcher`] the `agent-http` member provides sealed.
pub struct A2aMessagingDispatcher {
    users: Arc<UserRepository>,
    authz: LateAuthzHook,
    leg: A2aLeg,
}

impl std::fmt::Debug for A2aMessagingDispatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("A2aMessagingDispatcher")
            .finish_non_exhaustive()
    }
}

impl A2aMessagingDispatcher {
    #[must_use]
    pub fn new(inputs: DispatcherInputs) -> Self {
        let DispatcherInputs {
            users,
            authz,
            issuer,
            keys,
            sessions,
            dispatch,
        } = inputs;
        Self {
            users,
            authz: LateAuthzHook::new(authz),
            leg: A2aLeg {
                tokens: A2aTokenIssuer { issuer, keys },
                sessions: UserSessions::new(sessions),
                dispatch,
            },
        }
    }

    pub async fn run(&self, inbound: MessagingInbound) -> Result<DispatchOutcome, MessagingError> {
        let user = match resolve_or_link_user(
            &self.users,
            &inbound.issuer,
            inbound.conversation.sender_wire_id(),
            &inbound.sender.claims(),
            &inbound.link,
        )
        .await
        {
            Ok(user) => user,
            Err(MessagingError::Identity(UserError::FederatedRefused(refusal))) => {
                tracing::warn!(issuer = %inbound.issuer, %refusal, "messaging sender refused");
                return Ok(DispatchOutcome::Denied(refusal.to_string()));
            },
            Err(err) => return Err(err),
        };
        let context_id = inbound.conversation.context_id();
        let trace_id = TraceId::generate();

        let authz = AuthzRequest {
            entity: authz_entity(&inbound.conversation),
            user_id: user.id.clone(),
            actor: Some(Actor::user(user.id.clone())),
            client_id: None,
            access_scope: None,
            roles: user.roles.clone(),
            attributes: std::collections::BTreeMap::new(),
            trace_id: trace_id.clone(),
            session_id: None,
            context: AuthzContext::extension(
                format!("{}.message", inbound.conversation.platform()),
                json!({ "channel": inbound.conversation.channel_key() }),
            ),
            context_id: Some(context_id.clone()),
            task_id: None,
            act_chain: Vec::new(),
        };
        if let AuthzDecision::Deny { reason, policy } = self.authz.evaluate(authz).await {
            return Ok(DispatchOutcome::Denied(format!("{policy}: {reason}")));
        }

        let reply = self
            .leg
            .send(AgentTurn {
                user: &user,
                agent: &inbound.agent_name,
                context_id: &context_id,
                text: &inbound.text,
                trace_id,
            })
            .await?;
        Ok(DispatchOutcome::Replied(reply))
    }
}

#[async_trait]
impl MessagingDispatcher for A2aMessagingDispatcher {
    async fn dispatch(
        &self,
        inbound: MessagingInbound,
    ) -> Result<DispatchOutcome, MessagingDispatchError> {
        Box::pin(self.run(inbound))
            .await
            .map_err(MessagingDispatchError::failed)
    }
}

/// The dispatcher `agent-http` provides on a host that seeds no signing keys,
/// agent dispatch or session issuer (a child host): every dispatch is refused.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoMessagingDispatch;

#[async_trait]
impl MessagingDispatcher for NoMessagingDispatch {
    async fn dispatch(
        &self,
        _inbound: MessagingInbound,
    ) -> Result<DispatchOutcome, MessagingDispatchError> {
        Err(MessagingDispatchError::Unavailable)
    }
}

fn authz_entity(conversation: &MessagingConversation) -> EntityRef {
    match conversation {
        MessagingConversation::Slack { workspace_id, .. } => {
            EntityRef::SlackWorkspace(workspace_id.clone())
        },
        MessagingConversation::Teams { tenant_id, .. } => EntityRef::TeamsTenant(tenant_id.clone()),
    }
}
