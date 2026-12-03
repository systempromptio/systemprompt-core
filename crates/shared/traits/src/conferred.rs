//! The capabilities the kernel confers on a member in place of a sealed seed.
//!
//! They are an encrypt/decrypt handle over the deployment's master key
//! ([`MemberCipher`]), a share-token signer ([`ShareTokenSigner`]), a
//! Git source sync handle ([`GitSourceSync`]) and a verify-only check of
//! core's credential-broker calls ([`BrokerCallVerifier`]), the per-caller
//! model admission the gateway member answers ([`AdmittedModels`]) and an
//! agent turn sent as a named user ([`AgentInvoker`]), which the agent member
//! answers; the scoped token minter is beside the token authority in
//! `systemprompt_models::auth`.
//!
//! Core holds one [`ConferralIssuer`] per capability, sealed. A member never
//! reads an issuer: it reads its own handle through `Resolved`, which the
//! issuer builds for that member's [`MemberGrant`] alone. Every handle is
//! bound to the member it was issued for: the cipher and the share-token
//! signer derive their key from the member id under a label of their own, so
//! one member's handle cannot open another member's ciphertext or verify its
//! tokens, and no handle exports, or names, the key it was derived from.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_identifiers::{
    AgentName, ContextId, ExtensionId, JwtToken, ManagedReconciliationId, ManagedResourceId,
    ManagedSourceId, ModelId, ResourceRevisionId, SourceSnapshotId, UserId, WithdrawalProposalId,
};

use crate::BoxedSource;

/// One audience a member declared it mints tokens for, and the scopes it
/// may put in them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenAudienceGrant {
    pub audience: String,
    pub scopes: Vec<String>,
}

/// What an issuer builds a member's handle from: the member and what it
/// declared at contribution, after admission accepted it.
#[derive(Debug, Clone)]
pub struct MemberGrant {
    pub member: ExtensionId,
    pub token_audiences: Arc<[TokenAudienceGrant]>,
}

/// Builds one member's handle of the capability `C`; held sealed by core.
pub trait ConferralIssuer<C: ?Sized>: Send + Sync + std::fmt::Debug {
    fn issue(&self, grant: &MemberGrant) -> Arc<C>;
}

pub type DynConferralIssuer<C> = Arc<dyn ConferralIssuer<C>>;

#[derive(Debug, Clone, Copy, thiserror::Error)]
pub enum MemberCipherError {
    #[error("the sealed value is malformed")]
    Malformed,
    #[error("the sealed value did not authenticate under this member's key")]
    NotAuthentic,
}

pub const MEMBER_CIPHER_ENVELOPE: &str = "spmc1.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BrokerCallRefused {
    #[error("the request carries no credential-broker header")]
    Absent,
    #[error("the credential-broker header does not match")]
    Mismatch,
}

/// Verifies that a request to a member's connector token route comes from
/// core's credential broker.
///
/// The handle answers only whether the presented header matches; it holds
/// no secret (a keyed digest of it) and has no accessor, so a member can
/// verify core's broker calls without being able to make one.
pub trait BrokerCallVerifier: Send + Sync + std::fmt::Debug {
    fn verify(&self, headers: &http::HeaderMap) -> Result<(), BrokerCallRefused>;
}

/// Which models the instance's rules admit for the caller a bearer proves.
///
/// The gateway member answers it: it verifies the bearer itself, runs the
/// instance's authz hook and provider-key presence check inside core, and
/// returns only the admitted model ids, a subset of `candidates` (or of the
/// catalog's advertised models when `candidates` is `None`). The handle holds
/// no hook, secret name or principal a member could reuse. Held as
/// `Arc<dyn AdmittedModels>`, hence `#[async_trait]`.
#[async_trait]
pub trait AdmittedModels: Send + Sync + std::fmt::Debug {
    async fn admitted(
        &self,
        bearer: &JwtToken,
        candidates: Option<&[ModelId]>,
    ) -> Result<Vec<ModelId>, AdmittedModelsError>;
}

#[derive(Debug, thiserror::Error)]
pub enum AdmittedModelsError {
    #[error("the bearer does not prove a caller")]
    Unauthenticated(#[source] BoxedSource),
    #[error("the gateway is disabled on this instance")]
    GatewayDisabled,
}

/// The longest an [`AgentInvoker`] waits for an agent's reply before it
/// answers [`AgentInvokeError::Timeout`].
pub const AGENT_INVOCATION_TIMEOUT: Duration = Duration::from_secs(120);

/// One agent turn a member asks for: `text` sent to `agent` as `user`, in
/// the conversation context `context`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentInvocation {
    pub user: UserId,
    pub agent: AgentName,
    pub context: ContextId,
    pub text: String,
}

