//! A steered message as the engine's prompt: the agent it runs as, the agent
//! the session continues as once a plan is accepted, and the tools it loads.
//!
//! A message that names an agent runs as it. One that names none runs as the
//! run's agent, except that a run that began as the engine's `plan` agent
//! names none for it, so the engine uses the session's remembered agent and an
//! accepted plan is not planned again. A message's `resume_agent` wins over
//! the run's.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_engine::prompt::agents;
use systemprompt_engine::run::PromptInput;
use systemprompt_identifiers::AgentName;
use systemprompt_models::session::run::Delivery;

pub(crate) struct Steered {
    pub(crate) text: String,
    pub(crate) activate: Vec<String>,
    pub(crate) agent: Option<AgentName>,
    pub(crate) resume_agent: Option<AgentName>,
}

impl Steered {
    pub(crate) const fn plain(text: String) -> Self {
        Self {
            text,
            activate: Vec::new(),
            agent: None,
            resume_agent: None,
        }
    }

    pub(crate) fn into_input(self, template: &PromptInput, delivery: Delivery) -> PromptInput {
        PromptInput {
            text: self.text,
            delivery,
            activate: [template.activate.clone(), self.activate].concat(),
            agent: steered_agent(template, self.agent),
            resume_agent: steered_resume_agent(template, self.resume_agent),
            ..template.clone()
        }
    }
}

#[must_use]
pub fn steered_name(run: Option<&str>, agent: Option<AgentName>) -> Option<String> {
    agent.map_or_else(
        || {
            run.filter(|run| *run != agents::PLAN.name)
                .map(str::to_owned)
        },
        |agent| Some(agent.as_str().to_owned()),
    )
}

#[must_use]
pub fn steered_agent(template: &PromptInput, agent: Option<AgentName>) -> Option<String> {
    steered_name(template.agent.as_deref(), agent)
}

#[must_use]
pub fn steered_resume_agent(
    template: &PromptInput,
    resume_agent: Option<AgentName>,
) -> Option<String> {
    resume_agent
        .map(|agent| agent.as_str().to_owned())
        .or_else(|| template.resume_agent.clone())
}
