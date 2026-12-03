//! [`AgentDirectory`]: the agents the instance's registry lists for the
//! caller.
//!
//! [`App::agents`] hands it out to anyone signed in, whichever feature
//! slices the build and the instance admit: a run form and a schedule form
//! name an agent where chat is not offered. The chat slice hands out the
//! same directory.
//!
//! An agent crosses with what a person chooses it by: its name,
//! description, version, provider, icon and documentation addresses, the
//! modes it takes and gives, and its skills. Its interface addresses,
//! security schemes and signatures are the transport's and stay here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_harness::client::agents::{Agents, AgentsAction, AgentsState};
use systemprompt_harness::client::core::ClientContext;
use systemprompt_identifiers::SkillId;
use systemprompt_models::a2a::{AgentCard, AgentProvider, AgentSkill};

use crate::app::App;
use crate::error::MobileError;
use crate::features::{self, FeaturePhase, FeatureWatch};

#[uniffi::remote(Record)]
pub struct AgentProvider {
    pub organization: String,
    pub url: String,
}

/// One skill an agent offers.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AgentSkillProfile {
    pub id: SkillId,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
    pub examples: Vec<String>,
    pub input_modes: Vec<String>,
    pub output_modes: Vec<String>,
}

/// One agent the caller may talk to.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AgentProfile {
    pub name: String,
    pub description: String,
    pub version: String,
    pub provider: Option<AgentProvider>,
    pub icon_url: Option<String>,
    pub documentation_url: Option<String>,
    pub default_input_modes: Vec<String>,
    pub default_output_modes: Vec<String>,
    pub skills: Vec<AgentSkillProfile>,
}

/// The agent directory's state.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AgentDirectorySnapshot {
    pub phase: FeaturePhase,
    pub agents: Vec<AgentProfile>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// Told every state the agent directory reports, on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait AgentDirectoryListener: Send + Sync {
    fn changed(&self, state: AgentDirectorySnapshot);
}

/// The agents the caller may talk to.
#[derive(Debug, uniffi::Object)]
pub struct AgentDirectory {
    machine: Agents,
}

impl AgentDirectory {
    pub(crate) fn build(context: &ClientContext) -> Arc<Self> {
        Arc::new(Self {
            machine: Agents::new(context),
        })
    }
}

#[uniffi::export]
impl App {
    pub fn agents(&self) -> Result<Arc<AgentDirectory>, MobileError> {
        let context = self.signed_in()?.context()?;
        Ok(AgentDirectory::build(features::live(&context)?))
    }
}

#[uniffi::export]
impl AgentDirectory {
    pub fn state(&self) -> AgentDirectorySnapshot {
        snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn AgentDirectoryListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.machine.cell().clone(), snapshot, move |state| {
            listener.changed(state);
        })
        .await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(AgentsAction::Refresh).await }).await
    }
}

fn snapshot(state: &AgentsState) -> AgentDirectorySnapshot {
    AgentDirectorySnapshot {
        phase: features::phase(&state.phase),
        agents: state.agents.iter().map(profile).collect(),
        refreshed_at: state.refreshed_at,
    }
}

pub(crate) fn profile(card: &AgentCard) -> AgentProfile {
    AgentProfile {
        name: card.name.clone(),
        description: card.description.clone(),
        version: card.version.clone(),
        provider: card.provider.clone(),
        icon_url: card.icon_url.clone(),
        documentation_url: card.documentation_url.clone(),
        default_input_modes: card.default_input_modes.clone(),
        default_output_modes: card.default_output_modes.clone(),
        skills: card.skills.iter().map(skill).collect(),
    }
}

fn skill(skill: &AgentSkill) -> AgentSkillProfile {
    AgentSkillProfile {
        id: skill.id.clone(),
        name: skill.name.clone(),
        description: skill.description.clone(),
        tags: skill.tags.clone(),
        examples: skill.examples.clone().unwrap_or_default(),
        input_modes: skill.input_modes.clone().unwrap_or_default(),
        output_modes: skill.output_modes.clone().unwrap_or_default(),
    }
}