/// The agent's reply: the text parts of its final message, joined by
/// newlines; empty when the agent answered with no text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentReply {
    pub text: String,
}

#[derive(Debug, thiserror::Error)]
pub enum AgentInvokeError {
    #[error("the user may not use this agent: {0}")]
    Denied(String),
    #[error("no enabled agent is named {0}")]
    UnknownAgent(AgentName),
    #[error("agent invocation is not available on this host")]
    Unavailable,
    #[error("the agent did not answer within {0:?}")]
    Timeout(Duration),
    #[error("the agent invocation failed")]
    Failed(#[source] BoxedSource),
}

/// Sends one turn to an agent as a named user and returns its reply.
///
/// The agent member answers it the way it answers a chat-platform message:
/// the user is looked up and must be an active account, the agent must be
/// enabled and its OAuth scopes must admit the user, the instance's authz
/// hook decides the agent for that user (a refusal is
/// [`AgentInvokeError::Denied`]), and a bearer is minted with the user's own
/// permissions for the A2A and MCP audiences only, never elevated. The turn
/// carries one trace id from the authz decision to the agent call, and every
/// call is bounded by [`AGENT_INVOCATION_TIMEOUT`]. The handle holds no
/// signing key, hook or dispatch a member could reuse. Held as
/// `Arc<dyn AgentInvoker>`, hence `#[async_trait]`.
#[async_trait]
pub trait AgentInvoker: Send + Sync + std::fmt::Debug {
    async fn invoke(&self, request: AgentInvocation) -> Result<AgentReply, AgentInvokeError>;
}

/// Authenticated encryption under a key derived for one member.
///
/// A sealed value is the envelope [`MEMBER_CIPHER_ENVELOPE`] followed by the
/// hex nonce and ciphertext, so a reader tells it apart from ciphertext sealed
/// any other way without trying a key.
pub trait MemberCipher: Send + Sync + std::fmt::Debug {
    fn seal(&self, plaintext: &[u8]) -> Result<String, MemberCipherError>;

    fn open(&self, sealed: &str) -> Result<Vec<u8>, MemberCipherError>;
}

pub const SHARE_TOKEN_MAX_TTL: Duration = Duration::from_hours(365 * 24);

#[derive(Debug, Clone, Copy, thiserror::Error)]
pub enum ShareTokenError {
    #[error("a share-token purpose is 1 to 64 characters of [a-z0-9._-]")]
    Purpose,
    #[error("a share token lives between one second and 365 days")]
    Lifetime,
    #[error("the share token is malformed")]
    Malformed,
    #[error("the share token did not verify under this member's key for this purpose")]
    NotAuthentic,
    #[error("the share token has expired")]
    Expired,
}

/// Signs and verifies one member's own share tokens, each bound to a
/// purpose and an expiry.
pub trait ShareTokenSigner: Send + Sync + std::fmt::Debug {
    fn sign(&self, purpose: &str, payload: &[u8], ttl: Duration)
    -> Result<String, ShareTokenError>;

    fn verify(&self, purpose: &str, token: &str) -> Result<Vec<u8>, ShareTokenError>;
}

/// One Git source sync a member asks for.
#[derive(Debug, Clone)]
pub struct GitSourceSyncRequest {
    pub source_id: ManagedSourceId,
    pub resource_id: ManagedResourceId,
    pub upstream_root: String,
    pub upstream_base_revision_id: Option<ResourceRevisionId>,
}

/// What a sync recorded. An incoming revision that conflicted with local
/// edits names the reconciliation it opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitSourceSynced {
    Incoming {
        snapshot_id: SourceSnapshotId,
        revision_id: ResourceRevisionId,
        commit: String,
        reconciliation_id: Option<ManagedReconciliationId>,
    },
    WithdrawalProposed {
        snapshot_id: SourceSnapshotId,
        proposal_id: WithdrawalProposalId,
        commit: String,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum GitSourceSyncError {
    #[error("the source is not a registered Git source of this owner")]
    NotGitSource,
    #[error("the source's stored credential is not available")]
    CredentialUnavailable,
    #[error("the sync could not be audited, so it did not run")]
    Audit(#[source] BoxedSource),
    #[error("the Git source sync failed")]
    Failed(#[source] BoxedSource),
}

/// Syncs a Git source the system admin registered.
///
/// The owner is the one installs attribute managed inventory to; the
/// credential core holds is never returned, and every sync is audited first.
/// `#[async_trait]` keeps the trait `dyn`-compatible for its issuer.
#[async_trait]
pub trait GitSourceSync: Send + Sync + std::fmt::Debug {
    async fn sync(
        &self,
        request: &GitSourceSyncRequest,
    ) -> Result<GitSourceSynced, GitSourceSyncError>;
}
