//! User record field updates, role assignment, and anonymous-account cleanup.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{Duration, Utc};
use sqlx::{Postgres, Transaction};
use systemprompt_identifiers::UserId;

use super::operations::UpdateUserParams;
use crate::error::{Result, UserError};
use crate::models::{User, UserRole, UserRow, UserStatus, normalise_email};
use crate::repository::UserRepository;

impl UserRepository {
    pub async fn update_email(&self, id: &UserId, email: &str) -> Result<User> {
        let email = normalise_email(email);
        let row = sqlx::query_as!(
            UserRow,
            r#"
            UPDATE users
            SET email = $1, email_verified = false, updated_at = $2
            WHERE id = $3
            RETURNING id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                      roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            "#,
            email,
            Utc::now(),
            id as _
        )
        .fetch_optional(&*self.write_pool)
        .await?
        .map(User::try_from)
        .transpose()?
        .ok_or_else(|| UserError::NotFound(id.clone()))?;

        Ok(row)
    }

    pub async fn update_full_name(&self, id: &UserId, full_name: &str) -> Result<User> {
        let row = sqlx::query_as!(
            UserRow,
            r#"
            UPDATE users
            SET full_name = $1, updated_at = $2
            WHERE id = $3
            RETURNING id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                      roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            "#,
            full_name,
            Utc::now(),
            id as _
        )
        .fetch_optional(&*self.write_pool)
        .await?
        .map(User::try_from)
        .transpose()?
        .ok_or_else(|| UserError::NotFound(id.clone()))?;

        Ok(row)
    }

    pub async fn update_status(&self, id: &UserId, status: UserStatus) -> Result<User> {
        let row = sqlx::query_as!(
            UserRow,
            r#"
            UPDATE users
            SET status = $1, updated_at = $2
            WHERE id = $3
            RETURNING id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                      roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            "#,
            status.as_str(),
            Utc::now(),
            id as _
        )
        .fetch_optional(&*self.write_pool)
        .await?
        .map(User::try_from)
        .transpose()?
        .ok_or_else(|| UserError::NotFound(id.clone()))?;
        Ok(row)
    }

    pub async fn update_email_verified(&self, id: &UserId, verified: bool) -> Result<User> {
        let row = sqlx::query_as!(
            UserRow,
            r#"
            UPDATE users
            SET email_verified = $1, updated_at = $2
            WHERE id = $3
            RETURNING id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                      roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            "#,
            verified,
            Utc::now(),
            id as _
        )
        .fetch_optional(&*self.write_pool)
        .await?
        .map(User::try_from)
        .transpose()?
        .ok_or_else(|| UserError::NotFound(id.clone()))?;

        Ok(row)
    }

    pub async fn update_display_name(&self, id: &UserId, display_name: &str) -> Result<User> {
        let row = sqlx::query_as!(
            UserRow,
            r#"
            UPDATE users
            SET display_name = $1, updated_at = $2
            WHERE id = $3
            RETURNING id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                      roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            "#,
            display_name,
            Utc::now(),
            id as _
        )
        .fetch_optional(&*self.write_pool)
        .await?
        .map(User::try_from)
        .transpose()?
        .ok_or_else(|| UserError::NotFound(id.clone()))?;

        Ok(row)
    }

    pub async fn update_all_fields(
        &self,
        id: &UserId,
        params: UpdateUserParams<'_>,
    ) -> Result<User> {
        let email = normalise_email(params.email);
        let row = sqlx::query_as!(
            UserRow,
            r#"
            UPDATE users
            SET email = $1::text, email_verified = (email_verified AND email = $1::text),
                full_name = $2, display_name = $3, status = $4, updated_at = $5
            WHERE id = $6
            RETURNING id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                      roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            "#,
            email,
            params.full_name,
            params.display_name,
            params.status.as_str(),
            Utc::now(),
            id as _
        )
        .fetch_optional(&*self.write_pool)
        .await?
        .map(User::try_from)
        .transpose()?
        .ok_or_else(|| UserError::NotFound(id.clone()))?;
        Ok(row)
    }

