//! Settings proposals: an agent's `propose_settings_change` call, always held
//! for the person it runs for, and applied when that person allows it.
//!
//! [`ApprovalService::hold_settings_proposal`] validates the proposal and
//! holds it through the same ledger as any held call of a caller with no
//! session: a held call bound to its requester, the hosting server, the tool
//! and the digest of the arguments, with the governance expiry and the owner
//! notice. It never waits and never consults the governance chain, the
//! requester's approval default, a session grant or a standing grant, so no
//! rule releases it; the hold is marked with [`PROPOSAL_RULE`]. A retry with
//! the same arguments rejoins the open proposal. No other path can open a held
//! call under that rule: the ledger's hold refuses the `settings_proposal:`
//! prefix and the governance config refuses a rule named with it.
//!
//! The requester's allow, recorded by [`ApprovalDecider::decide`], applies the
//! proposal once: only the decision that records the allow applies it, a
//! later one reads `AlreadyDecided` and applies nothing, and a deny, a timeout
//! or an expiry applies nothing. The subject of every write is the held call's
//! requester, never a value in the arguments. The approval default is set to
//! `ask_every_time` through the user repository the approvals already read it
//! from; the kinds go through the requester's own notification rules on the
//! provided [`DynNotificationInbox`], which clears and writes only the
//! reserved kind-switch rule ids in one transaction, so a rule the person
//! writes meanwhile is never overwritten. Each part is reported on its own
//! ([`SettingsApplied`]); a part that cannot be written is `failed` or
//! `unavailable` and does not undo the other.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use systemprompt_extension::{DynNotificationInbox, InboxError};
use systemprompt_governance::policy::ApprovalRequest;
use systemprompt_identifiers::{McpServerId, McpToolName, UserId};
use systemprompt_models::notifications::NotificationKind;
use systemprompt_models::sessions::{
    ApprovalDecisionResponse, ApprovalOutcome, DecisionRecording, HeldTarget,
    PROPOSE_SETTINGS_CHANGE, PartApplied, ProposalRefusal, ProposedApprovalDefault,
    SettingsApplied, SettingsProposal, kind_switch_changes,
};
use systemprompt_traits::{ApprovalDefault, HoldOutcome, HoldRequest};

use super::granted::held_target;
use super::{ApprovalDecider, ApprovalService};
use crate::approvals::repository::HeldCallRow;
use crate::sessions::SessionsError;

pub const PROPOSAL_RULE: &str = "settings_proposal:always_held";

#[derive(Clone)]
pub(super) struct NotificationRules(pub(super) Option<DynNotificationInbox>);

impl std::fmt::Debug for NotificationRules {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("NotificationRules")
            .field(&self.0.is_some())
            .finish()
    }
}

/// One proposal to hold: the requester, the server hosting the tool, the
/// proposal and how long it may wait for the requester.
#[derive(Debug, Clone, Copy)]
pub struct ProposalHold<'a> {
    pub owner: &'a UserId,
    pub server: &'a McpServerId,
    pub proposal: &'a SettingsProposal,
    pub expiry: Duration,
}

