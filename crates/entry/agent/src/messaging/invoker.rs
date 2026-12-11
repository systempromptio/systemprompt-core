//! [`AgentInvokerIssuer`]: the issuer of the conferred agent invocation,
//! which `agent-http` provides sealed under the `agent-invocations` row of
//! `systemprompt_extension::reserved::INSTALL_CONFERRALS`.
//!
//! A member's handle sends one turn to an agent as a named user and returns
//! the reply text, through the same A2A leg the chat-platform dispatcher uses
//! (`A2aLeg`): the user is read by id and must be an active
//! account; the agent must be configured and enabled
//! ([`AgentInvokeError::UnknownAgent`] otherwise); a service-only agent
//! refuses every user, and its OAuth scopes must admit the permissions the
//! user's roles carry ([`Permission::admits`] over
//! [`BaseRoles::permissions_for`]: an agent that requires OAuth and declares
//! no scope admits no one), and the host's sealed authz hook must
//! allow the user the agent (`EntityRef::Agent`, decided through
//! [`LateAuthzHook`], which refuses until the host binds the composed hook).
//! Each refusal is [`AgentInvokeError::Denied`]. The bearer is minted with the
//! user's own permissions for the A2A and MCP audiences, so a turn is never
//! elevated above what the user could do directly, over a session the
//! server issued for that user (held per user while it stays active), which
//! the agent attests like any other bearer's. An agent's HTTP refusal reaches
//! the caller with its status and the start of its body ([`invoke_error`]):
//! 401 and 403 are [`AgentInvokeError::Denied`], any other failure
//! [`AgentInvokeError::Failed`]. The authz decision and the
//! agent request share one trace id, and the authz context names the
//! requesting member (`<member>.agent_invocation`). Every call is bounded by
//! [`AGENT_INVOCATION_TIMEOUT`].
//!
//! A child host confers nothing (`ConferralsWithheld`), and a host that seeds
//! no signing keys, agent dispatch or session issuer cannot mint or send, so
//! the issuer is withheld there and the conferral reads `Withheld`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::json;
use systemprompt_governance::authz::{
    AuthzContext, AuthzDecision, AuthzDecisionHook, AuthzRequest, EntityRef, LateAuthzHook,
};
use systemprompt_identifiers::{Actor, AgentId, ExtensionId, TraceId};
use systemprompt_manifest::services::ServicesView;
use systemprompt_models::a2a::dispatch::AgentDispatchError;
use systemprompt_models::auth::{BaseRoles, Permission};
use systemprompt_traits::{
    AGENT_INVOCATION_TIMEOUT, AgentInvocation, AgentInvokeError, AgentInvoker, AgentReply,
    ConferralIssuer, MemberGrant, SessionIssueError,
};
use systemprompt_users::{User, UserRepository};

use super::a2a::{A2aLeg, A2aTokenIssuer, AgentTurn};
use super::session::UserSessions;
use super::{DispatcherInputs, MessagingError};

/// The sealed issuer of every member's agent invocation handle.
#[derive(Clone)]
pub struct AgentInvokerIssuer {
    core: Arc<InvokerCore>,
}

struct InvokerCore {
    users: Arc<UserRepository>,
    authz: LateAuthzHook,
    leg: A2aLeg,
    services: ServicesView,
}

impl std::fmt::Debug for AgentInvokerIssuer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AgentInvokerIssuer(<redacted>)")
    }
}

impl AgentInvokerIssuer {
    #[must_use]
    pub fn new(inputs: DispatcherInputs, services: ServicesView) -> Self {
        let DispatcherInputs {
            users,
            authz,
            issuer,
            keys,
            sessions,
            dispatch,
        } = inputs;
        Self {
            core: Arc::new(InvokerCore {
                users,
                authz: LateAuthzHook::new(authz),
                leg: A2aLeg {
                    tokens: A2aTokenIssuer { issuer, keys },
                    sessions: UserSessions::new(sessions),
                    dispatch,
                },
                services,
            }),
        }
    }
}

struct AgentGate {
    required: bool,
    service_only: bool,
    scopes: Vec<String>,
}

impl AgentGate {
    fn admits(&self, permissions: &[Permission]) -> bool {
        !self.service_only && Permission::admits(&self.scopes, self.required, permissions)
    }
}

