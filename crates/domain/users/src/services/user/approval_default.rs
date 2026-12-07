//! The caller's approval default, read and set through the user service.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;
use systemprompt_traits::ApprovalDefault;

use super::UserService;
use crate::error::Result;

impl UserService {
    pub async fn approval_default(&self, user_id: &UserId) -> Result<ApprovalDefault> {
        self.repository.approval_default(user_id).await
    }

    pub async fn set_approval_default(
        &self,
        user_id: &UserId,
        approval_default: ApprovalDefault,
    ) -> Result<ApprovalDefault> {
        self.repository
            .set_approval_default(user_id, approval_default)
            .await?;
        Ok(approval_default)
    }
}
