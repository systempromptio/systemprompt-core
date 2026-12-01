//! The brain's routes over an in-memory store: the fact listing (empty,
//! which is how a client reads that the brain is enabled), the open memory
//! proposals, a decision on one, and a scripted-only route that creates a
//! proposal, so a client can accept or reject a real pending one. A brain
//! scripted off answers every route 404 `brain_disabled`, as the instance
//! does while its profile disables the brain.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use systemprompt_identifiers::BrainProposalId;
use systemprompt_models::brain::client::FactPage;
use systemprompt_models::brain::{BrainProposal, ProposalKind, ProposalStatus};

use super::{refuse_as, session};
use crate::state::{InstanceState, lock};

const DISABLED_KEY: &str = "brain_disabled";
const NOT_FOUND_KEY: &str = "proposal_not_found";
const DECIDED_KEY: &str = "proposal_decided";
const APPROVE: &str = "approve";
const REJECT: &str = "reject";
const SCRIPTED_ANALYSIS: &str = "scripted";

/// A decision on one proposal: `{action}` is `approve` or `reject`.
pub(crate) const PROPOSAL_DECISION_ROUTE: &str = "/api/v1/brain/proposals/{id}/{action}";

/// The brain as this instance holds it: on or off, and its proposals.
#[derive(Debug, Clone)]
pub(crate) struct BrainStore {
    pub(crate) enabled: bool,
    pub(crate) proposals: Vec<BrainProposal>,
}

impl Default for BrainStore {
    fn default() -> Self {
        Self {
            enabled: true,
            proposals: Vec::new(),
        }
    }
}

impl BrainStore {
    /// Adds an open proposal of fact changes and answers it.
    pub(crate) fn propose(&mut self, summary: String, analysis: Option<String>) -> BrainProposal {
        let proposal = BrainProposal {
            id: BrainProposalId::generate(),
            analysis: analysis.unwrap_or_else(|| SCRIPTED_ANALYSIS.to_owned()),
            kind: ProposalKind::FactActions,
            status: ProposalStatus::Open,
            summary,
            body: json!({}),
            created_at: Utc::now(),
            decided_by: None,
            decided_at: None,
        };
        self.proposals.push(proposal.clone());
        proposal
    }
}

/// What the scripted-only route takes to create a proposal.
#[derive(Debug, Deserialize)]
pub(crate) struct ProposalRequest {
    summary: String,
    #[serde(default)]
    analysis: Option<String>,
}

fn open(state: &InstanceState, headers: &HeaderMap) -> Result<(), Response> {
    session(state, headers)?;
    if lock(&state.brain).enabled {
        Ok(())
    } else {
        Err(refuse_as(
            StatusCode::NOT_FOUND,
            Some(DISABLED_KEY),
            "the brain is off for this deployment",
        ))
    }
}

pub(crate) async fn facts(State(state): State<Arc<InstanceState>>, headers: HeaderMap) -> Response {
    if let Err(refused) = open(&state, &headers) {
        return refused;
    }
    Json(FactPage {
        facts: Vec::new(),
        next: None,
    })
    .into_response()
}

pub(crate) async fn proposals(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
) -> Response {
    if let Err(refused) = open(&state, &headers) {
        return refused;
    }
    let pending: Vec<BrainProposal> = lock(&state.brain)
        .proposals
        .iter()
        .filter(|p| p.status == ProposalStatus::Open)
        .cloned()
        .collect();
    Json(pending).into_response()
}

pub(crate) async fn propose(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Json(request): Json<ProposalRequest>,
) -> Response {
    if let Err(refused) = open(&state, &headers) {
        return refused;
    }
    let proposal = lock(&state.brain).propose(request.summary, request.analysis);
    (StatusCode::CREATED, Json(proposal)).into_response()
}

pub(crate) async fn decide(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Path((id, action)): Path<(String, String)>,
) -> Response {
    if let Err(refused) = open(&state, &headers) {
        return refused;
    }
    let status = match action.as_str() {
        APPROVE => ProposalStatus::Approved,
        REJECT => ProposalStatus::Rejected,
        _ => {
            return refuse_as(
                StatusCode::NOT_FOUND,
                Some(NOT_FOUND_KEY),
                "a proposal is approved or rejected",
            );
        },
    };
    let Ok(id) = BrainProposalId::try_new(id) else {
        return refuse_as(
            StatusCode::NOT_FOUND,
            Some(NOT_FOUND_KEY),
            "no proposal has that id",
        );
    };
    let mut brain = lock(&state.brain);
    let Some(proposal) = brain.proposals.iter_mut().find(|p| p.id == id) else {
        return refuse_as(
            StatusCode::NOT_FOUND,
            Some(NOT_FOUND_KEY),
            "no proposal has that id",
        );
    };
    if proposal.status != ProposalStatus::Open {
        return refuse_as(
            StatusCode::CONFLICT,
            Some(DECIDED_KEY),
            "the proposal was decided already",
        );
    }
    proposal.status = status;
    proposal.decided_at = Some(Utc::now());
    drop(brain);
    StatusCode::NO_CONTENT.into_response()
}
