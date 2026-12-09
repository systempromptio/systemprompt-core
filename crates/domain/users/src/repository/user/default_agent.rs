//! A person's default agent (`user_default_agents`): read it, set it, clear it.
//!
//! No row reads as no default. The repository stores the name only; whether
//! the person may use the agent is the caller's check.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{AgentName, UserId};

use crate::error::Result;
use crate::repository::UserRepository;

impl UserRepository {
    pub async fn default_agent(&self, user_id: &UserId) -> Result<Option<AgentName>> {
        let stored = sqlx::query_scalar!(
            "SELECT agent_name FROM user_default_agents WHERE user_id = $1",
            user_id as _
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(stored.and_then(|name| {
            AgentName::try_new(&name)
                .inspect_err(|error| {
                    tracing::warn!(
                        user_id = %user_id,
                        error = %error,
                        "stored default agent unreadable, so the person has no default"
                    );
                })
                .ok()
        }))
    }

    pub async fn set_default_agent(&self, user_id: &UserId, agent: &AgentName) -> Result<()> {
        sqlx::query!(
            "INSERT INTO user_default_agents (user_id, agent_name, updated_at) VALUES ($1, $2, CURRENT_TIMESTAMP) ON CONFLICT (user_id) DO UPDATE SET agent_name = EXCLUDED.agent_name, updated_at = CURRENT_TIMESTAMP",
            user_id as _,
            agent.as_str()
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }

    pub async fn clear_default_agent(&self, user_id: &UserId) -> Result<()> {
        sqlx::query!(
            "DELETE FROM user_default_agents WHERE user_id = $1",
            user_id as _
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }
}
