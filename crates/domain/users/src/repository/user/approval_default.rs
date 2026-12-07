//! A person's approval default (`user_approval_defaults`): read it, set it.
//!
//! No row reads as follow the rules. A stored value this build cannot read
//! answers ask every time and is logged, so an unreadable value never
//! loosens the rules.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;
use systemprompt_traits::ApprovalDefault;

use crate::error::Result;
use crate::repository::UserRepository;

impl UserRepository {
    pub async fn approval_default(&self, user_id: &UserId) -> Result<ApprovalDefault> {
        let stored = sqlx::query_scalar!(
            "SELECT approval_default FROM user_approval_defaults WHERE user_id = $1",
            user_id as _
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(stored.map_or(ApprovalDefault::FollowRules, |value| {
            ApprovalDefault::parse(&value).unwrap_or_else(|| {
                tracing::warn!(
                    user_id = %user_id,
                    value = %value,
                    "stored approval default unreadable, so every call is asked about"
                );
                ApprovalDefault::AskEveryTime
            })
        }))
    }

    pub async fn set_approval_default(
        &self,
        user_id: &UserId,
        approval_default: ApprovalDefault,
    ) -> Result<()> {
        sqlx::query!(
            "INSERT INTO user_approval_defaults (user_id, approval_default, updated_at) VALUES ($1, $2, CURRENT_TIMESTAMP) ON CONFLICT (user_id) DO UPDATE SET approval_default = EXCLUDED.approval_default, updated_at = CURRENT_TIMESTAMP",
            user_id as _,
            approval_default.as_str()
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(())
    }
}
