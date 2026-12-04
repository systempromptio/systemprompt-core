//! The expiry sweep over `access_control_rules.valid_until`.
//!
//! The resolver's rule reads already skip a rule whose window has closed;
//! the sweep deletes those rows so the console and exports stop listing them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::AccessControlRepository;
use crate::authz::error::AuthzResult;

impl AccessControlRepository {
    pub async fn delete_expired_rules(&self) -> AuthzResult<usize> {
        let result = sqlx::query!(
            r#"DELETE FROM access_control_rules WHERE valid_until IS NOT NULL AND valid_until <= NOW()"#,
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(usize::try_from(result.rows_affected()).unwrap_or(usize::MAX))
    }
}
