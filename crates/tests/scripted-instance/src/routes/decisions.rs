//! The signed-in user's governance decisions, as the instance lists them at
//! `GET /api/public/hooks/decisions`: the decisions scripted on the builder
//! and every verdict the govern hook answered, newest first, narrowed to a
//! session and bounded as the query asks.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use systemprompt_identifiers::{McpToolName, NativeSessionId, TraceId};
use systemprompt_models::bridge::governance_decisions::{
    DecisionVerdict, GovernanceDecisionList, GovernanceDecisionQuery, GovernanceDecisionView,
};

use super::session;
use crate::state::{InstanceState, lock};

const SCRIPTED_POLICY: &str = "scripted_verdict";

pub(crate) fn record(
    state: &InstanceState,
    session_id: &str,
    tool_name: &str,
    verdict: DecisionVerdict,
    reason: Option<&str>,
) {
    let mut held = lock(&state.decisions);
    // Why: ids count up, so two decisions in the same instant still list
    // newest first on the tie-break.
    let id = format!("gd_{:020}", held.len());
    held.push(GovernanceDecisionView {
        id: id.clone(),
        session_id: NativeSessionId::new(session_id),
        tool_name: McpToolName::new(tool_name),
        verdict,
        policy: SCRIPTED_POLICY.to_owned(),
        reason: reason.unwrap_or_default().to_owned(),
        trace_id: Some(TraceId::new(format!("trace_{id}"))),
        decided_at: Utc::now(),
    });
}

pub(crate) async fn list(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Query(query): Query<GovernanceDecisionQuery>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut decisions: Vec<GovernanceDecisionView> = lock(&state.decisions)
        .iter()
        .filter(|d| {
            query
                .session_id
                .as_ref()
                .is_none_or(|session| d.session_id == *session)
        })
        .filter(|d| query.before.is_none_or(|before| d.decided_at < before))
        .cloned()
        .collect();
    decisions.sort_by(|a, b| {
        b.decided_at
            .cmp(&a.decided_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    decisions.truncate(usize::try_from(query.bounded_limit()).unwrap_or(usize::MAX));
    Json(GovernanceDecisionList { decisions }).into_response()
}
