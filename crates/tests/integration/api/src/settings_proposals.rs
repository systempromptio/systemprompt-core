//! An agent's settings proposal (`propose_settings_change`): always held for
//! the person it runs for whatever the rules and that person's approval
//! default say, seen and confirmed only by that person, applied once on the
//! confirming allow and never on a deny, with the subject taken from the held
//! call and not from the arguments, and refused before it is held when it
//! would loosen the approval default.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use systemprompt_agent_runs::ApprovalDecider;
use systemprompt_agent_runs::approvals::{PROPOSAL_RULE, ProposalHold, ProposalHoldError};
use systemprompt_extension::{DynNotificationInbox, InboxError, NotificationInbox};
use systemprompt_identifiers::{CallId, McpServerId, NotificationId, NotificationRuleId, UserId};
use systemprompt_models::notifications::{
    Escalate, FeedQuery, MarkRead, MarkReadOutcome, Notification, NotificationKind,
    NotificationPage, RuleAction, RuleDecl, RuleMatch,
};
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalOutcome, DecisionRecording, KindSwitch, PROPOSE_SETTINGS_CHANGE,
    PartApplied, ProposalRefusal, ProposedApprovalDefault, SettingsApplied, SettingsProposal,
    kind_mute_rule,
};
use systemprompt_test_fixtures::seed_admin_credential;
use systemprompt_traits::{
    ApprovalDefault, HeldCallAdmission, HeldCallClaim, HeldCallLedger, HeldHolder, HoldOutcome,
    HoldRequest,
};
use systemprompt_users::UserRepository;

use super::role_held_calls::{Ledger, ledger};

const SERVER: &str = "agent-settings";

#[derive(Default)]
struct OwnRules {
    by_user: Mutex<HashMap<UserId, Vec<RuleDecl>>>,
    writes: AtomicUsize,
}

impl OwnRules {
    fn of(&self, user: &UserId) -> Vec<RuleDecl> {
        self.by_user
            .lock()
            .map(|rules| rules.get(user).cloned().unwrap_or_default())
            .unwrap_or_default()
    }

    fn seed(&self, user: &UserId, rules: Vec<RuleDecl>) {
        if let Ok(mut by_user) = self.by_user.lock() {
            by_user.insert(user.clone(), rules);
        }
    }
}

#[async_trait::async_trait]
impl NotificationInbox for OwnRules {
    async fn feed(
        &self,
        _user: &UserId,
        _query: FeedQuery,
    ) -> Result<NotificationPage, InboxError> {
        Err(InboxError::Unavailable)
    }

    async fn mark_read(
        &self,
        _user: &UserId,
        _mark: MarkRead,
        _surface: &'static str,
    ) -> Result<MarkReadOutcome, InboxError> {
        Err(InboxError::Unavailable)
    }

    async fn escalate(
        &self,
        _user: &UserId,
        _id: &NotificationId,
        _escalate: Escalate,
        _surface: &'static str,
    ) -> Result<Notification, InboxError> {
        Err(InboxError::Unavailable)
    }

    async fn switch_own_rules(
        &self,
        user: &UserId,
        clear: Vec<NotificationRuleId>,
        write: Vec<RuleDecl>,
    ) -> Result<(), InboxError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        let mut rules: Vec<RuleDecl> = self
            .of(user)
            .into_iter()
            .filter(|rule| !clear.contains(&rule.id))
            .collect();
        rules.extend(write);
        self.seed(user, rules);
        Ok(())
    }
}

fn proposal() -> SettingsProposal {
    SettingsProposal {
        notification_kinds: vec![KindSwitch {
            kind: NotificationKind::SHARED.to_owned(),
            on: false,
        }],
        topics: Vec::new(),
        approval_default: Some(ProposedApprovalDefault::AskEveryTime),
        reason: "You asked to be asked before every call.".to_owned(),
    }
}

fn mine() -> RuleDecl {
    RuleDecl {
        id: NotificationRuleId::generate(),
        name: "mine".to_owned(),
        priority: 5,
        r#match: RuleMatch::default(),
        action: RuleAction::default(),
    }
}

fn deciding(state: &Ledger, rules: &Arc<OwnRules>) -> ApprovalDecider {
    let inbox: DynNotificationInbox = Arc::clone(rules) as DynNotificationInbox;
    state.decider.clone().with_notification_rules(Some(inbox))
}

async fn propose(
    state: &Ledger,
    owner: &UserId,
    proposal: &SettingsProposal,
) -> Result<HoldOutcome, ProposalHoldError> {
    let server = McpServerId::new(SERVER);
    state
        .decider
        .approvals()
        .hold_settings_proposal(&ProposalHold {
            owner,
            server: &server,
            proposal,
            expiry: Duration::from_secs(900),
        })
        .await
}

