//! User lookup queries.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::UserId;

use crate::error::Result;
use crate::models::{User, UserRole, UserRow, UserStatus};
use crate::repository::UserRepository;

pub(crate) async fn active_user_row(
    pool: &sqlx::PgPool,
    user_id: &UserId,
) -> std::result::Result<Option<UserRow>, sqlx::Error> {
    let active_status = UserStatus::Active.as_str();
    sqlx::query_as!(
        UserRow,
        r#"
            SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                   roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            FROM users
            WHERE id = $1 AND status = $2
            "#,
        user_id as _,
        active_status
    )
    .fetch_optional(pool)
    .await
}

impl UserRepository {
    pub async fn find_by_id(&self, id: &UserId) -> Result<Option<User>> {
        let deleted_status = UserStatus::Deleted.as_str();
        let row = sqlx::query_as!(
            UserRow,
            r#"
            SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                   roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            FROM users
            WHERE id = $1 AND status != $2
            "#,
            id as _,
            deleted_status
        )
        .fetch_optional(&*self.pool)
        .await?
        .map(User::try_from)
        .transpose()?;

        Ok(row)
    }

    pub async fn find_by_ids(&self, ids: &[UserId]) -> Result<Vec<User>> {
        let deleted_status = UserStatus::Deleted.as_str();
        let rows = sqlx::query_as!(
            UserRow,
            r#"
            SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                   roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            FROM users
            WHERE id = ANY($1::text[]) AND status != $2
            "#,
            ids as _,
            deleted_status
        )
        .fetch_all(&*self.pool)
        .await?;
        rows.into_iter().map(User::try_from).collect()
    }

    pub async fn find_by_email(&self, email: &str) -> Result<Option<User>> {
        let email = crate::models::normalise_email(email);
        let deleted_status = UserStatus::Deleted.as_str();
        let row = sqlx::query_as!(
            UserRow,
            r#"
            SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                   roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            FROM users
            WHERE email = $1 AND status != $2
            "#,
            email,
            deleted_status
        )
        .fetch_optional(&*self.pool)
        .await?
        .map(User::try_from)
        .transpose()?;

        Ok(row)
    }

    pub async fn find_by_name(&self, name: &str) -> Result<Option<User>> {
        let deleted_status = UserStatus::Deleted.as_str();
        let row = sqlx::query_as!(
            UserRow,
            r#"
            SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                   roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            FROM users
            WHERE name = $1 AND status != $2
            ORDER BY created_at ASC
            LIMIT 1
            "#,
            name,
            deleted_status
        )
        .fetch_optional(&*self.pool)
        .await?
        .map(User::try_from)
        .transpose()?;

        Ok(row)
    }

    pub async fn list_by_reference_any_status(&self, reference: &str) -> Result<Vec<User>> {
        let archived_status = UserStatus::Deleted.as_str();
        sqlx::query_as!(
            UserRow,
            r#"
            SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                   roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            FROM users
            WHERE id = $1 OR email = $1 OR name = $1
            ORDER BY (id = $1) DESC, (status = $2) DESC, (email = $1) DESC, created_at ASC
            "#,
            reference,
            archived_status
        )
        .fetch_all(&*self.pool)
        .await?
        .into_iter()
        .map(User::try_from)
        .collect()
    }

    pub async fn list_by_role(&self, role: UserRole) -> Result<Vec<User>> {
        let deleted_status = UserStatus::Deleted.as_str();
        let rows = sqlx::query_as!(
            UserRow,
            r#"
            SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                   roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            FROM users
            WHERE $1 = ANY(roles) AND status != $2
            ORDER BY created_at DESC
            "#,
            role.as_str(),
            deleted_status
        )
        .fetch_all(&*self.pool)
        .await?
        .into_iter()
        .map(User::try_from)
        .collect::<Result<Vec<_>>>()?;

        Ok(rows)
    }

