//! The caller's default agent, read, set and cleared through the user service.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{AgentName, UserId};

use super::UserService;
use crate::error::Result;

impl UserService {
    pub async fn default_agent(&self, user_id: &UserId) -> Result<Option<AgentName>> {
        self.repository.default_agent(user_id).await
    }

    pub async fn set_default_agent(&self, user_id: &UserId, agent: &AgentName) -> Result<()> {
        self.repository.set_default_agent(user_id, agent).await
    }

    pub async fn clear_default_agent(&self, user_id: &UserId) -> Result<()> {
        self.repository.clear_default_agent(user_id).await
    }
}
