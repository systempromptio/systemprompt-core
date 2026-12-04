//! Subject-token validation for token exchange.
//!
//! Resolves the `subject_token` to a verified identity, routing self-issued
//! tokens through the local signing authority and federated tokens through the
//! issuer's JWKS. The `iss` peeked from the unsigned payload only selects the
//! verification path; issuer and signature are re-validated downstream.
//!
//! A subject token that carries a `purpose` claim is refused `invalid_grant`
//! on both paths: a purpose-bound token (a remote role's, an agent run's) is
//! good only for what its issuer bound it to, and the token an exchange mints
//! carries no purpose and a session of its own, so no revocation of that
//! purpose would reach it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use crate::surface::IdentityConfigView;
use jsonwebtoken::{Validation, decode, decode_header};
use systemprompt_manifest::profile::TrustedIssuer;
use systemprompt_models::auth::{ActClaim, JwtAudience, JwtClaims, Permission, TokenInteraction};
use systemprompt_oauth::services::EnterprisePrincipal;
use systemprompt_security::jwt::reject_critical_header;
use systemprompt_security::keys::{JwksClient, SigningKeys};

use super::{ACCESS_TOKEN_TYPE, ID_TOKEN_TYPE, JWT_TOKEN_TYPE};
use crate::{IssuanceError, IssuanceResult};

#[derive(serde::Deserialize)]
struct IssOnly {
    iss: String,
}

#[derive(Debug)]
pub struct SubjectIdentity {
    pub scope: Vec<Permission>,
    pub prior_act: Option<ActClaim>,
    pub interaction: Option<TokenInteraction>,
    pub principal: Option<EnterprisePrincipal>,
    pub bound_resource: Option<String>,
}

pub async fn validate_subject_token(
    keys: &SigningKeys,
    token: &str,
    token_type: &str,
    global: &IdentityConfigView,
    jwks: &JwksCache,
) -> IssuanceResult<SubjectIdentity> {
    if !matches!(
        token_type,
        ACCESS_TOKEN_TYPE | ID_TOKEN_TYPE | JWT_TOKEN_TYPE
    ) {
        return Err(IssuanceError::InvalidRequest {
            field: "subject_token_type".to_owned(),
            message: format!("unsupported subject_token_type '{token_type}'"),
        });
    }

    let header = decode_header(token)
        .map_err(|e| IssuanceError::malformed("subject_token", "malformed JWT header", e))?;

    reject_critical_header(&header)
        .map_err(|e| IssuanceError::malformed("subject_token", "unsupported crit header", e))?;

    let declared_iss = peek_issuer(token)?;

    if declared_iss == global.jwt_issuer {
        return validate_self_issued(keys, token, &header, global);
    }

    let trusted = global
        .trusted_issuers
        .iter()
        .find(|t| t.issuer == declared_iss)
        .ok_or_else(|| IssuanceError::InvalidRequest {
            field: "subject_token".to_owned(),
            message: format!("issuer '{declared_iss}' is not trusted"),
        })?;

    let kid = header.kid.ok_or_else(|| IssuanceError::InvalidRequest {
        field: "subject_token".to_owned(),
        message: "trusted-issuer token must carry a kid header".to_owned(),
    })?;

    let jwk = jwks
        .client_for(trusted)
        .fetch_at(&trusted.issuer, &trusted.jwks_uri, &kid)
        .await
        .map_err(|e| IssuanceError::malformed("subject_token", "JWKS resolution failed", e))?;

    if header.alg != jwk.algorithm() {
        return Err(IssuanceError::InvalidRequest {
            field: "subject_token".to_owned(),
            message: format!("algorithm {:?} does not match the issuer key", header.alg),
        });
    }
    let decoding_key = jwk.decoding_key().map_err(|e| {
        IssuanceError::malformed("subject_token", "invalid key components in JWK", e)
    })?;

    let mut validation = Validation::new(jwk.algorithm());
    validation.set_issuer(&[&trusted.issuer]);
    validation.set_audience(&[&trusted.audience]);
    validation.set_required_spec_claims(&REQUIRED_CLAIMS);

    let data = decode::<JwtClaims>(token, &decoding_key, &validation).map_err(|e| {
        IssuanceError::malformed(
            "subject_token",
            "subject token signature/claims rejected",
            e,
        )
    })?;
    refuse_purpose_bound(&data.claims)?;

    Ok(SubjectIdentity {
        scope: data.claims.custom.scope,
        prior_act: data.claims.custom.act,
        interaction: None,
        principal: None,
        bound_resource: None,
    })
}

