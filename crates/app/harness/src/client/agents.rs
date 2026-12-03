//! [`Agents`]: the agents the instance's registry lists for the caller.
//!
//! The registry is read by every surface that names an agent (a chat, a run
//! form, a schedule form), so the machine stands on the signed-in context
//! alone and no feature admits it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_models::AgentCard;

use crate::client::core::{ClientContext, Fault, Phase, StateCell};

#[derive(Debug, Clone, PartialEq)]
pub struct AgentsState {
    pub phase: Phase,
    pub agents: Vec<AgentCard>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentsAction {
    Refresh,
}

#[derive(Debug, Clone)]
pub struct Agents {
    cell: StateCell<AgentsState>,
    context: ClientContext,
}

impl Agents {
    #[must_use]
    pub fn new(context: &ClientContext) -> Self {
        Self {
            cell: StateCell::new(AgentsState {
                phase: Phase::Loading,
                agents: Vec::new(),
                refreshed_at: None,
            }),
            context: context.clone(),
        }
    }

    #[must_use]
    pub fn state(&self) -> AgentsState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<AgentsState> {
        &self.cell
    }

    pub async fn act(&self, action: AgentsAction) {
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            AgentsAction::Refresh => match self.context.phone().list_agents().await {
                Ok(agents) => {
                    let now = self.context.now();
                    self.cell.update(|state| {
                        state.phase = Phase::loaded(!agents.is_empty());
                        state.agents = agents;
                        state.refreshed_at = Some(now);
                    });
                },
                Err(error) => {
                    let fault = self.context.fault(&error);
                    self.cell
                        .update(|state| state.phase = Phase::failed(fault, state.refreshed_at));
                },
            },
        }
    }
}
