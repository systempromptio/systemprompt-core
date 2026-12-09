//! What a `Remote` start chooses for its role beside the prompt: the agent
//! it runs, the model its prompts run on and the reasoning effort level they
//! take. A start that names no agent runs [`DEFAULT_AGENT`], the engine's
//! built-in default; [`PLAN_AGENT`] is the engine's built-in read-only one.
//!
//! A choice is vetted where it enters (a start, and a schedule's create or
//! edit): trimmed, and refused when it is longer than [`MAX_CHOICE_LEN`]
//! characters. A blank model is refused; a blank effort level is read as
//! none, the session's own. Nothing here checks a name against a catalogue:
//! the gateway resolves every prompt's model against its own and refuses one
//! it does not route, so a choice never widens what the role's credential
//! may reach.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{AgentName, ModelId};
use systemprompt_models::ai::EffortLevel;
use thiserror::Error;

pub const MAX_CHOICE_LEN: usize = 128;
pub const DEFAULT_AGENT: &str = "build";
pub const PLAN_AGENT: &str = "plan";

/// Why a start's choice was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ChoiceRefused {
    #[error("a model name must not be blank")]
    BlankModel,

    #[error("a {field} name is at most {MAX_CHOICE_LEN} characters")]
    TooLong { field: &'static str },
}

#[must_use]
pub fn chosen_agent(agent: Option<AgentName>) -> AgentName {
    agent.unwrap_or_else(|| AgentName::new(DEFAULT_AGENT))
}

pub fn vet_model(model: Option<ModelId>) -> Result<Option<ModelId>, ChoiceRefused> {
    model
        .map(|model| {
            let name = model.as_str().trim();
            if name.is_empty() {
                return Err(ChoiceRefused::BlankModel);
            }
            if name.chars().count() > MAX_CHOICE_LEN {
                return Err(ChoiceRefused::TooLong { field: "model" });
            }
            Ok(ModelId::new(name))
        })
        .transpose()
}

pub fn vet_effort(effort: Option<EffortLevel>) -> Result<Option<EffortLevel>, ChoiceRefused> {
    let Some(level) = effort.map(|level| EffortLevel::new(level.as_str())) else {
        return Ok(None);
    };
    if level.is_blank() {
        return Ok(None);
    }
    if level.as_str().chars().count() > MAX_CHOICE_LEN {
        return Err(ChoiceRefused::TooLong { field: "effort" });
    }
    Ok(Some(level))
}
