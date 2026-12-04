//! A session's governance as the inspector reads it: the rules in force with
//! the layer that sets each, and the governor's recent decisions for the
//! session, newest first, with their age.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::engine::CallId;

use systemprompt_identifiers::engine::SessionId;

use crate::session::rules::{Action, Rule};
use crate::session::time::{Ago, ago};

/// Where a rule, or the policy as a whole, comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PolicySource {
    Instance,
    Organisation,
    User,
    Project,
    Default,
}

/// What the governor ruled on one tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ruling {
    Allow,
    Deny { reason: String },
}

impl Ruling {
    #[must_use]
    pub const fn action(&self) -> Action {
        match self {
            Self::Allow => Action::Allow,
            Self::Deny { .. } => Action::Deny,
        }
    }
}

/// One decision the governor took, as the client keeps it.
///
/// It holds the session and call it was for, the tool, the subject it acted on
/// (a command, a path, a URL; empty when the input names none), the ruling and
/// when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionRecord {
    pub session: SessionId,
    pub call: CallId,
    pub tool: String,
    pub subject: String,
    pub ruling: Ruling,
    pub at: DateTime<Utc>,
}

/// One layer of rules in force for the session, in the order the layers
/// apply.
#[derive(Debug, Clone, Copy)]
pub struct RuleLayer<'a> {
    pub source: PolicySource,
    pub rules: &'a [Rule],
}

/// A rule in force for the session and the layer that sets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedRule {
    pub id: String,
    pub rule: Rule,
    pub source: PolicySource,
}

/// One decision for the session: the tool, its subject, the rule that
/// decided (the governor's ruling on this tool and subject), its source,
/// its age and, on a denial, the reason given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GovernorDecision {
    pub id: String,
    pub tool: String,
    pub subject: String,
    pub rule: Rule,
    pub source: PolicySource,
    pub ago: Ago,
    pub reason: Option<String>,
}

/// The last decision, as the live line says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastDecision {
    pub action: Action,
    pub tool: String,
    pub ago: Ago,
}

/// The rules in force for a session and the governor's decisions for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionGovernance {
    pub applied: Vec<AppliedRule>,
    pub decisions: Vec<GovernorDecision>,
    pub last: Option<LastDecision>,
}

fn applied(layers: &[RuleLayer<'_>]) -> Vec<AppliedRule> {
    layers
        .iter()
        .enumerate()
        .flat_map(|(layer, set)| {
            set.rules
                .iter()
                .enumerate()
                .map(move |(index, rule)| AppliedRule {
                    id: format!("{layer}.{index}"),
                    rule: rule.clone(),
                    source: set.source,
                })
        })
        .collect()
}

// Why: the governor is the instance's policy, so its ruling is read as a
// rule the instance sets on this tool and subject.
fn decision(record: &DecisionRecord, now: DateTime<Utc>) -> GovernorDecision {
    GovernorDecision {
        id: record.call.as_str().to_owned(),
        tool: record.tool.clone(),
        subject: record.subject.clone(),
        rule: Rule::new(
            record.tool.clone(),
            record.subject.clone(),
            record.ruling.action(),
        ),
        source: PolicySource::Instance,
        ago: ago(record.at, now),
        reason: match &record.ruling {
            Ruling::Allow => None,
            Ruling::Deny { reason } => Some(reason.clone()),
        },
    }
}

#[must_use]
pub fn session_governance(
    session: &SessionId,
    layers: &[RuleLayer<'_>],
    log: &[DecisionRecord],
    now: DateTime<Utc>,
) -> SessionGovernance {
    let mut records: Vec<&DecisionRecord> = log
        .iter()
        .filter(|record| &record.session == session)
        .collect();
    records.sort_by_key(|record| std::cmp::Reverse(record.at));
    let decisions: Vec<GovernorDecision> = records
        .into_iter()
        .map(|record| decision(record, now))
        .collect();
    let last = decisions.first().map(|d| LastDecision {
        action: d.rule.action,
        tool: d.tool.clone(),
        ago: d.ago,
    });
    SessionGovernance {
        applied: applied(layers),
        decisions,
        last,
    }
}
