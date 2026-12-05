//! RFC 7009 token revocation endpoint.
//!
//! An access token is acted on only after its signature, issuer, audience and
//! expiry verify, and a refresh token only after it resolves to a stored row.
//! Either way the token must belong to the caller (or the caller is an admin)
//! and, when the request authenticates a client, must have been issued to that
//! client. A token that fails any of these checks is left untouched and the
//! endpoint still answers 200, as RFC 7009 §2.2 requires for unknown tokens.
//!
//! A person's UI session is admitted both as the token to revoke (the `ui`
//! audience is verified alongside the configured ones) and as the caller. A UI
//! caller reaches only its own token family: the token must belong to the same
//! user and have been issued to the caller's own `client_id`; a refresh token
//! must also belong to the family that minted the caller's bearer, and an
//! access token must be the bearer itself. Being an admin widens nothing. When
//! a UI caller revokes a refresh token its whole family goes, so a rotation
//! still in flight leaves nothing behind, and the bearer it presented is ended
//! in the same call (RFC 7009 §2.1).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Form;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use systemprompt_identifiers::{AccessTokenId, ClientId, RefreshTokenId, UserId};
use systemprompt_models::RequestContext;
use systemprompt_models::auth::{JwtAudience, UserType};
use systemprompt_oauth::OAuthState;
use systemprompt_oauth::repository::OAuthRepository;
use systemprompt_oauth::services::validate_jwt_token;
use systemprompt_oauth::services::validation::{get_audit_user, validate_client_credentials};
use systemprompt_oauth_issuance::surface::IdentityConfigView;
use tracing::instrument;

use crate::http::oauth::extractors::OAuthRepo;
use crate::http::oauth::{OAuthHttpError, internal};

#[derive(Debug, Deserialize)]
pub struct RevokeRequest {
    pub token: String,
    pub token_type_hint: Option<String>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

struct Caller<'a> {
    bearer: &'a RequestContext,
    authenticating_client: Option<&'a ClientId>,
}

impl Caller<'_> {
    fn may_revoke(&self, owner: &UserId, issued_to: Option<&ClientId>) -> bool {
        let own = owner == self.bearer.user_id();
        if self.bearer.is_ui_session() {
            return own
                && self
                    .bearer
                    .client_id()
                    .is_some_and(|client| issued_to == Some(client));
        }
        own || self.bearer.user_type() == UserType::Admin
    }

    fn check_client(&self, issued_to: Option<&ClientId>) -> Result<(), OAuthHttpError> {
        if let (Some(caller), Some(issued)) = (self.authenticating_client, issued_to)
            && caller != issued
        {
            return Err(OAuthHttpError::invalid_request(
                "Token was not issued to the authenticating client",
            ));
        }
        Ok(())
    }
}

#[instrument(skip(state, config, req_ctx, request, repo))]
pub async fn handle_revoke(
    Extension(req_ctx): Extension<RequestContext>,
    State(config): State<Arc<IdentityConfigView>>,
    State(state): State<OAuthState>,
    OAuthRepo(repo): OAuthRepo,
    Form(request): Form<RevokeRequest>,
) -> Result<Response, OAuthHttpError> {
    let audit_user = get_audit_user(Some(&req_ctx.auth.actor.user_id)).map_err(|e| {
        internal::rejected(
            OAuthHttpError::invalid_request("Authenticated user required"),
            e,
        )
    })?;

    let client_id = match &request.client_id {
        Some(raw) => {
            let client_id = ClientId::try_new(raw.as_str()).map_err(|e| {
                OAuthHttpError::invalid_client("Malformed client_id").with_source(e)
            })?;
            validate_client_credentials(&repo, &client_id, request.client_secret.as_deref())
                .await?;
            Some(client_id)
        },
        None => None,
    };

    let caller = Caller {
        bearer: &req_ctx,
        authenticating_client: client_id.as_ref(),
    };

    match request.token_type_hint.as_deref() {
        Some("refresh_token") => {
            revoke_refresh_token(&state, &repo, &request.token, &caller).await?;
        },
        Some("access_token") => {
            revoke_access_token(&state, &config, &repo, &request.token, &caller).await?;
        },
        _ => {
            if !revoke_refresh_token(&state, &repo, &request.token, &caller).await? {
                revoke_access_token(&state, &config, &repo, &request.token, &caller).await?;
            }
        },
    }

    tracing::info!(
        token_hash = %hash_token(&request.token),
        token_type = %request.token_type_hint.as_deref().unwrap_or("not_specified"),
        client_id = ?request.client_id,
        revocation_reason = "user_request",
        revoked_by = %audit_user,
        "Token revocation processed"
    );

    Ok(StatusCode::OK.into_response())
}