async fn held(state: &Ledger, owner: &UserId) -> Result<CallId> {
    match propose(state, owner, &proposal()).await? {
        HoldOutcome::Pending(call_id) => Ok(call_id),
        other => anyhow::bail!("a proposal is always held, got {other:?}"),
    }
}

async fn approval_default(state: &Ledger, user: &UserId) -> Result<ApprovalDefault> {
    Ok(UserRepository::new(&state.pool)
        .approval_default(user)
        .await?)
}

#[tokio::test]
async fn a_proposal_is_held_when_the_rules_allow_everything() -> Result<()> {
    let (state, owner) = ledger("proposal-held").await?;
    assert_eq!(
        approval_default(&state, &owner).await?,
        ApprovalDefault::FollowRules
    );
    let call_id = held(&state, &owner).await?;
    let row = state
        .store
        .find(&call_id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("the held call is recorded"))?;
    assert_eq!(row.rule, PROPOSAL_RULE);
    assert_eq!(row.requested_by, owner);
    assert_eq!(row.arguments, serde_json::to_value(proposal())?);
    let pending = state.decider.approvals().pending(&owner).await?;
    let view = pending
        .approvals
        .iter()
        .find(|view| view.call_id == call_id)
        .ok_or_else(|| anyhow::anyhow!("the owner is shown the proposal"))?;
    assert_eq!(
        view.target.as_ref().map(|target| target.tool.as_str()),
        Some(PROPOSE_SETTINGS_CHANGE)
    );
    assert!(!view.session_allow);
    assert_eq!(view.proposal, Some(proposal()));
    let shown = decider_view_json(&state, &owner, &call_id).await?;
    assert_eq!(
        shown.get("proposal"),
        Some(&serde_json::to_value(proposal())?)
    );
    let server = McpServerId::new(SERVER);
    let tool = systemprompt_identifiers::McpToolName::new(PROPOSE_SETTINGS_CHANGE);
    let arguments = serde_json::to_value(proposal())?;
    let unnamed = state
        .held
        .admit(HeldCallClaim {
            holder: HeldHolder::Caller,
            owner: &owner,
            call_id: None,
            server: &server,
            tool: &tool,
            arguments: &arguments,
        })
        .await
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    assert!(matches!(unnamed, HeldCallAdmission::Refused(_)));
    assert_eq!(
        approval_default(&state, &owner).await?,
        ApprovalDefault::FollowRules
    );
    Ok(())
}

#[tokio::test]
async fn only_the_owner_sees_or_confirms_a_proposal() -> Result<()> {
    let (state, owner) = ledger("proposal-owner").await?;
    let other = seed_admin_credential(&state.pool, "proposal-other")
        .await?
        .user_id;
    let rules = Arc::new(OwnRules::default());
    let decider = deciding(&state, &rules);
    let call_id = held(&state, &owner).await?;
    assert!(
        decider
            .decide(&other, &call_id, &ApprovalDecision::Allow, None)
            .await
            .is_err()
    );
    assert!(decider.approvals().view(&other, &call_id).await.is_err());
    let theirs = decider.approvals().pending(&other).await?;
    assert!(theirs.approvals.iter().all(|view| view.call_id != call_id));
    assert_eq!(rules.writes.load(Ordering::SeqCst), 0);
    assert_eq!(
        approval_default(&state, &owner).await?,
        ApprovalDefault::FollowRules
    );
    Ok(())
}

#[tokio::test]
async fn a_confirmed_proposal_is_applied_once_to_its_owner() -> Result<()> {
    let (state, owner) = ledger("proposal-once").await?;
    let other = seed_admin_credential(&state.pool, "proposal-bystander")
        .await?
        .user_id;
    let rules = Arc::new(OwnRules::default());
    rules.seed(&owner, vec![mine()]);
    let decider = deciding(&state, &rules);
    let call_id = held(&state, &owner).await?;
    let first = decider
        .decide(&owner, &call_id, &ApprovalDecision::Allow, None)
        .await?;
    assert_eq!(first.recording, DecisionRecording::Recorded);
    assert_eq!(
        first.applied,
        Some(SettingsApplied {
            notification_kinds: PartApplied::Applied,
            approval_default: PartApplied::Applied,
        })
    );
    let shared = NotificationKind::new(NotificationKind::SHARED)?;
    let owned = rules.of(&owner);
    assert_eq!(owned.len(), 2);
    assert!(owned.contains(&kind_mute_rule(&shared)));
    assert_eq!(
        approval_default(&state, &owner).await?,
        ApprovalDefault::AskEveryTime
    );
    let second = decider
        .decide(&owner, &call_id, &ApprovalDecision::Allow, None)
        .await?;
    assert_eq!(second.recording, DecisionRecording::AlreadyDecided);
    assert_eq!(second.applied, None);
    assert_eq!(rules.writes.load(Ordering::SeqCst), 1);
    assert!(rules.of(&other).is_empty());
    assert_eq!(
        approval_default(&state, &other).await?,
        ApprovalDefault::FollowRules
    );
    Ok(())
}

