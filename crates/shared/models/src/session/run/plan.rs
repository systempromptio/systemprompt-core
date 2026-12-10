//! A plan a planning agent presents for a decision, and the decision.
//!
//! The plan travels on the one question that asks about it
//! ([`super::Question::plan`]), so every client that answers questions can
//! answer it: a client that knows plans draws the plan, an older one the
//! question's two options and its free text. [`PlanDecision`] reads the
//! answers, writes what the model is told and reads that back, so a stored or
//! streamed call says how its plan was settled.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::{Question, QuestionOption};

/// The tool a planning agent presents its plan with.
pub const PLAN_TOOL: &str = "plan_present";

const ACCEPT: &str = "Accept plan";
const KEEP: &str = "Keep planning";
const ACCEPTED: &str = "The user accepted the plan.";
const CHANGES: &str = "The user asked for changes to the plan. Revise it and call plan_present again with the whole plan; if they asked something, answer it first.\n\nWhat they said:\n\n";

/// A plan as it is presented: a short title and the plan itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanProposal {
    pub title: String,
    #[serde(rename = "plan")]
    pub markdown: String,
}

impl PlanProposal {
    #[must_use]
    pub fn question(&self) -> Question {
        let option = |label: &str, description: &str| QuestionOption {
            label: label.to_owned(),
            description: description.to_owned(),
        };
        Question {
            question: format!("Accept the plan \"{}\"?", self.title),
            header: "Plan".to_owned(),
            options: vec![
                option(ACCEPT, "Carry the plan out"),
                option(KEEP, "Change nothing yet"),
            ],
            multiple: false,
            free_text: true,
            plan: Some(self.clone()),
        }
    }
}

/// What the person decided about a plan: carry it out, change it as they
/// said, or neither, which leaves the session planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanDecision {
    Accepted,
    Changes(String),
    Kept,
}

impl PlanDecision {
    // Why: words beside a chosen option are always read as changes, so an
    // answer that says anything more than yes never starts the work.
    #[must_use]
    pub fn from_answers(answers: &[Vec<String>]) -> Self {
        let said: Vec<&str> = answers
            .iter()
            .flatten()
            .map(|answer| answer.trim())
            .filter(|answer| !answer.is_empty())
            .collect();
        let words: Vec<&str> = said
            .iter()
            .copied()
            .filter(|answer| *answer != ACCEPT && *answer != KEEP)
            .collect();
        if !words.is_empty() {
            return Self::Changes(words.join("\n"));
        }
        if said.contains(&ACCEPT) && !said.contains(&KEEP) {
            Self::Accepted
        } else {
            Self::Kept
        }
    }

    #[must_use]
    pub fn answers(&self) -> Vec<Vec<String>> {
        let answer = match self {
            Self::Accepted => ACCEPT,
            Self::Changes(words) => words.as_str(),
            Self::Kept => KEEP,
        };
        vec![vec![answer.to_owned()]]
    }

    #[must_use]
    pub fn output(&self) -> Option<String> {
        match self {
            Self::Accepted => Some(ACCEPTED.to_owned()),
            Self::Changes(words) => Some(format!("{CHANGES}{words}")),
            Self::Kept => None,
        }
    }

    #[must_use]
    pub fn from_output(output: &str) -> Option<Self> {
        if output == ACCEPTED {
            return Some(Self::Accepted);
        }
        output
            .strip_prefix(CHANGES)
            .map(|words| Self::Changes(words.to_owned()))
    }
}
