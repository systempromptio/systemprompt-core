//! The brain's routes over an in-memory store: the fact listing (empty
//! unless facts are scripted or entered, which is how a client reads that
//! the brain is enabled), one fact with its timeline and why-view, entering
//! and governing a fact, the open memory proposals, a decision on one, and a
//! scripted-only route that creates a proposal, so a client can accept or
//! reject a real pending one. A brain
//! scripted off answers every route 404 `brain_disabled`, as the instance
//! does while its profile disables the brain.

use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{Value, json};
use systemprompt_identifiers::{
    BrainDisputeId, BrainFactId, BrainFactRevisionId, BrainProposalId, EventOutboxId, UserId,
};
use systemprompt_models::brain::client::{
    DisputeCreated, EnterAccepted, FactWhy, FieldsRequest, ImportanceTerms,
};
use systemprompt_models::brain::views::{FactProvenance, FactView, FactViewPage};
use systemprompt_models::brain::{
    BrainFact, BrainProposal, EnteredFact, FactRevision, FactSource, FactStatus, ProposalBody,
    ProposalKind, ProposalStatus, RevisionChange,
};

use super::{refuse_as, session};
use crate::state::{InstanceState, lock};

const DISABLED_KEY: &str = "brain_disabled";
const FORBIDDEN_KEY: &str = "brain_forbidden";
const NOT_FOUND_KEY: &str = "proposal_not_found";
const DECIDED_KEY: &str = "proposal_decided";
const APPROVE: &str = "approve";
const REJECT: &str = "reject";
const SCRIPTED_ANALYSIS: &str = "scripted";
const FACT_NOT_FOUND_KEY: &str = "fact_not_found";
const INVALID_KEY: &str = "invalid_fields";
const STATEMENT_FIELD: &str = "statement";
const SCRIPTED_IMPORTANCE: f64 = 0.5;
const DEFAULT_PAGE: usize = 100;

/// The brain as this instance holds it: on or off, its proposals, whether
/// listing them is refused as it is for a person who is not an admin, and how
/// many times they were listed.
#[derive(Debug, Clone)]
pub(crate) struct BrainStore {
    pub(crate) enabled: bool,
    pub(crate) proposals: Vec<BrainProposal>,
    pub(crate) facts: Vec<BrainFact>,
    pub(crate) proposals_forbidden: bool,
    pub(crate) proposal_lists: usize,
}

impl Default for BrainStore {
    fn default() -> Self {
        Self {
            enabled: true,
            proposals: Vec::new(),
            facts: Vec::new(),
            proposals_forbidden: false,
            proposal_lists: 0,
        }
    }
}

impl BrainStore {
    /// Adds an open proposal of fact changes and answers it.
    pub(crate) fn propose(&mut self, summary: String, analysis: Option<String>) -> BrainProposal {
        let proposal = BrainProposal {
            id: BrainProposalId::generate(),
            body: ProposalBody::Extension {
                analysis: analysis.unwrap_or_else(|| SCRIPTED_ANALYSIS.to_owned()),
                kind: ProposalKind::FactActions,
                note: json!({}),
            },
            status: ProposalStatus::Open,
            summary,
            created_at: Utc::now(),
            decided_by: None,
            decided_at: None,
        };
        self.proposals.push(proposal.clone());
        proposal
    }

    /// Holds a person-entered fact as proposed and answers it. Its
    /// statement is the entered `statement` field, when there is one.
    pub(crate) fn enter(&mut self, entered: EnteredFact, owner: &UserId) -> BrainFact {
        let now = Utc::now();
        let statement = entered
            .fields
            .get(STATEMENT_FIELD)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let fact = BrainFact {
            id: BrainFactId::generate(),
            kind: entered.kind,
            subject: entered.subject,
            scope: entered.scope,
            statement,
            fields: entered.fields,
            source: FactSource::EnteredBy {
                user_id: owner.clone(),
            },
            topics: entered.topics,
            status: FactStatus::Proposed,
            confirmed_by: None,
            confirmed_at: None,
            importance_base: SCRIPTED_IMPORTANCE,
            observed_at: entered.observed_at.unwrap_or(now),
            valid_from: None,
            valid_to: None,
            review_after: None,
            retention_until: None,
            legal_hold: false,
            identity_hash: String::new(),
            statement_hash: String::new(),
            revision: 1,
            pinned: false,
            owner_user_id: Some(owner.clone()),
            usage_cited_rate: 0.0,
            usage_ignored_rate: 0.0,
            created_at: now,
            updated_at: now,
        };
        self.facts.push(fact.clone());
        fact
    }
}

/// The listing's query: statuses as the comma-joined wire names, a page
/// size and the cursor of the page to continue from.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct FactsQuery {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    after: Option<String>,
}

fn revision(fact: &BrainFact, change: RevisionChange) -> FactRevision {
    FactRevision {
        id: BrainFactRevisionId::generate(),
        fact_id: fact.id.clone(),
        revision: fact.revision,
        change,
        actor: fact.owner_user_id.clone(),
        status: fact.status,
        statement: fact.statement.clone(),
        fields: fact.fields.clone(),
        moved: None,
        recorded_at: Utc::now(),
    }
}