async fn revoke_refresh_token(
    state: &OAuthState,
    repo: &OAuthRepository,
    token: &str,
    caller: &Caller<'_>,
) -> Result<bool, OAuthHttpError> {
    let Ok(token_id) = RefreshTokenId::try_new(token) else {
        return Ok(false);
    };
    let Some(holder) = repo.find_refresh_token_holder(&token_id).await? else {
        return Ok(false);
    };
    caller.check_client(Some(&holder.client_id))?;

    let in_family = !caller.bearer.is_ui_session()
        || repo
            .refresh_family_holds_session(&token_id, caller.bearer.session_id())
            .await?;
    if !in_family || !caller.may_revoke(&holder.user_id, Some(&holder.client_id)) {
        tracing::warn!(
            caller = %caller.bearer.user_id(),
            "Refused to revoke a refresh token outside the caller's reach"
        );
        return Ok(true);
    }

    if caller.bearer.is_ui_session() {
        repo.revoke_refresh_token_family_of(&token_id).await?;
        end_bearer(state, repo, caller.bearer).await?;
    } else {
        repo.revoke_refresh_token(&token_id).await?;
    }
    Ok(true)
}

async fn end_bearer(
    state: &OAuthState,
    repo: &OAuthRepository,
    bearer: &RequestContext,
) -> Result<(), OAuthHttpError> {
    if let (Some(jti), Some(exp)) = (bearer.jti(), bearer.token_exp()) {
        record_jti_revocation(repo, jti, bearer.user_id(), exp).await?;
    }
    state
        .session_provider()
        .revoke_session(bearer.session_id())
        .await
        .map_err(|e| internal::server_error("Failed to revoke session", e))
}

async fn revoke_access_token(
    state: &OAuthState,
    config: &IdentityConfigView,
    repo: &OAuthRepository,
    token: &str,
    caller: &Caller<'_>,
) -> Result<(), OAuthHttpError> {
    let audiences: Vec<JwtAudience> = config
        .jwt_audiences
        .iter()
        .cloned()
        .chain([JwtAudience::Ui])
        .collect();
    let claims = match validate_jwt_token(state.token_authority().as_ref(), token, &audiences) {
        Ok(claims) => claims,
        Err(e) => {
            tracing::debug!(error = %e, "Access token did not verify; nothing to revoke");
            return Ok(());
        },
    };
    let issued_to = claims.custom.client_id.as_ref();
    caller.check_client(issued_to)?;

    let owner = match UserId::try_new(&claims.registered.sub) {
        Ok(owner) => owner,
        Err(e) => {
            tracing::debug!(error = %e, "Access token subject is not a user id; nothing to revoke");
            return Ok(());
        },
    };
    let own_bearer = !caller.bearer.is_ui_session()
        || caller
            .bearer
            .jti()
            .is_some_and(|jti| jti.as_str() == claims.registered.jti);
    if !own_bearer || !caller.may_revoke(&owner, issued_to) {
        tracing::warn!(
            caller = %caller.bearer.user_id(),
            "Refused to revoke an access token outside the caller's reach"
        );
        return Ok(());
    }

    match AccessTokenId::try_new(&claims.registered.jti) {
        Ok(jti) => record_jti_revocation(repo, &jti, &owner, claims.registered.exp).await?,
        Err(e) => tracing::debug!(error = %e, "Access token has no jti; nothing to record"),
    }

    if let Some(session_id) = &claims.custom.session_id {
        state
            .session_provider()
            .revoke_session(session_id)
            .await
            .map_err(|e| internal::server_error("Failed to revoke session", e))?;
    }
    Ok(())
}

async fn record_jti_revocation(
    repo: &OAuthRepository,
    jti: &AccessTokenId,
    owner: &UserId,
    exp: i64,
) -> Result<(), OAuthHttpError> {
    let exp =
        chrono::DateTime::<chrono::Utc>::from_timestamp(exp, 0).unwrap_or_else(chrono::Utc::now);
    repo.revoke_jti(jti, owner, exp).await?;
    Ok(())
}

fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}
