//! Aggregated OAuth repository orchestrating client, code, and token
//! operations.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod at_rest;
mod auth_code;
mod consent;
mod id_jag_replay;
mod jti_revocation;
mod last_used;
mod refresh_token;
mod scopes;
mod sso_replay;
mod sso_state;

pub use auth_code::{
    AuthCodeParams, AuthCodeRedemption, AuthCodeValidationResult, MintAuthCodeParams,
};
pub use consent::{CONSENT_TOKEN_TTL_SECS, ConsentBinding, REAUTH_MARKER_TTL_SECS, ReauthBinding};
pub use refresh_token::{RefreshTokenLineage, RefreshTokenParams};
pub use sso_replay::PostgresReplayGuard;
pub use sso_state::{SsoStateParams, SsoStateRow};

use super::{ClientOwnerScope, ClientRepository, CreateClientParams, UpdateClientParams};
use crate::error::{OauthError, OauthResult, ValidationError};
use crate::models::OAuthClient;
use crate::services::generate_client_secret;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Instant;
use systemprompt_database::DbPool;
use systemprompt_identifiers::ClientId;
use tracing::instrument;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct OAuthRepository {
    pool: Arc<PgPool>,
    write_pool: Arc<PgPool>,
    client_repo: ClientRepository,
    pepper: Arc<str>,
}

impl OAuthRepository {
    pub fn new(db: &DbPool, pepper: Arc<str>) -> Self {
        let pool = db.pool();
        let write_pool = db.write_pool();
        let client_repo = ClientRepository::new(db);
        Self {
            pool,
            write_pool,
            client_repo,
            pepper,
        }
    }

    pub fn pool_ref(&self) -> &PgPool {
        &self.pool
    }

    pub fn write_pool_ref(&self) -> &PgPool {
        &self.write_pool
    }

    #[instrument(skip(self, params), fields(client_id = %params.client_id, client_name = %params.client_name))]
    pub async fn create_client(&self, params: CreateClientParams) -> OauthResult<OAuthClient> {
        let start_time = Instant::now();

        tracing::info!("Creating OAuth client");

        let client_repo = &self.client_repo;
        let client_id = params.client_id.clone();
        let client_name = params.client_name.clone();
        let scopes = params.scopes.clone();
        let redirect_uris = params.redirect_uris.clone();

        let client = client_repo.create(params).await?;
        let duration = start_time.elapsed();

        tracing::info!(
            client_id = %client_id,
            client_name = %client_name,
            scopes = ?scopes,
            redirect_uris = ?redirect_uris,
            created_in_ms = duration.as_millis(),
            "OAuth client created"
        );

        if duration.as_millis() > 500 {
            tracing::warn!(
                client_id = %client_id,
                duration_ms = duration.as_millis(),
                "Slow OAuth client creation"
            );
        }

        Ok(client)
    }

    pub async fn list_clients(&self) -> OauthResult<Vec<OAuthClient>> {
        let client_repo = &self.client_repo;
        client_repo.list().await
    }

    pub async fn list_clients_paginated(
        &self,
        scope: &ClientOwnerScope,
        limit: i32,
        offset: i32,
    ) -> OauthResult<Vec<OAuthClient>> {
        self.client_repo.list_paginated(scope, limit, offset).await
    }

    pub async fn count_clients(&self, scope: &ClientOwnerScope) -> OauthResult<i64> {
        self.client_repo.count(scope).await
    }

    pub async fn find_client_by_id(
        &self,
        client_id: &ClientId,
    ) -> OauthResult<Option<OAuthClient>> {
        let client_repo = &self.client_repo;
        client_repo.find_by_client_id(client_id).await
    }

    pub async fn is_person_ui_client(&self, client_id: &ClientId) -> OauthResult<bool> {
        self.client_repo.is_person_ui(client_id).await
    }

    pub async fn is_first_party_web_client(&self, client_id: &ClientId) -> OauthResult<bool> {
        if *client_id == ClientId::web() {
            return Ok(true);
        }
        self.client_repo.is_first_party_web(client_id).await
    }

    pub async fn find_registration_token_hash(
        &self,
        client_id: &ClientId,
    ) -> OauthResult<Option<String>> {
        self.client_repo
            .find_registration_token_hash(client_id)
            .await
    }

    pub async fn update_client(
        &self,
        client_id: &ClientId,
        name: Option<&str>,
        redirect_uris: Option<&[String]>,
        scopes: Option<&[String]>,
    ) -> OauthResult<OAuthClient> {
        let updated_name = match name {
            Some(n) if !n.is_empty() => n.to_owned(),
            _ => {
                return Err(OauthError::Validation(ValidationError::Rejected {
                    reason: "Client name is required for update",
                }));
            },
        };

        let updated_redirect_uris =
            redirect_uris
                .filter(|uris| !uris.is_empty())
                .ok_or_else(|| {
                    OauthError::Validation(ValidationError::Rejected {
                        reason: "At least one redirect URI required",
                    })
                })?;

        let updated_scopes = scopes.filter(|s| !s.is_empty()).ok_or_else(|| {
            OauthError::Validation(ValidationError::Rejected {
                reason: "At least one scope required",
            })
        })?;

        let client = self.find_client_by_id(client_id).await?.ok_or_else(|| {
            OauthError::Validation(ValidationError::Rejected {
                reason: "Client not found",
            })
        })?;

        let client_repo = &self.client_repo;
        let params = UpdateClientParams {
            client_id: client_id.clone(),
            client_name: updated_name,
            redirect_uris: updated_redirect_uris.to_vec(),
            grant_types: Some(client.grant_types.clone()),
            response_types: Some(client.response_types.clone()),
            scopes: updated_scopes.to_vec(),
            token_endpoint_auth_method: Some(client.token_endpoint_auth_method.clone()),
            client_uri: client.client_uri.clone(),
            logo_uri: client.logo_uri.clone(),
            contacts: client.contacts.clone(),
        };
        let updated = client_repo.update(params).await?;

        updated.ok_or_else(|| {
            OauthError::Validation(ValidationError::Rejected {
                reason: "Client not found",
            })
        })
    }

    pub async fn update_client_secret(
        &self,
        client_id: &ClientId,
        client_secret_hash: &str,
    ) -> OauthResult<Option<OAuthClient>> {
        self.client_repo
            .update_secret(client_id, client_secret_hash)
            .await
    }

    pub async fn delete_client(&self, client_id: &ClientId) -> OauthResult<bool> {
        let client_repo = &self.client_repo;
        let rows_affected = client_repo.delete(client_id).await?;
        Ok(rows_affected > 0)
    }

    #[must_use]
    pub fn generate_client_secret() -> String {
        generate_client_secret()
    }

    #[must_use]
    pub fn generate_client_id() -> String {
        format!("client_{}", Uuid::new_v4().simple())
    }
}