impl InvokerCore {
    fn agent_gate(&self, request: &AgentInvocation) -> Result<AgentGate, AgentInvokeError> {
        let config = self.services.config();
        let agent = config
            .agents
            .get(request.agent.as_str())
            .filter(|agent| agent.enabled)
            .ok_or_else(|| AgentInvokeError::UnknownAgent(request.agent.clone()))?;
        Ok(AgentGate {
            required: agent.oauth.required,
            service_only: agent.oauth.service_only,
            scopes: agent.oauth.scopes.iter().map(ToString::to_string).collect(),
        })
    }

    async fn active_user(&self, request: &AgentInvocation) -> Result<User, AgentInvokeError> {
        self.users
            .find_by_id(&request.user)
            .await
            .map_err(|source| AgentInvokeError::Failed(Box::new(source)))?
            .filter(User::is_active)
            .ok_or_else(|| AgentInvokeError::Denied("the user is not an active account".to_owned()))
    }

    async fn invoke(
        &self,
        member: &ExtensionId,
        request: AgentInvocation,
    ) -> Result<AgentReply, AgentInvokeError> {
        let gate = self.agent_gate(&request)?;
        let user = self.active_user(&request).await?;
        if !gate.admits(&BaseRoles::permissions_for(&user.roles)) {
            return Err(AgentInvokeError::Denied(format!(
                "the agent {} requires scopes the user does not hold",
                request.agent
            )));
        }
        let trace_id = TraceId::generate();
        let authz = AuthzRequest {
            entity: EntityRef::Agent(AgentId::new(request.agent.as_str())),
            user_id: user.id.clone(),
            actor: Some(Actor::user(user.id.clone())),
            client_id: None,
            access_scope: None,
            roles: user.roles.clone(),
            attributes: std::collections::BTreeMap::new(),
            trace_id: trace_id.clone(),
            session_id: None,
            context: AuthzContext::extension(
                format!("{}.agent_invocation", member.as_str()),
                json!({ "agent": request.agent.as_str() }),
            ),
            context_id: Some(request.context.clone()),
            task_id: None,
            act_chain: Vec::new(),
        };
        if let AuthzDecision::Deny { reason, policy } = self.authz.evaluate(authz).await {
            return Err(AgentInvokeError::Denied(format!("{policy}: {reason}")));
        }
        let text = self
            .leg
            .send(AgentTurn {
                user: &user,
                agent: &request.agent,
                context_id: &request.context,
                text: &request.text,
                trace_id,
            })
            .await
            .map_err(invoke_error)?;
        Ok(AgentReply { text })
    }
}

#[must_use]
pub fn invoke_error(error: MessagingError) -> AgentInvokeError {
    match error {
        MessagingError::DispatchUnbound
        | MessagingError::Session(SessionIssueError::Unavailable) => AgentInvokeError::Unavailable,
        MessagingError::Dispatch(AgentDispatchError::Refused {
            status: status @ (401 | 403),
            excerpt,
        }) => AgentInvokeError::Denied(format!(
            "the agent refused the request: HTTP {status}: {excerpt}"
        )),
        other => AgentInvokeError::Failed(Box::new(other)),
    }
}

fn cause_chain(error: &AgentInvokeError) -> String {
    let mut chain = error.to_string();
    let mut cause = std::error::Error::source(error);
    while let Some(source) = cause {
        chain.push_str(": ");
        chain.push_str(&source.to_string());
        cause = source.source();
    }
    chain
}

impl ConferralIssuer<dyn AgentInvoker> for AgentInvokerIssuer {
    fn issue(&self, grant: &MemberGrant) -> Arc<dyn AgentInvoker> {
        Arc::new(MemberAgentInvoker {
            core: Arc::clone(&self.core),
            member: grant.member.clone(),
        })
    }
}

struct MemberAgentInvoker {
    core: Arc<InvokerCore>,
    member: ExtensionId,
}

impl std::fmt::Debug for MemberAgentInvoker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemberAgentInvoker")
            .field("member", &self.member)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl AgentInvoker for MemberAgentInvoker {
    async fn invoke(&self, request: AgentInvocation) -> Result<AgentReply, AgentInvokeError> {
        let agent = request.agent.clone();
        let user = request.user.clone();
        let outcome = tokio::time::timeout(
            AGENT_INVOCATION_TIMEOUT,
            Box::pin(self.core.invoke(&self.member, request)),
        )
        .await
        .unwrap_or(Err(AgentInvokeError::Timeout(AGENT_INVOCATION_TIMEOUT)));
        if let Err(error) = &outcome {
            tracing::warn!(
                member = %self.member.as_str(),
                agent = %agent,
                user = %user,
                error = %cause_chain(error),
                "agent invocation refused or failed"
            );
        }
        outcome
    }
}
