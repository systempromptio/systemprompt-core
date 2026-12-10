//! Inserting an API key and its scope bindings in one connection.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::UserId;

use super::CreateApiKeyParams;
use crate::error::Result;
use crate::models::{UserApiKey, UserApiKeyRow};

pub(super) async fn insert_api_key(
    conn: &mut PgConnection,
    params: &CreateApiKeyParams<'_>,
) -> Result<UserApiKey> {
    let row = sqlx::query_as!(
        UserApiKeyRow,
        r#"
        INSERT INTO user_api_keys
            (id, user_id, name, key_prefix, key_hash, expires_at,
             model_allowlist, budget_microdollars, max_requests, request_window_seconds,
             purpose, kind, issued_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
        RETURNING id, user_id as "user_id: UserId", name, key_prefix, key_hash,
                  created_at, last_used_at, expires_at, revoked_at,
                  model_allowlist, budget_microdollars, max_requests, request_window_seconds,
                  purpose, kind AS "kind: crate::models::ApiKeyKind", issued_by as "issued_by: UserId",
                  ARRAY[]::TEXT[] AS "scope_dimensions!", ARRAY[]::TEXT[] AS "scope_values!"
        "#,
        params.id as _,
        params.user_id as _,
        params.name,
        params.key_prefix,
        params.key_hash,
        params.expires_at,
        params.limits.model_allowlist.as_deref(),
        params.limits.budget_microdollars,
        params.limits.max_requests,
        params.limits.request_window_seconds,
        params.purpose,
        params.kind.as_str(),
        params.issued_by as _,
    )
    .fetch_one(&mut *conn)
    .await?;
    if !params.scopes.is_empty() {
        let dimensions: Vec<String> = params
            .scopes
            .iter()
            .map(|s| s.dimension.as_str().to_owned())
            .collect();
        let values: Vec<String> = params.scopes.iter().map(|s| s.value.clone()).collect();
        sqlx::query!(
            r#"
            INSERT INTO user_api_key_scopes (key_id, dimension, value)
            SELECT $1, t.dimension, t.value
            FROM UNNEST($2::text[], $3::text[]) AS t(dimension, value)
            "#,
            params.id as _,
            &dimensions,
            &values,
        )
        .execute(&mut *conn)
        .await?;
    }
    let mut key = UserApiKey::from(row);
    key.scopes = params.scopes.to_vec();
    Ok(key)
}
