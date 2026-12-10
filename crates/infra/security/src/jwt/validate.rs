//! The single first-party decode primitive shared by every JWT validation path.
//!
//! Request-context middleware, session validation, hook-token validation, and
//! the OAuth/MCP/agent domains all route through [`decode_first_party_claims`].
//! The `kid` lookup, the algorithm check, and the `exp`/`nbf`/issuer/audience
//! policy live here and nowhere else, so the validators cannot drift apart. The
//! only per-call knob is [`ValidationPolicy`], and every policy pins an issuer.
//!
//! The header never selects the key or the algorithm:
//! [`resolve_first_party_key`] resolves the `kid` in the
//! [`VerificationKeyring`], which bound each key to the one algorithm its type
//! signs (RS256 for an RSA key, `EdDSA` for an Ed25519 key) when it was built,
//! and refuses a header whose `alg` differs. `none`, HMAC and any cross-type
//! confusion therefore cannot verify.
//!
//! Session tokens — the main API middleware and the A2A server alike — go
//! through [`decode_session_claims`], which adds the act-chain depth limit and
//! re-derives `user_type` from `scope`, so a forged or mis-minted type claim or
//! an unbounded delegation chain cannot ride either path.
//!
//! Audience validation is always on: every policy carries a non-empty expected
//! audience set, and a policy that reaches the decoder with an empty set is
//! rejected as [`AuthError::EmptyAudiencePolicy`] rather than silently
//! accepting any `aud`. [`ValidationPolicy::session_context`] pins
//! [`JwtAudience::FIRST_PARTY`], so a token minted for a narrower surface
//! (`hook`, a custom resource) cannot ride the session middleware.
//!
//! Every decode also refuses a token whose `ui_session` claim or `ui`
//! audience is not the exact UI-session shape
//! ([`JwtClaims::ui_session_well_formed`]), so a person's UI session can
//! never carry a second audience, a purpose or a delegation chain.
//!
//! Federated subject-token verification (token-exchange) is deliberately *not*
//! a caller: it resolves keys from an external issuer's JWKS rather than this
//! deployment's signing authority, so it is a genuinely different operation.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use jsonwebtoken::errors::{Error as JwtError, ErrorKind};
use jsonwebtoken::{DecodingKey, Header, Validation, decode, decode_header};
use serde::Deserialize;
use systemprompt_identifiers::UserId;
use systemprompt_models::auth::{JwtAudience, JwtClaims, MAX_ACT_CHAIN_DEPTH, UserType};

use crate::error::{AuthError, AuthResult};
use crate::keys::{SigningAlgorithm, VerificationKeyring};

pub const JWT_LEEWAY_SECONDS: u64 = 30;

#[derive(Debug, Clone)]
pub struct ValidationPolicy<'a> {
    leeway_seconds: u64,
    issuer: &'a str,
    audiences: &'a [JwtAudience],
}

impl<'a> ValidationPolicy<'a> {
    #[must_use]
    pub const fn session_context(issuer: &'a str) -> Self {
        Self::issuer_scoped(issuer, JwtAudience::FIRST_PARTY)
    }

    #[must_use]
    pub const fn issuer_scoped(issuer: &'a str, audiences: &'a [JwtAudience]) -> Self {
        Self {
            leeway_seconds: JWT_LEEWAY_SECONDS,
            issuer,
            audiences,
        }
    }
}

// Why: RFC 7515 §4.1.11: a `crit` header names extensions the recipient must
// understand, and no verifier here understands any, so its presence alone
// rejects the token (an empty list is itself malformed).
pub fn reject_critical_header(header: &Header) -> Result<(), JwtError> {
    if header.crit.is_some() {
        return Err(ErrorKind::InvalidToken.into());
    }
    Ok(())
}

pub fn resolve_first_party_key<'k>(
    keys: &'k VerificationKeyring,
    header: &Header,
) -> AuthResult<(&'k DecodingKey, SigningAlgorithm)> {
    let kid = header.kid.as_deref().ok_or(AuthError::MissingKid)?;
    let (key, algorithm) = keys.key_for_kid(kid).ok_or_else(|| AuthError::UnknownKid {
        kid: kid.to_owned(),
    })?;
    if header.alg != algorithm.jwt() {
        return Err(AuthError::UnsupportedAlgorithm {
            got: format!("{:?}", header.alg),
            expected: algorithm.as_str().to_owned(),
        });
    }
    Ok((key, algorithm))
}

pub fn decode_first_party_claims(
    keys: &VerificationKeyring,
    token: &str,
    policy: &ValidationPolicy<'_>,
) -> AuthResult<JwtClaims> {
    if policy.audiences.is_empty() {
        return Err(AuthError::EmptyAudiencePolicy);
    }

    let header = decode_header(token).map_err(AuthError::InvalidToken)?;
    reject_critical_header(&header).map_err(AuthError::InvalidToken)?;
    let (key, algorithm) = resolve_first_party_key(keys, &header)?;

    let mut validation = Validation::new(algorithm.jwt());
    validation.validate_exp = true;
    validation.validate_nbf = true;
    validation.leeway = policy.leeway_seconds;
    validation.set_required_spec_claims(&["exp", "iss", "aud"]);
    validation.set_issuer(&[policy.issuer]);
    let audience_strs: Vec<&str> = policy.audiences.iter().map(JwtAudience::as_str).collect();
    validation.set_audience(&audience_strs);

    let claims = decode::<JwtClaims>(token, key, &validation)
        .map(|data| data.claims)
        .map_err(AuthError::InvalidToken)?;
    if !claims.ui_session_well_formed() {
        return Err(AuthError::UiSessionShape);
    }
    Ok(claims)
}

// Why: a gate that only ever confines must see every token some route would
// admit, so this checks what all verifiers check (key, algorithm, issuer,
// expiry) and none of what narrows one (audience, shape, session, purpose).
#[derive(Deserialize)]
struct SubjectClaim {
    sub: String,
}

pub fn signed_subject(keys: &VerificationKeyring, token: &str, issuer: &str) -> AuthResult<UserId> {
    let header = decode_header(token).map_err(AuthError::InvalidToken)?;
    let (key, algorithm) = resolve_first_party_key(keys, &header)?;
    let mut validation = Validation::new(algorithm.jwt());
    validation.leeway = JWT_LEEWAY_SECONDS;
    validation.validate_aud = false;
    validation.set_required_spec_claims(&["exp", "iss"]);
    validation.set_issuer(&[issuer]);
    let claim = decode::<SubjectClaim>(token, key, &validation)
        .map(|data| data.claims)
        .map_err(AuthError::InvalidToken)?;
    UserId::try_new(claim.sub).map_err(AuthError::InvalidSubject)
}

pub fn decode_session_claims(
    keys: &VerificationKeyring,
    token: &str,
    policy: &ValidationPolicy<'_>,
) -> AuthResult<JwtClaims> {
    let claims = decode_first_party_claims(keys, token, policy)?;

    if let Some(act) = claims.custom.act.as_ref() {
        let depth = act.depth();
        if depth > MAX_ACT_CHAIN_DEPTH {
            return Err(AuthError::ActChainTooDeep {
                depth,
                max: MAX_ACT_CHAIN_DEPTH,
            });
        }
    }

    let derived_type = UserType::from_permissions(&claims.custom.scope);
    if derived_type != claims.custom.user_type {
        return Err(AuthError::UserTypeMismatch {
            claimed: claims.custom.user_type,
            derived: derived_type,
        });
    }

    Ok(claims)
}