    pub async fn assign_roles(&self, id: &UserId, roles: &[String]) -> Result<User> {
        let row = sqlx::query_as!(
            UserRow,
            r#"
            UPDATE users
            SET roles = $1, updated_at = $2
            WHERE id = $3
            RETURNING id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                      roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            "#,
            roles,
            Utc::now(),
            id as _
        )
        .fetch_optional(&*self.write_pool)
        .await?
        .map(User::try_from)
        .transpose()?
        .ok_or_else(|| UserError::NotFound(id.clone()))?;

        Ok(row)
    }

    pub async fn delete(
        &self,
        id: &UserId,
        plan: &systemprompt_extension::AdmittedPurge,
    ) -> Result<super::PurgeOutcome> {
        let mut tx = self.write_pool.begin().await?;
        if !Self::lock_unless_held(&mut tx, id).await? {
            return Err(UserError::NotFound(id.clone()));
        }
        let sessions = sqlx::query!("DELETE FROM user_sessions WHERE user_id = $1", id as _)
            .execute(&mut *tx)
            .await?;
        let mut removed = Self::purge_user_rows(&mut tx, id, plan).await?;
        removed.counts.insert(
            0,
            super::PurgeCount {
                owner: systemprompt_identifiers::ExtensionId::new(super::purge::USERS_OWNER),
                table: "user_sessions".to_owned(),
                rows: i64::try_from(sessions.rows_affected()).unwrap_or(i64::MAX),
                absent: false,
            },
        );
        let result = sqlx::query!(r#"DELETE FROM users WHERE id = $1"#, id as _)
            .execute(&mut *tx)
            .await?;

        if result.rows_affected() == 0 {
            return Err(UserError::NotFound(id.clone()));
        }

        tx.commit().await?;

        Ok(removed)
    }

    pub(super) async fn lock_unless_held(
        tx: &mut Transaction<'_, Postgres>,
        id: &UserId,
    ) -> Result<bool> {
        let held = sqlx::query_scalar!(
            "SELECT legal_hold FROM users WHERE id = $1 FOR UPDATE",
            id as _
        )
        .fetch_optional(&mut **tx)
        .await?;
        match held {
            None => Ok(false),
            Some(true) => Err(UserError::LegalHold(id.clone())),
            Some(false) => Ok(true),
        }
    }

    pub async fn cleanup_old_anonymous(&self, days: i32) -> Result<u64> {
        let mut tx = self.write_pool.begin().await?;
        let cutoff = Utc::now() - Duration::days(i64::from(days));
        let anonymous_role = UserRole::Anonymous.as_str();
        sqlx::query!("DELETE FROM user_sessions WHERE user_id IN (SELECT u.id FROM users u WHERE $1 = ANY(u.roles) AND u.created_at < $2 AND NOT u.legal_hold AND NOT EXISTS (SELECT 1 FROM user_sessions s WHERE s.user_id = u.id AND s.ended_at IS NULL))", anonymous_role, cutoff)
            .execute(&mut *tx)
            .await?;
        let result = sqlx::query!(
            r#"
            DELETE FROM users u
            WHERE $1 = ANY(u.roles)
              AND u.created_at < $2
              AND NOT u.legal_hold
              AND NOT EXISTS (
                  SELECT 1
                  FROM user_sessions s
                  WHERE s.user_id = u.id
                    AND s.ended_at IS NULL
              )
            "#,
            anonymous_role,
            cutoff
        )
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(result.rows_affected())
    }

    pub async fn count_old_anonymous(&self, days: i32) -> Result<i64> {
        let cutoff = Utc::now() - Duration::days(i64::from(days));
        let anonymous_role = UserRole::Anonymous.as_str();
        let count = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) as "count!"
            FROM users u
            WHERE $1 = ANY(u.roles)
              AND u.created_at < $2
              AND NOT u.legal_hold
              AND NOT EXISTS (
                  SELECT 1
                  FROM user_sessions s
                  WHERE s.user_id = u.id
                    AND s.ended_at IS NULL
              )
            "#,
            anonymous_role,
            cutoff
        )
        .fetch_one(&*self.write_pool)
        .await?;

        Ok(count)
    }
}
