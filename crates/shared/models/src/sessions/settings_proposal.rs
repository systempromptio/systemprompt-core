//! An agent's proposal to change the settings of the person it runs for,
//! and what applying it changed.
//!
//! The `propose_settings_change` tool takes a [`SettingsProposal`]: kinds of
//! notification to switch on or off, topics to follow or unfollow, optionally
//! the approval default, and the reason shown to the person. The only
//! approval default an agent may propose is `ask_every_time`; a proposal to
//! loosen it to `follow_rules` is refused ([`ProposalRefusal::Loosening`]),
//! as is an empty proposal and one without a reason. Topics are refused
//! ([`ProposalRefusal::TopicsUnavailable`]) because no topic subscription
//! service is reachable from the approvals that apply a proposal. The
//! proposal names no person: its subject is the held call's requester.
//!
//! A kind is switched off by one of the person's own notification rules that
//! matches only that kind and mutes it ([`kind_mute_rule`]). Its id is
//! reserved: the `UUIDv5`, in the URL namespace
//! (`6ba7b811-9dad-11d1-80b4-00c04fd430c8`), of the name
//! `urn:notification-kind-switch:<kind>` ([`kind_switch_rule_id`]). Switching
//! a kind on removes that rule and nothing else; switching it off writes it.
//! The person's other rules are left as they are: the change is the set of
//! reserved ids to clear and the mute rules to write
//! ([`kind_switch_changes`]), never a rewrite of the whole list
//! ([`with_kind_switches`] gives the resulting list for a client that holds
//! it).
//!
//! The rule prefixes `settings_proposal:` and `approval_default:` are
//! reserved for core's own holds ([`RESERVED_HOLD_RULE_PREFIXES`]): a
//! governance rule may not be named with either.
//!
//! [`SettingsApplied`] says, part by part, what confirming the proposal
//! changed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::NotificationRuleId;
use uuid::Uuid;

use crate::notifications::{NotificationKind, RuleAction, RuleDecl, RuleMatch};

pub const PROPOSE_SETTINGS_CHANGE: &str = "propose_settings_change";

pub const KIND_SWITCH_RULE_NAME_PREFIX: &str = "urn:notification-kind-switch:";

pub const MAX_PROPOSAL_REASON_CHARS: usize = 500;

pub const SETTINGS_PROPOSAL_RULE_PREFIX: &str = "settings_proposal:";

pub const APPROVAL_DEFAULT_RULE_PREFIX: &str = "approval_default:";

pub const RESERVED_HOLD_RULE_PREFIXES: [&str; 2] =
    [SETTINGS_PROPOSAL_RULE_PREFIX, APPROVAL_DEFAULT_RULE_PREFIX];

#[must_use]
pub fn is_reserved_hold_rule(rule: &str) -> bool {
    RESERVED_HOLD_RULE_PREFIXES
        .iter()
        .any(|prefix| rule.starts_with(prefix.trim_end_matches(':')))
}

/// One kind of notification to switch on or off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KindSwitch {
    #[schemars(description = "The notification kind, for example document.shared.")]
    pub kind: String,
    #[schemars(description = "true to receive this kind, false to mute it.")]
    pub on: bool,
}

/// One topic to follow or unfollow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TopicFollow {
    pub topic: String,
    pub follow: bool,
}

/// The approval default a proposal names; only `AskEveryTime` is accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProposedApprovalDefault {
    AskEveryTime,
    FollowRules,
}

/// The arguments of `propose_settings_change`, recorded on the held call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsProposal {
    #[serde(default)]
    #[schemars(description = "Notification kinds to switch on or off.")]
    pub notification_kinds: Vec<KindSwitch>,
    #[serde(default)]
    #[schemars(description = "Topics to follow or unfollow.")]
    pub topics: Vec<TopicFollow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(description = "Only ask_every_time is accepted.")]
    pub approval_default: Option<ProposedApprovalDefault>,
    #[schemars(description = "Why, in one or two sentences shown to the person.")]
    pub reason: String,
}

/// Why a proposal is refused before anything is held.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProposalRefusal {
    #[error("the proposal changes nothing: name a notification kind or the approval default")]
    Empty,
    #[error("a proposal needs a reason to show the person")]
    MissingReason,
    #[error("the reason is longer than {MAX_PROPOSAL_REASON_CHARS} characters")]
    ReasonTooLong,
    #[error(
        "an agent may only propose ask_every_time; loosening the approval default to \
         follow_rules is refused"
    )]
    Loosening,
    #[error("following or unfollowing topics cannot be proposed on this server")]
    TopicsUnavailable,
    #[error("{kind:?} is not a notification kind: {reason}")]
    InvalidKind { kind: String, reason: String },
    #[error("notification kind {0:?} is named more than once")]
    DuplicateKind(String),
}

