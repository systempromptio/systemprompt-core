//! The audit record of an agent hard-rule refusal on a document write.
//!
//! A refusal by a hard rule of the agent access policy (a capability the
//! policy does not allow, or a move its `on_move` refuses) is recorded on the
//! write path as a deny row in `governance_decisions`, beside the denials the
//! authz hook records: the actor (user and agent), the document and nearest
//! folder, the rule, the refused operation and the trace id. No document
//! content is recorded. A wholesale replace or broad rewrite the policy does
//! not allow is recorded as the `broad_rewrite` hard rule, though the caller
//! answers the rewrite refusal. An agent's refused external share, revoke or
//! claim is recorded as the `share` hard rule. A probe, ask-time check or
//! listing records nothing. A failed record is logged and returned as the
//! error; the write stays refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::authz::{
    AuthzContext, AuthzDecision, AuthzSource, DenyReason, EntityRef,
};
use systemprompt_identifiers::{DocumentFolderId, DocumentId, TraceId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::DocumentAction;

use super::request::{HookTarget, authz_request};
use super::service::{DocumentAccessService, root_folder_entity};
use crate::documents::agents::{AgentCapability, AgentRefusal};
use crate::documents::error::DocumentsError;

/// Whether a refusal on this path is recorded: `Record` on a write,
/// `Skip` on a probe or an ask-time check.
#[derive(Debug, Clone, Copy)]
pub enum RefusalAudit<'a> {
    Record(&'a TraceId),
    Skip,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct RefusedAt<'a> {
    pub(super) document: Option<&'a DocumentId>,
    pub(super) nearest: Option<&'a DocumentFolderId>,
    pub(super) ancestors: &'a [DocumentFolderId],
    pub(super) action: DocumentAction,
    pub(super) operation: &'static str,
}

fn hard_rule(refusal: &AgentRefusal) -> Option<(String, Option<String>)> {
    match refusal {
        AgentRefusal::HardRule { capability, .. } => Some((capability.to_string(), None)),
        AgentRefusal::MoveRefused { reason } => {
            Some(("move_policy".to_owned(), Some(reason.clone())))
        },
        AgentRefusal::CapExceeded { .. }
        | AgentRefusal::BroadRewrite { .. }
        | AgentRefusal::WholesaleReplace { .. }
        | AgentRefusal::SuggestOnly { .. }
        | AgentRefusal::RateLimited { .. }
        | AgentRefusal::OverrideLooser { .. } => None,
    }
}

impl DocumentAccessService {
    pub(crate) async fn refuse_agent_external(
        &self,
        who: &AuthenticatedUser,
        document: Option<&DocumentId>,
        operation: &'static str,
        audit: RefusalAudit<'_>,
    ) -> Result<(), DocumentsError> {
        let Some(agent) = self.actor().as_agent().cloned() else {
            return Ok(());
        };
        let refused = AgentRefusal::HardRule {
            agent: agent.name,
            capability: AgentCapability::Share,
        }
        .into();
        let at = RefusedAt {
            document,
            nearest: None,
            ancestors: &[],
            action: DocumentAction::Share,
            operation,
        };
        Err(self.audited_refusal(who, refused, at, audit).await)
    }

    pub(super) async fn audited_refusal(
        &self,
        who: &AuthenticatedUser,
        refused: DocumentsError,
        at: RefusedAt<'_>,
        audit: RefusalAudit<'_>,
    ) -> DocumentsError {
        let RefusalAudit::Record(trace) = audit else {
            return refused;
        };
        let DocumentsError::Agent(refusal) = &refused else {
            return refused;
        };
        let Some((rule, detail)) = hard_rule(refusal) else {
            return refused;
        };
        match self.record_refusal(who, at, (rule, detail), trace).await {
            Ok(()) => refused,
            Err(error) => {
                tracing::error!(
                    user_id = %who.id,
                    operation = at.operation,
                    document_id = at.document.map(DocumentId::as_str),
                    refusal = %refused,
                    error = %error,
                    "Agent hard-rule refusal was not recorded; the write stays refused"
                );
                error
            },
        }
    }

    async fn record_refusal(
        &self,
        who: &AuthenticatedUser,
        at: RefusedAt<'_>,
        (rule, detail): (String, Option<String>),
        trace: &TraceId,
    ) -> Result<(), DocumentsError> {
        let pairs = self.subject_pairs(who).await?;
        let entity = EntityRef::Folder(at.nearest.cloned().unwrap_or_else(root_folder_entity));
        let context = AuthzContext::document_access(at.action, at.document, at.nearest)
            .with_folder_ancestors(at.ancestors);
        let request = authz_request(HookTarget {
            who,
            pairs: &pairs,
            entity: entity.clone(),
            context,
            trace,
            actor: self.actor(),
        });
        let source = AuthzSource::AgentHardRule;
        let decision = AuthzDecision::Deny {
            reason: DenyReason::AgentHardRule {
                entity,
                rule,
                operation: at.operation.to_owned(),
                detail,
            },
            policy: source.policy().to_owned(),
        };
        self.refusals
            .try_record(&request, &decision, source)
            .await
            .map_err(DocumentsError::Repository)
    }
}
