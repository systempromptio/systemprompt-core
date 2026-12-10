//! A prepared key's secret, prefix and stored hash.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use rand::Rng;
use sha2::{Digest, Sha256};
use systemprompt_identifiers::{ApiKeyId, UserId};
use systemprompt_models::auth::API_KEY_PREFIX;

use super::IssueApiKeyParams;
use crate::repository::CreateApiKeyParams;

const SECRET_BYTES: usize = 32;
const PREFIX_ID_BYTES: usize = 6;

pub(super) struct PreparedKey {
    pub(super) id: ApiKeyId,
    pub(super) name: String,
    pub(super) secret: String,
    pub(super) key_prefix: String,
    pub(super) key_hash: String,
    pub(super) expires_at: Option<DateTime<Utc>>,
}

impl PreparedKey {
    pub(super) fn create_params<'a>(
        &'a self,
        params: &IssueApiKeyParams<'a>,
        issued_by: Option<&'a UserId>,
    ) -> CreateApiKeyParams<'a> {
        CreateApiKeyParams {
            id: &self.id,
            user_id: params.user_id,
            name: &self.name,
            key_prefix: &self.key_prefix,
            key_hash: &self.key_hash,
            expires_at: self.expires_at,
            limits: params.limits,
            scopes: params.scopes,
            purpose: params.purpose,
            kind: params.kind,
            issued_by,
        }
    }
}

pub(super) fn generate_secret() -> (String, String, String) {
    let mut raw = [0u8; SECRET_BYTES];
    rand::rng().fill_bytes(&mut raw);
    let encoded = hex::encode(raw);
    let key_prefix = format!("{API_KEY_PREFIX}{}", &encoded[..PREFIX_ID_BYTES * 2]);
    let secret = format!("{key_prefix}.{}", &encoded[PREFIX_ID_BYTES * 2..]);
    let key_hash = hash_secret(&secret);
    (secret, key_prefix, key_hash)
}

pub(super) fn hash_secret(secret: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(secret.as_bytes());
    hex::encode(hasher.finalize())
}