pub fn peek_issuer(token: &str) -> IssuanceResult<String> {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    let mut parts = token.split('.');
    let _header = parts.next();
    let payload = parts.next().ok_or_else(|| IssuanceError::InvalidRequest {
        field: "subject_token".to_owned(),
        message: "subject_token is not a JWT".to_owned(),
    })?;
    let bytes = URL_SAFE_NO_PAD.decode(payload).map_err(|e| {
        IssuanceError::malformed("subject_token", "subject_token payload is not base64url", e)
    })?;
    let parsed: IssOnly = serde_json::from_slice(&bytes).map_err(|e| {
        IssuanceError::malformed("subject_token", "subject_token payload missing iss", e)
    })?;
    Ok(parsed.iss)
}

fn validate_self_issued(
    keys: &SigningKeys,
    token: &str,
    header: &jsonwebtoken::Header,
    global: &IdentityConfigView,
) -> IssuanceResult<SubjectIdentity> {
    let kid = header
        .kid
        .as_deref()
        .ok_or_else(|| IssuanceError::InvalidGrant {
            reason: "subject_token missing `kid` header".to_owned(),
        })?;
    let (key, algorithm) = keys
        .key_for_kid(kid)
        .ok_or_else(|| IssuanceError::InvalidGrant {
            reason: format!("unknown `kid` `{kid}`"),
        })?;
    if header.alg != algorithm.jwt() {
        return Err(IssuanceError::InvalidGrant {
            reason: format!(
                "subject_token must be signed with {}, the algorithm of key `{kid}`",
                algorithm.as_str()
            ),
        });
    }

    let mut validation = Validation::new(algorithm.jwt());
    validation.set_issuer(&[&global.jwt_issuer]);
    let aud_strs: Vec<&str> = global
        .jwt_audiences
        .iter()
        .map(JwtAudience::as_str)
        .collect();
    validation.set_audience(&aud_strs);
    validation.set_required_spec_claims(&REQUIRED_CLAIMS);
    let data = decode::<JwtClaims>(token, key, &validation)
        .map_err(|e| IssuanceError::rejected_grant("subject_token rejected", e))?;
    refuse_purpose_bound(&data.claims)?;
    Ok(SubjectIdentity {
        scope: data.claims.custom.scope,
        prior_act: data.claims.custom.act,
        interaction: data.claims.custom.interaction,
        principal: None,
        bound_resource: None,
    })
}

fn refuse_purpose_bound(claims: &JwtClaims) -> IssuanceResult<()> {
    claims.custom.purpose.as_deref().map_or(Ok(()), |purpose| {
        Err(IssuanceError::InvalidGrant {
            reason: format!("a subject_token bound to purpose `{purpose}` cannot be exchanged"),
        })
    })
}

// Why: RFC 7519 §4.1: `jsonwebtoken` checks `iss` and `aud` only when the token
// carries them, so both are required outright for every subject token.
pub const REQUIRED_CLAIMS: [&str; 3] = ["exp", "iss", "aud"];

type IssuerHosts = (String, Vec<String>);

/// Per-issuer JWKS clients owned by the token-exchange service.
///
/// Each trusted issuer keeps its own client, so its `Cache-Control` TTL and
/// kid-miss refetch throttle apply across exchanges and one issuer's allowlist
/// never evicts another's.
#[derive(Debug, Default)]
pub struct JwksCache {
    clients: Mutex<HashMap<IssuerHosts, Arc<JwksClient>>>,
}

impl JwksCache {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn client_for(&self, trusted: &TrustedIssuer) -> Arc<JwksClient> {
        let hosts = jwks_host_allowlist(std::slice::from_ref(trusted));
        let mut clients = self.clients.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(
            clients
                .entry((trusted.issuer.clone(), hosts.clone()))
                .or_insert_with(|| Arc::new(JwksClient::new(hosts))),
        )
    }
}

pub fn jwks_host_allowlist(trusted: &[TrustedIssuer]) -> Vec<String> {
    trusted
        .iter()
        .filter_map(|t| url::Url::parse(&t.jwks_uri).ok())
        .filter_map(|u| u.host_str().map(str::to_owned))
        .collect()
}