fn no_fact() -> Response {
    refuse_as(
        StatusCode::NOT_FOUND,
        Some(FACT_NOT_FOUND_KEY),
        "no fact has that id",
    )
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

fn governed(fact: BrainFact) -> FactView {
    FactView {
        fact,
        can_govern: true,
        provenance: FactProvenance::default(),
        given_30d: 0,
        cited_30d: 0,
    }
}

pub(crate) async fn facts(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Query(query): Query<FactsQuery>,
) -> Response {
    if let Err(refused) = open(&state, &headers) {
        return refused;
    }
    let statuses: Vec<&str> = query
        .status
        .as_deref()
        .map(|joined| joined.split(',').collect())
        .unwrap_or_default();
    let start = query
        .after
        .as_deref()
        .and_then(|cursor| cursor.parse::<usize>().ok())
        .unwrap_or(0);
    let limit = query.limit.unwrap_or(DEFAULT_PAGE).max(1);
    let matching: Vec<BrainFact> = lock(&state.brain)
        .facts
        .iter()
        .filter(|fact| statuses.is_empty() || statuses.contains(&fact.status.as_str()))
        .cloned()
        .collect();
    let end = start.saturating_add(limit).min(matching.len());
    let next = (end < matching.len()).then(|| end.to_string());
    let facts = matching
        .into_iter()
        .skip(start)
        .take(limit)
        .map(governed)
        .collect();
    Json(FactViewPage { facts, next }).into_response()
}

pub(crate) async fn enter(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Json(entered): Json<EnteredFact>,
) -> Response {
    if let Err(refused) = open(&state, &headers) {
        return refused;
    }
    let _held = lock(&state.brain).enter(entered, &state.user.user_id);
    let accepted = EnterAccepted {
        outbox_id: EventOutboxId::generate(),
    };
    (StatusCode::ACCEPTED, Json(accepted)).into_response()
}

pub(crate) async fn fact(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(refused) = open(&state, &headers) {
        return refused;
    }
    let held = lock(&state.brain)
        .facts
        .iter()
        .find(|fact| fact.id.as_str() == id)
        .cloned();
    held.map_or_else(no_fact, |fact| Json(governed(fact)).into_response())
}

/// One fact's sub-routes: `timeline` and `why` read it; `confirm`, `pin`,
/// `unpin`, `retract`, `dispute` and `erase` are posted; `fields` is
/// patched with the fields to merge.
pub(crate) async fn fact_action(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    method: Method,
    Path((id, action)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    if let Err(refused) = open(&state, &headers) {
        return refused;
    }
    let mut brain = lock(&state.brain);
    let Some(index) = brain.facts.iter().position(|fact| fact.id.as_str() == id) else {
        return no_fact();
    };
    if method == Method::POST && action == "erase" {
        let _erased = brain.facts.remove(index);
        return StatusCode::NO_CONTENT.into_response();
    }
    let Some(fact) = brain.facts.get_mut(index) else {
        return no_fact();
    };
    let change = match (method.as_str(), action.as_str()) {
        ("GET", "timeline") => {
            return Json(vec![revision(fact, RevisionChange::Created)]).into_response();
        },
        ("GET", "why") => {
            let terms = ImportanceTerms {
                base: fact.importance_base,
                subject: 0.0,
                workflow: 0.0,
                recency: 0.0,
                usage: 0.0,
                total: fact.importance_base,
            };
            return Json(FactWhy {
                fact: fact.clone(),
                terms,
                withheld: None,
            })
            .into_response();
        },
        ("POST", "confirm") => {
            fact.status = FactStatus::Confirmed;
            RevisionChange::Confirmed
        },
        ("POST", "pin") => {
            fact.pinned = true;
            RevisionChange::Pinned
        },
        ("POST", "unpin") => {
            fact.pinned = false;
            RevisionChange::Unpinned
        },
        ("POST", "retract") => {
            fact.status = FactStatus::Retired;
            RevisionChange::Retracted
        },
        ("POST", "dispute") => {
            fact.status = FactStatus::Disputed;
            let created = DisputeCreated {
                dispute_id: BrainDisputeId::generate(),
            };
            return (StatusCode::CREATED, Json(created)).into_response();
        },
        ("PATCH", "fields") => {
            let Ok(request) = serde_json::from_slice::<FieldsRequest>(&body) else {
                return refuse_as(
                    StatusCode::BAD_REQUEST,
                    Some(INVALID_KEY),
                    "the body is not a field edit",
                );
            };
            fact.fields.extend(request.fields);
            RevisionChange::FieldsEdited
        },
        _ => return no_fact(),
    };
    fact.revision += 1;
    fact.updated_at = Utc::now();
    let revised = revision(fact, change);
    drop(brain);
    Json(revised).into_response()
}

pub(crate) async fn proposals(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
) -> Response {
    if let Err(refused) = open(&state, &headers) {
        return refused;
    }
    let mut brain = lock(&state.brain);
    brain.proposal_lists += 1;
    if brain.proposals_forbidden {
        drop(brain);
        return refuse_as(
            StatusCode::FORBIDDEN,
            Some(FORBIDDEN_KEY),
            "brain action refused: only an admin may decide a proposal",
        );
    }
    let pending: Vec<BrainProposal> = brain
        .proposals
        .iter()
        .filter(|p| p.status == ProposalStatus::Open)
        .cloned()
        .collect();
    drop(brain);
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
