//! Who reads the model catalogue (`/v1/models` and the gateway root).
//!
//! The catalogue names models and no account, and answers a caller that
//! presents no credential unless the profile sets
//! `security.anonymous_access.model_catalog` to `false`. It then wants the
//! credential inference wants: an API key or a token the gateway accepts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::HeaderMap;
use systemprompt_extension::router::ApiHttpError;
use systemprompt_identifiers::JwtToken;
use systemprompt_models::api::ApiError;
use systemprompt_models::auth::{API_KEY_PREFIX, DynRequestAuthenticator};
use systemprompt_models::execution::ContextExtractionError;
use systemprompt_security::extraction::extract_credential;

use crate::http::state::GatewayApiKeys;

/// The catalogue routes' caller check.
#[derive(Debug, Clone)]
pub struct CatalogAccess {
    pub open: bool,
    pub authenticator: DynRequestAuthenticator,
    pub api_keys: GatewayApiKeys,
}

impl CatalogAccess {
    pub async fn admit(&self, headers: &HeaderMap) -> Result<(), ApiHttpError> {
        if self.open {
            return Ok(());
        }
        let credential = extract_credential(headers).ok_or_else(|| {
            ApiHttpError::from(
                ApiError::unauthorized("Missing Authorization or x-api-key credential")
                    .with_error_key("missing_credential"),
            )
        })?;
        if !credential.starts_with(API_KEY_PREFIX) {
            return self
                .authenticator
                .decode_for_gateway(&JwtToken::new(credential))
                .await
                .map(|_caller| ())
                .map_err(refused);
        }
        let key = self.api_keys.verify(&credential).await.map_err(|error| {
            ApiHttpError::from(
                ApiError::service_unavailable("the credential could not be checked")
                    .with_source(error),
            )
        })?;
        let Some(key) = key else {
            return Err(ApiHttpError::from(
                ApiError::unauthorized("Invalid or revoked API key")
                    .with_error_key("invalid_credential"),
            ));
        };
        self.authenticator
            .load_user(&key.user_id, "gateway")
            .await
            .map(|_user| ())
            .map_err(refused)
    }
}

fn refused(error: ContextExtractionError) -> ApiHttpError {
    let api = if matches!(error, ContextExtractionError::DatabaseError { .. }) {
        ApiError::service_unavailable("the credential could not be checked")
    } else {
        ApiError::unauthorized("Gateway credential rejected").with_error_key("invalid_credential")
    };
    ApiHttpError::from(api.with_source(error))
}