/// Why a proposal was not held.
#[derive(Debug, thiserror::Error)]
pub enum ProposalHoldError {
    #[error(transparent)]
    Refused(#[from] ProposalRefusal),
    #[error("the proposal could not be recorded")]
    Arguments(#[source] serde_json::Error),
    #[error(transparent)]
    Sessions(#[from] SessionsError),
}

pub(super) fn is_settings_proposal(request: &ApprovalRequest, target: Option<&HeldTarget>) -> bool {
    request.rule == PROPOSAL_RULE
        && target.is_some_and(|target| target.tool.as_str() == PROPOSE_SETTINGS_CHANGE)
}

pub(super) fn recorded_proposal(
    request: &ApprovalRequest,
    target: Option<&HeldTarget>,
) -> Option<SettingsProposal> {
    if !is_settings_proposal(request, target) {
        return None;
    }
    serde_json::from_value::<SettingsProposal>(request.arguments.clone())
        .ok()
        .filter(|proposal| proposal.validate().is_ok())
}

impl ApprovalService {
    pub async fn hold_settings_proposal(
        &self,
        hold: &ProposalHold<'_>,
    ) -> Result<HoldOutcome, ProposalHoldError> {
        hold.proposal.validate()?;
        let arguments =
            serde_json::to_value(hold.proposal).map_err(ProposalHoldError::Arguments)?;
        let tool = McpToolName::new(PROPOSE_SETTINGS_CHANGE);
        let request = HoldRequest {
            owner: hold.owner,
            server: hold.server,
            tool: &tool,
            arguments: &arguments,
            rule: PROPOSAL_RULE,
            wait: Duration::ZERO,
            expiry: hold.expiry,
        };
        Ok(self.hold_any_rule(&request).await?)
    }
}

impl ApprovalDecider {
    #[must_use]
    pub fn with_notification_rules(mut self, rules: Option<DynNotificationInbox>) -> Self {
        self.rules = NotificationRules(rules);
        self
    }

    pub(super) async fn settle_proposal(
        &self,
        held: &HeldCallRow,
        request: &ApprovalRequest,
        mut response: ApprovalDecisionResponse,
    ) -> ApprovalDecisionResponse {
        let allowed = matches!(
            response.outcome,
            ApprovalOutcome::Allowed | ApprovalOutcome::AllowedForSession
        );
        if response.recording != DecisionRecording::Recorded
            || !allowed
            || !is_settings_proposal(request, held_target(held).as_ref())
        {
            return response;
        }
        let owner = &request.requested_by;
        let applied = match serde_json::from_value::<SettingsProposal>(request.arguments.clone()) {
            Ok(proposal) if proposal.validate().is_ok() => {
                self.apply_proposal(owner, &proposal).await
            },
            Ok(_) | Err(_) => {
                tracing::error!(call_id = %request.call_id, "a held settings proposal no longer reads as one; nothing applied");
                SettingsApplied::unreadable()
            },
        };
        response.applied = Some(applied);
        response
    }

    async fn apply_proposal(&self, owner: &UserId, proposal: &SettingsProposal) -> SettingsApplied {
        let approval_default = match proposal.approval_default {
            None => PartApplied::NotProposed,
            Some(ProposedApprovalDefault::FollowRules) => PartApplied::Failed,
            Some(ProposedApprovalDefault::AskEveryTime) => match self
                .approvals
                .users
                .set_approval_default(owner, ApprovalDefault::AskEveryTime)
                .await
            {
                Ok(()) => PartApplied::Applied,
                Err(error) => {
                    tracing::error!(%error, %owner, "a confirmed proposal could not set the approval default");
                    PartApplied::Failed
                },
            },
        };
        let notification_kinds = if proposal.notification_kinds.is_empty() {
            PartApplied::NotProposed
        } else {
            self.apply_kinds(owner, &proposal.kind_switches()).await
        };
        SettingsApplied {
            notification_kinds,
            approval_default,
        }
    }

    async fn apply_kinds(
        &self,
        owner: &UserId,
        switches: &[(NotificationKind, bool)],
    ) -> PartApplied {
        let Some(rules) = self.rules.0.as_ref() else {
            return PartApplied::Unavailable;
        };
        let (clear, mute) = kind_switch_changes(switches);
        match rules.switch_own_rules(owner, clear, mute).await {
            Ok(()) => PartApplied::Applied,
            Err(error) => failed_kinds(owner, &error),
        }
    }
}

fn failed_kinds(owner: &UserId, error: &InboxError) -> PartApplied {
    if matches!(error, InboxError::Unavailable) {
        return PartApplied::Unavailable;
    }
    tracing::error!(%error, %owner, "a confirmed proposal could not change the notification rules");
    PartApplied::Failed
}
