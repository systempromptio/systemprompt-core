//! The applied instance's record of the user's governance decisions, read
//! back so a session's decisions outlive this process, reduced to the
//! records the governance detail draws.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_device::client::Freshness;
use systemprompt_device::protocol::Jwt;
use systemprompt_device::protocol::names::native_session_id;
use systemprompt_identifiers::engine::{CallId, SessionId};
use systemprompt_models::bridge::governance_decisions::{
    GovernanceDecisionQuery, GovernanceDecisionView,
};
use systemprompt_screens::governance::{DecisionRecord, Ruling};

use super::Governance;
use crate::governance::error::GovernanceError;
use crate::governance::hooks::HookApi;
use crate::governance::instance::JWT_MIN_VALIDITY;

// Why: the instance's row id keys the record, so the same decision read
// twice is one record and never collides with a local engine call id.
const CALL_PREFIX: &str = "decision:";

/// The call id a record read from the instance carries.
#[must_use]
pub fn instance_call_id(id: &str) -> Option<CallId> {
    CallId::try_new(format!("{CALL_PREFIX}{id}")).ok()
}

fn record(session: &SessionId, view: GovernanceDecisionView) -> Option<DecisionRecord> {
    let call = instance_call_id(&view.id)?;
    let ruling = if view.verdict.allowed() {
        Ruling::Allow
    } else {
        Ruling::Deny {
            reason: view.reason,
        }
    };
    // Why: the instance records no subject for a call, so the rule that
    // decided is named by the policy the audit row holds; an empty subject
    // drew a rule "matching" nothing.
    Some(DecisionRecord {
        session: session.clone(),
        call,
        tool: view.tool_name,
        subject: view.policy,
        ruling,
        at: view.decided_at,
    })
}

/// The session's decisions the instance recorded, newest first, read over
/// `api` with `jwt`; the session is named as the instance knows it.
pub async fn instance_decisions(
    api: &dyn HookApi,
    jwt: &Jwt,
    session: &SessionId,
    limit: u32,
) -> Result<Vec<DecisionRecord>, GovernanceError> {
    let query = GovernanceDecisionQuery {
        session_id: Some(native_session_id(session.as_str()).as_str().to_owned()),
        limit: Some(limit),
        before: None,
    };
    let list = api
        .list_decisions(jwt, &query)
        .await
        .map_err(GovernanceError::Hook)?;
    Ok(list
        .decisions
        .into_iter()
        .filter_map(|view| record(session, view))
        .collect())
}

/// The user's decisions the instance recorded across sessions.
///
/// Newest first, each under the local session it was taken in: `known` names
/// the sessions this window holds, matched to the instance's ids, and a row
/// from a session this window does not hold is left out.
pub async fn instance_user_decisions(
    api: &dyn HookApi,
    jwt: &Jwt,
    known: &[SessionId],
    limit: u32,
) -> Result<Vec<DecisionRecord>, GovernanceError> {
    let by_native: HashMap<String, &SessionId> = known
        .iter()
        .map(|local| (native_session_id(local.as_str()).as_str().to_owned(), local))
        .collect();
    let query = GovernanceDecisionQuery {
        session_id: None,
        limit: Some(limit),
        before: None,
    };
    let list = api
        .list_decisions(jwt, &query)
        .await
        .map_err(GovernanceError::Hook)?;
    Ok(list
        .decisions
        .into_iter()
        .filter_map(|view| {
            let local = by_native.get(view.session_id.as_str()).copied()?;
            record(local, view)
        })
        .collect())
}

impl Governance {
    /// The session's decisions the applied instance recorded, newest first.
    pub async fn instance_decisions(
        &self,
        session: &SessionId,
        limit: u32,
    ) -> Result<Vec<DecisionRecord>, GovernanceError> {
        let instance = self.current().ok_or(GovernanceError::NoInstance)?;
        let jwt = instance
            .credentials
            .jwt(Freshness::ValidFor(JWT_MIN_VALIDITY))
            .await
            .map_err(GovernanceError::Credential)?;
        instance_decisions(instance.api.as_ref(), &jwt, session, limit).await
    }

    /// The user's decisions the applied instance recorded in the sessions
    /// `known` names, newest first.
    pub async fn instance_user_decisions(
        &self,
        known: &[SessionId],
        limit: u32,
    ) -> Result<Vec<DecisionRecord>, GovernanceError> {
        let instance = self.current().ok_or(GovernanceError::NoInstance)?;
        let jwt = instance
            .credentials
            .jwt(Freshness::ValidFor(JWT_MIN_VALIDITY))
            .await
            .map_err(GovernanceError::Credential)?;
        instance_user_decisions(instance.api.as_ref(), &jwt, known, limit).await
    }
}