#[tokio::test]
async fn a_declined_proposal_applies_nothing() -> Result<()> {
    let (state, owner) = ledger("proposal-declined").await?;
    let rules = Arc::new(OwnRules::default());
    let decider = deciding(&state, &rules);
    let call_id = held(&state, &owner).await?;
    let declined = decider
        .decide(
            &owner,
            &call_id,
            &ApprovalDecision::Deny { feedback: None },
            None,
        )
        .await?;
    assert!(matches!(declined.outcome, ApprovalOutcome::Denied { .. }));
    assert_eq!(declined.applied, None);
    assert_eq!(rules.writes.load(Ordering::SeqCst), 0);
    assert_eq!(
        approval_default(&state, &owner).await?,
        ApprovalDefault::FollowRules
    );
    let row = state.store.find(&call_id).await?;
    assert!(row.is_some());
    Ok(())
}

#[tokio::test]
async fn kinds_are_reported_unavailable_without_notification_rules() -> Result<()> {
    let (state, owner) = ledger("proposal-partial").await?;
    let call_id = held(&state, &owner).await?;
    let response = state
        .decider
        .decide(&owner, &call_id, &ApprovalDecision::Allow, None)
        .await?;
    assert_eq!(
        response.applied,
        Some(SettingsApplied {
            notification_kinds: PartApplied::Unavailable,
            approval_default: PartApplied::Applied,
        })
    );
    Ok(())
}

#[tokio::test]
async fn loosening_is_refused_before_anything_is_held() -> Result<()> {
    let (state, owner) = ledger("proposal-loosening").await?;
    let loosening = SettingsProposal {
        approval_default: Some(ProposedApprovalDefault::FollowRules),
        ..proposal()
    };
    let refused = propose(&state, &owner, &loosening).await;
    assert!(matches!(
        refused,
        Err(ProposalHoldError::Refused(ProposalRefusal::Loosening))
    ));
    let pending = state.decider.approvals().pending(&owner).await?;
    assert!(pending.approvals.is_empty());
    Ok(())
}

async fn decider_view_json(
    state: &Ledger,
    owner: &UserId,
    call_id: &CallId,
) -> Result<serde_json::Value> {
    let view = state.decider.approvals().view(owner, call_id).await?;
    Ok(serde_json::to_value(view)?)
}

#[tokio::test]
async fn an_ordinary_held_call_carries_no_proposal() -> Result<()> {
    let (state, owner) = ledger("proposal-ordinary").await?;
    let server = McpServerId::new(SERVER);
    let tool = systemprompt_identifiers::McpToolName::new("send_mail");
    let arguments = serde_json::to_value(proposal())?;
    let outcome = state
        .held
        .hold(HoldRequest {
            owner: &owner,
            server: &server,
            tool: &tool,
            arguments: &arguments,
            rule: "ask_before_mail",
            wait: Duration::ZERO,
            expiry: Duration::from_secs(900),
        })
        .await
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    let HoldOutcome::Pending(call_id) = outcome else {
        anyhow::bail!("an ordinary call is held, got {outcome:?}");
    };
    let view = state.decider.approvals().view(&owner, &call_id).await?;
    assert_eq!(view.proposal, None);
    let shown = decider_view_json(&state, &owner, &call_id).await?;
    assert!(shown.get("proposal").is_none());
    Ok(())
}

#[tokio::test]
async fn the_ledger_never_opens_a_hold_under_the_proposal_rule() -> Result<()> {
    let (state, owner) = ledger("proposal-forged-rule").await?;
    let server = McpServerId::new(SERVER);
    let tool = systemprompt_identifiers::McpToolName::new(PROPOSE_SETTINGS_CHANGE);
    let arguments = serde_json::to_value(proposal())?;
    let outcome = state
        .held
        .hold(HoldRequest {
            owner: &owner,
            server: &server,
            tool: &tool,
            arguments: &arguments,
            rule: PROPOSAL_RULE,
            wait: Duration::ZERO,
            expiry: Duration::from_secs(900),
        })
        .await
        .map_err(|error| anyhow::anyhow!(error.to_string()))?;
    assert!(matches!(outcome, HoldOutcome::Refused(_)));
    let pending = state.decider.approvals().pending(&owner).await?;
    assert!(pending.approvals.is_empty());
    Ok(())
}