    pub async fn list_active_ids_with_role(&self, role: &str, limit: i64) -> Result<Vec<UserId>> {
        let active = UserStatus::Active.as_str();
        Ok(sqlx::query_scalar!(
            r#"SELECT id AS "id: UserId" FROM users
               WHERE roles @> ARRAY[$1]::TEXT[] AND status = $2
               ORDER BY id LIMIT $3"#,
            role,
            active,
            limit.max(1),
        )
        .fetch_all(&*self.pool)
        .await?)
    }

    pub async fn is_active_with_role(&self, user: &UserId, role: &str) -> Result<bool> {
        let active = UserStatus::Active.as_str();
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS(
                   SELECT 1 FROM users
                   WHERE id = $1 AND roles @> ARRAY[$2]::TEXT[] AND status = $3
               ) AS "exists!""#,
            user as _,
            role,
            active,
        )
        .fetch_one(&*self.pool)
        .await?)
    }

    pub async fn list_active_ids(&self, limit: i64) -> Result<Vec<UserId>> {
        let active = UserStatus::Active.as_str();
        Ok(sqlx::query_scalar!(
            r#"SELECT id AS "id: UserId" FROM users
               WHERE status = $1
               ORDER BY id LIMIT $2"#,
            active,
            limit.max(1),
        )
        .fetch_all(&*self.pool)
        .await?)
    }

    pub async fn find_first_user(&self) -> Result<Option<User>> {
        let deleted_status = UserStatus::Deleted.as_str();
        let row = sqlx::query_as!(
            UserRow,
            r#"
            SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                   roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            FROM users
            WHERE status != $1
            ORDER BY created_at ASC
            LIMIT 1
            "#,
            deleted_status
        )
        .fetch_optional(&*self.pool)
        .await?
        .map(User::try_from)
        .transpose()?;

        Ok(row)
    }

    pub async fn find_first_anonymous(&self) -> Result<Option<User>> {
        let deleted_status = UserStatus::Deleted.as_str();
        let anonymous_role = UserRole::Anonymous.as_str();
        let row = sqlx::query_as!(
            UserRow,
            r#"
            SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                   roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            FROM users
            WHERE status != $1
              AND $2 = ANY(roles)
            ORDER BY created_at ASC
            LIMIT 1
            "#,
            deleted_status,
            anonymous_role
        )
        .fetch_optional(&*self.pool)
        .await?
        .map(User::try_from)
        .transpose()?;

        Ok(row)
    }

    pub async fn find_first_admin(&self) -> Result<Option<User>> {
        let deleted_status = UserStatus::Deleted.as_str();
        let admin_role = UserRole::Admin.as_str();
        let row = sqlx::query_as!(
            UserRow,
            r#"
            SELECT id, name, email, full_name, display_name, status AS "status: crate::models::UserStatus", email_verified,
                   roles, avatar_url, is_bot, is_scanner, created_at, updated_at, account_kind
            FROM users
            WHERE $1 = ANY(roles) AND status != $2
            ORDER BY created_at ASC
            LIMIT 1
            "#,
            admin_role,
            deleted_status
        )
        .fetch_optional(&*self.pool)
        .await?
        .map(User::try_from)
        .transpose()?;

        Ok(row)
    }

    pub async fn find_authenticated_user(&self, user_id: &UserId) -> Result<Option<User>> {
        active_user_row(&self.pool, user_id)
            .await?
            .map(User::try_from)
            .transpose()
    }
}

impl UserRepository {
    pub async fn missing_ids(&self, candidates: &[UserId]) -> Result<Vec<UserId>> {
        let rows = sqlx::query_scalar!(
            r#"
            SELECT candidate AS "candidate!"
            FROM UNNEST($1::text[]) AS candidate
            WHERE NOT EXISTS (SELECT 1 FROM users WHERE users.id = candidate)
            "#,
            candidates as _
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(UserId::new).collect())
    }
}
