//! The systemprompt credential a gateway-style request presents.
//!
//! The credential is read from `x-systemprompt-authorization` when that
//! header is present, and otherwise from `Authorization` or `x-api-key`; a
//! `Bearer ` prefix is stripped and an empty value is no credential.
//! [`presented_credentials`] reads every value of all three headers the same
//! way, for a gate that must judge each credential a request carries rather
//! than the one a handler will read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::HeaderMap;
use systemprompt_identifiers::headers::{API_KEY, AUTHORIZATION, SYSTEMPROMPT_AUTHORIZATION};

const BEARER_PREFIX: &str = "Bearer ";
const CREDENTIAL_HEADERS: [&str; 3] = [SYSTEMPROMPT_AUTHORIZATION, AUTHORIZATION, API_KEY];

pub fn extract_credential(headers: &HeaderMap) -> Option<String> {
    let raw = match headers.get(SYSTEMPROMPT_AUTHORIZATION) {
        Some(dedicated) => dedicated.to_str().ok()?,
        None => headers
            .get(AUTHORIZATION)
            .or_else(|| headers.get(API_KEY))
            .and_then(|v| v.to_str().ok())?,
    };
    credential_of(raw)
}

pub fn presented_credentials(headers: &HeaderMap) -> Vec<String> {
    CREDENTIAL_HEADERS
        .iter()
        .flat_map(|name| headers.get_all(*name))
        .filter_map(|value| value.to_str().ok())
        .filter_map(credential_of)
        .collect()
}

fn credential_of(raw: &str) -> Option<String> {
    let trimmed = raw.strip_prefix(BEARER_PREFIX).unwrap_or(raw).trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}
