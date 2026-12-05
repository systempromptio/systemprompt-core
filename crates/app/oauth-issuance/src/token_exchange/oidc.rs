//! OIDC `id_token` validation for the EMA issuer path: only a trusted issuer
//! marked `can_issue_id_jag`, matching its `typ_allowlist` and `audience`, may
//! seed an ID-JAG.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::surface::IdentityConfigView;
use jsonwebtoken::{Algorithm, Validation, decode, decode_header};
use serde::Deserialize;
use systemprompt_oauth::services::validation::id_jag::bool_or_bool_string;
use systemprompt_security::jwt::reject_critical_header;

use super::subject::{JwksCache, REQUIRED_CLAIMS, peek_issuer};
use crate::{IssuanceError, IssuanceResult};

#[derive(Debug)]
pub struct OidcSubject {
    pub(super) issuer: String,
    pub(super) sub: String,
    pub(super) email: Option<String>,
    pub(super) email_verified: bool,
}

#[derive(Debug, Deserialize)]
struct OidcIdTokenClaims {
    sub: String,
    // Why: OIDC Core §2: `iat` is required in every id_token.
    #[serde(rename = "iat")]
    _iat: i64,
    #[serde(deserialize_with = "one_or_many")]
    aud: Vec<String>,
    #[serde(default)]
    azp: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default, deserialize_with = "bool_or_bool_string")]
    email_verified: bool,
}

fn one_or_many<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match OneOrMany::deserialize(de)? {
        OneOrMany::One(aud) => vec![aud],
        OneOrMany::Many(auds) => auds,
    })
}

// Why: OIDC Core §3.1.3.7 steps 4–5: an `id_token` for several audiences must
// name the party it was issued to in `azp`, and that party must be the expected
// client. A single-audience token's `azp` is not compared, since Google sets
// it to the requesting client in cross-client flows.
fn check_authorized_party(claims: &OidcIdTokenClaims, client: &str) -> IssuanceResult<()> {
    if claims.aud.len() > 1 && claims.azp.as_deref() != Some(client) {
        return Err(IssuanceError::InvalidRequest {
            field: "subject_token".to_owned(),
            message: "multi-audience id_token must carry azp naming this client".to_owned(),
        });
    }
    Ok(())
}

pub async fn validate_oidc_subject(
    token: &str,
    global: &IdentityConfigView,
    jwks: &JwksCache,
) -> IssuanceResult<OidcSubject> {
    let header = decode_header(token)
        .map_err(|e| IssuanceError::malformed("subject_token", "malformed id_token header", e))?;
    reject_critical_header(&header)
        .map_err(|e| IssuanceError::malformed("subject_token", "unsupported crit header", e))?;

    let declared_iss = peek_issuer(token)?;
    let trusted = global
        .trusted_issuers
        .iter()
        .find(|t| t.issuer == declared_iss && t.can_issue_id_jag)
        .ok_or_else(|| IssuanceError::InvalidRequest {
            field: "subject_token".to_owned(),
            message: format!("issuer '{declared_iss}' is not a trusted ID-JAG issuer"),
        })?;

    if !trusted.typ_allowlist.is_empty()
        && !header
            .typ
            .as_deref()
            .is_some_and(|t| trusted.typ_allowlist.iter().any(|a| a == t))
    {
        return Err(IssuanceError::InvalidRequest {
            field: "subject_token".to_owned(),
            message: format!("id_token typ {:?} not in issuer typ_allowlist", header.typ),
        });
    }

    if !matches!(
        header.alg,
        Algorithm::RS256 | Algorithm::ES256 | Algorithm::EdDSA
    ) {
        return Err(IssuanceError::InvalidRequest {
            field: "subject_token".to_owned(),
            message: "id_token must be RS256-, ES256- or EdDSA-signed".to_owned(),
        });
    }
    let kid = header.kid.ok_or_else(|| IssuanceError::InvalidRequest {
        field: "subject_token".to_owned(),
        message: "id_token must carry a kid header".to_owned(),
    })?;

    let jwk = jwks
        .client_for(trusted)
        .fetch_at(&trusted.issuer, &trusted.jwks_uri, &kid)
        .await
        .map_err(|e| IssuanceError::malformed("subject_token", "JWKS resolution failed", e))?;
    if header.alg != jwk.algorithm() {
        return Err(IssuanceError::InvalidRequest {
            field: "subject_token".to_owned(),
            message: format!(
                "id_token algorithm {:?} does not match the issuer key",
                header.alg
            ),
        });
    }
    let key = jwk.decoding_key().map_err(|e| {
        IssuanceError::malformed("subject_token", "invalid key components in JWK", e)
    })?;

    let mut validation = Validation::new(jwk.algorithm());
    validation.set_issuer(&[&trusted.issuer]);
    validation.set_audience(&[&trusted.audience]);
    validation.set_required_spec_claims(&REQUIRED_CLAIMS);
    validation.validate_nbf = true;

    let data = decode::<OidcIdTokenClaims>(token, &key, &validation).map_err(|e| {
        IssuanceError::malformed("subject_token", "id_token signature/claims rejected", e)
    })?;
    check_authorized_party(&data.claims, &trusted.audience)?;

    Ok(OidcSubject {
        issuer: trusted.issuer.clone(),
        sub: data.claims.sub,
        email: data.claims.email,
        email_verified: data.claims.email_verified,
    })
}