impl SettingsProposal {
    pub fn validate(&self) -> Result<(), ProposalRefusal> {
        if self.notification_kinds.is_empty()
            && self.topics.is_empty()
            && self.approval_default.is_none()
        {
            return Err(ProposalRefusal::Empty);
        }
        let reason = self.reason.trim();
        if reason.is_empty() {
            return Err(ProposalRefusal::MissingReason);
        }
        if reason.chars().count() > MAX_PROPOSAL_REASON_CHARS {
            return Err(ProposalRefusal::ReasonTooLong);
        }
        if self.approval_default == Some(ProposedApprovalDefault::FollowRules) {
            return Err(ProposalRefusal::Loosening);
        }
        if !self.topics.is_empty() {
            return Err(ProposalRefusal::TopicsUnavailable);
        }
        let mut seen = HashSet::new();
        for switch in &self.notification_kinds {
            if let Err(error) = NotificationKind::new(switch.kind.clone()) {
                return Err(ProposalRefusal::InvalidKind {
                    kind: switch.kind.clone(),
                    reason: error.reason.to_owned(),
                });
            }
            if !seen.insert(switch.kind.as_str()) {
                return Err(ProposalRefusal::DuplicateKind(switch.kind.clone()));
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn kind_switches(&self) -> Vec<(NotificationKind, bool)> {
        self.notification_kinds
            .iter()
            .filter_map(|switch| {
                NotificationKind::new(switch.kind.clone())
                    .ok()
                    .map(|kind| (kind, switch.on))
            })
            .collect()
    }
}

#[must_use]
pub fn kind_switch_rule_id(kind: &NotificationKind) -> NotificationRuleId {
    let name = format!("{KIND_SWITCH_RULE_NAME_PREFIX}{}", kind.as_str());
    NotificationRuleId::from_uuid(Uuid::new_v5(&Uuid::NAMESPACE_URL, name.as_bytes()))
}

#[must_use]
pub fn kind_mute_rule(kind: &NotificationKind) -> RuleDecl {
    RuleDecl {
        id: kind_switch_rule_id(kind),
        name: format!("{KIND_SWITCH_RULE_NAME_PREFIX}{}", kind.as_str()),
        priority: 0,
        r#match: RuleMatch {
            kinds: vec![kind.as_str().to_owned()],
            ..RuleMatch::default()
        },
        action: RuleAction {
            mute: true,
            ..RuleAction::default()
        },
    }
}

#[must_use]
pub fn with_kind_switches(
    rules: Vec<RuleDecl>,
    switches: &[(NotificationKind, bool)],
) -> Vec<RuleDecl> {
    let reserved: HashSet<NotificationRuleId> = switches
        .iter()
        .map(|(kind, _)| kind_switch_rule_id(kind))
        .collect();
    let mut rules: Vec<RuleDecl> = rules
        .into_iter()
        .filter(|rule| !reserved.contains(&rule.id))
        .collect();
    rules.extend(
        switches
            .iter()
            .filter(|(_, on)| !on)
            .map(|(kind, _)| kind_mute_rule(kind)),
    );
    rules
}

#[must_use]
pub fn kind_switch_changes(
    switches: &[(NotificationKind, bool)],
) -> (Vec<NotificationRuleId>, Vec<RuleDecl>) {
    let clear = switches
        .iter()
        .map(|(kind, _)| kind_switch_rule_id(kind))
        .collect();
    let mute = switches
        .iter()
        .filter(|(_, on)| !on)
        .map(|(kind, _)| kind_mute_rule(kind))
        .collect();
    (clear, mute)
}

/// What applying one part of a confirmed proposal did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartApplied {
    NotProposed,
    Applied,
    Unavailable,
    Failed,
}

/// What confirming a settings proposal changed, part by part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsApplied {
    pub notification_kinds: PartApplied,
    pub approval_default: PartApplied,
}

impl SettingsApplied {
    #[must_use]
    pub const fn unreadable() -> Self {
        Self {
            notification_kinds: PartApplied::Failed,
            approval_default: PartApplied::Failed,
        }
    }

    #[must_use]
    pub const fn complete(&self) -> bool {
        matches!(
            self.notification_kinds,
            PartApplied::NotProposed | PartApplied::Applied
        ) && matches!(
            self.approval_default,
            PartApplied::NotProposed | PartApplied::Applied
        )
    }
}
