//! Decoding a member's scoped token.
//!
//! A known `kid` over the deployment's verification keys whose key's algorithm
//! the header names, the deployment issuer, exactly one audience, and
//! `exp`/`nbf` with no leeway.
//!
//! The caller (the member's conferred minter) pins the audience to one its
//! member declared, which admission keeps out of the core audiences, so this
//! decode never accepts a core token and no core verifier accepts a scoped one.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use jsonwebtoken::{Validation, decode, decode_header};
use serde::Deserialize;
use systemprompt_identifiers::AccessTokenId;

use super::validate::{reject_critical_header, resolve_first_party_key};
use crate::error::{AuthError, AuthResult};
use crate::keys::VerificationKeyring;

/// The registered and scoped claims a member's minter signs.
#[derive(Debug, Clone, Deserialize)]
pub struct ScopedTokenClaims {
    pub iss: String,
    pub sub: String,
    pub aud: Vec<String>,
    pub scope: String,
    pub azp: String,
    pub jti: AccessTokenId,
    pub iat: i64,
    pub exp: i64,
}

pub const SCOPED_TOKEN_TYPE: &str = "JWT";

pub fn decode_scoped_token(
    keys: &VerificationKeyring,
    issuer: &str,
    audience: &str,
    token: &str,
) -> AuthResult<ScopedTokenClaims> {
    let header = decode_header(token).map_err(AuthError::InvalidToken)?;
    reject_critical_header(&header).map_err(AuthError::InvalidToken)?;
    let (key, algorithm) = resolve_first_party_key(keys, &header)?;
    if header.typ.as_deref() != Some(SCOPED_TOKEN_TYPE) {
        return Err(AuthError::InvalidToken(
            jsonwebtoken::errors::ErrorKind::InvalidToken.into(),
        ));
    }
    let mut validation = Validation::new(algorithm.jwt());
    validation.validate_exp = true;
    validation.validate_nbf = true;
    validation.leeway = 0;
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    validation.set_issuer(&[issuer]);
    validation.set_audience(&[audience]);
    let claims = decode::<ScopedTokenClaims>(token, key, &validation)
        .map(|data| data.claims)
        .map_err(AuthError::InvalidToken)?;
    if claims.aud.len() != 1 {
        return Err(AuthError::InvalidToken(
            jsonwebtoken::errors::ErrorKind::InvalidAudience.into(),
        ));
    }
    Ok(claims)
}
