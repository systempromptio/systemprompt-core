//! Read-side values of one recall.
//!
//! The recall context, scored facts, the injection plan, the audit of
//! what was injected or withheld and the reranker's record
//! ([`RecallRerank`]). The query a recall carries is [`RecallQuery`]
//! (`recall_query`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{BrainFactId, BrainRecallId, UserId, WorkflowId};

use super::fact::BrainFact;
use super::scope::ScopeLevel;
use crate::auth::RequestActor;
use crate::origin::ClientKind;

pub use super::recall_query::{FollowUp, RecallQuery};

/// A retrieval tier, fused by reciprocal rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetrievalTier {
    Pinned,
    Subject,
    Linked,
    Context,
    FullText,
    Extension,
}

/// Why a candidate fact did not reach the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WithheldReason {
    Scope,
    Source,
    AgentCapped,
    Stale,
    ReviewDue,
    Disputed,
    Quota,
    MaxFacts,
    Budget,
    LowScore,
    ContextCap,
    UnknownName,
    NoSignal,
    Unavailable,
    Muted,
}

impl WithheldReason {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scope => "scope",
            Self::Source => "source",
            Self::AgentCapped => "agent_capped",
            Self::Stale => "stale",
            Self::ReviewDue => "review_due",
            Self::Disputed => "disputed",
            Self::Quota => "quota",
            Self::MaxFacts => "max_facts",
            Self::Budget => "budget",
            Self::LowScore => "low_score",
            Self::ContextCap => "context_cap",
            Self::UnknownName => "unknown_name",
            Self::NoSignal => "no_signal",
            Self::Unavailable => "unavailable",
            Self::Muted => "muted",
        }
    }
}

/// Who is asking, from where, at what time.
///
/// `now` is computed once per recall and is the only clock the tiers,
/// the lifecycle check and the importance score read. `as_of` is the
/// instant the facts are read at: `now` unless the request asked for an
/// earlier view, in which case every tier admits only facts observed by
/// then and valid then. `held_keys` are the working-set scope keys the
/// principal holds (`org`, `user:<id>`, `project:<key>` and every
/// audience subject a resolver enumerated), built once per recall.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecallCtx {
    pub user_id: UserId,
    pub actor: RequestActor,
    pub client: ClientKind,
    pub project: Option<String>,
    pub workflow: Option<WorkflowId>,
    pub scopes: Vec<ScopeLevel>,
    pub now: DateTime<Utc>,
    pub as_of: DateTime<Utc>,
    #[serde(default)]
    pub held_keys: Vec<String>,
}

impl RecallCtx {
    #[must_use]
    pub fn new(user_id: UserId, actor: RequestActor, now: DateTime<Utc>) -> Self {
        Self {
            user_id,
            actor,
            client: ClientKind::Other,
            project: None,
            workflow: None,
            scopes: ScopeLevel::ALL.to_vec(),
            now,
            as_of: now,
            held_keys: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_as_of(mut self, as_of: DateTime<Utc>) -> Self {
        self.as_of = as_of.min(self.now);
        self
    }

    #[must_use]
    pub fn with_held_keys(mut self, keys: Vec<String>) -> Self {
        self.held_keys = keys;
        self
    }

    #[must_use]
    pub fn with_client(mut self, client: ClientKind) -> Self {
        self.client = client;
        self
    }

    #[must_use]
    pub fn with_project(mut self, project: impl Into<String>) -> Self {
        self.project = Some(project.into());
        self
    }

    #[must_use]
    pub fn with_workflow(mut self, workflow: WorkflowId) -> Self {
        self.workflow = Some(workflow);
        self
    }

    #[must_use]
    pub fn with_scopes(mut self, scopes: Vec<ScopeLevel>) -> Self {
        self.scopes = scopes;
        self
    }
}

/// A fact's rank in one tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierRank {
    pub tier: RetrievalTier,
    pub rank: u32,
}

/// A retrieved fact with its fused score and the ranks behind it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoredFact {
    pub fact: BrainFact,
    pub score: f64,
    pub ranks: Vec<TierRank>,
}

/// A fact that was not injected, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WithheldFact {
    pub id: BrainFactId,
    pub reason: WithheldReason,
}

/// The facts chosen for one request within its token budget.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InjectionPlan {
    pub facts: Vec<ScoredFact>,
    pub withheld: Vec<WithheldFact>,
    pub tokens: u32,
}

/// A fact at the revision that was injected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FactRef {
    pub id: BrainFactId,
    pub revision: i32,
}

/// The block a conversation's last block-producing recall stored.
///
/// It names the facts at their revisions; same-turn reuse resends it
/// unchanged. `late` marks a block a recall produced after its gateway
/// deadline: it was stored, never injected, for the turn's next request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredBlock {
    pub rendered: String,
    pub as_of: DateTime<Utc>,
    pub facts: Vec<FactRef>,
    #[serde(default)]
    pub late: bool,
}

/// The audit of one recall: what was injected, what was withheld by
/// reason, the tokens spent and the instant the facts were read at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecallAudit {
    pub recall_id: BrainRecallId,
    pub injected: Vec<FactRef>,
    pub withheld: BTreeMap<WithheldReason, u32>,
    pub tokens: u32,
    pub as_of: DateTime<Utc>,
}

impl RecallAudit {
    #[must_use]
    pub fn withheld_total(&self) -> u32 {
        self.withheld.values().sum()
    }
}

/// The rank a reranker gave one injected fact, 1 being first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RerankedFact {
    pub id: BrainFactId,
    pub rank: u32,
}

/// Which reranker ordered a recall's visible facts and the rank it gave
/// each injected fact it returned; an injected fact the reranker omitted
/// has no entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecallRerank {
    pub reranker: String,
    pub ranks: Vec<RerankedFact>,
}
