//! Every account credential a request carries, wherever it carries it.
//!
//! [`carried_credentials`] is for a gate that confines a request when any one
//! credential on it belongs to a confined account, so it reads all the places
//! some route reads a credential from, and reads each one loosely: every value
//! of the credential headers ([`CARRIER_HEADERS`]) with a `Bearer` scheme of
//! any case removed, and every cookie and query value that has the shape of a
//! signed token. An opaque credential is read from a header only, since no
//! route accepts one elsewhere. A value that is no credential of ours comes
//! back too; the gate finds no account for it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::{HeaderMap, Uri, header};
use systemprompt_identifiers::headers::{
    API_KEY, AUTHORIZATION, DEVICE_CREDENTIAL, MCP_HOP, SYSTEMPROMPT_AUTHORIZATION, UPLOAD_TOKEN,
};

use super::token::DEFAULT_MCP_HEADER_NAME;

pub const CARRIER_HEADERS: [&str; 7] = [
    SYSTEMPROMPT_AUTHORIZATION,
    AUTHORIZATION,
    API_KEY,
    DEVICE_CREDENTIAL,
    DEFAULT_MCP_HEADER_NAME,
    MCP_HOP,
    UPLOAD_TOKEN,
];

const BEARER: &str = "bearer";
const SIGNED_TOKEN_START: &str = "eyJ";

pub fn carried_credentials(headers: &HeaderMap, uri: &Uri) -> Vec<String> {
    let mut carried: Vec<String> = Vec::new();
    let mut add = |credential: String| {
        if !credential.is_empty() && !carried.contains(&credential) {
            carried.push(credential);
        }
    };
    for value in CARRIER_HEADERS
        .iter()
        .flat_map(|name| headers.get_all(*name))
    {
        add(without_scheme(&String::from_utf8_lossy(value.as_bytes())).to_owned());
    }
    for value in headers.get_all(header::COOKIE) {
        String::from_utf8_lossy(value.as_bytes())
            .split(';')
            .filter_map(|pair| pair.split_once('='))
            .map(|(_name, value)| value.trim().trim_matches('"'))
            .filter(|value| is_signed_token(value))
            .for_each(|value| add(value.to_owned()));
    }
    for (_name, value) in url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes()) {
        let value = without_scheme(&value);
        if is_signed_token(value) {
            add(value.to_owned());
        }
    }
    carried
}

fn without_scheme(raw: &str) -> &str {
    let raw = raw.trim();
    match raw.split_once(char::is_whitespace) {
        Some((scheme, credential)) if scheme.eq_ignore_ascii_case(BEARER) => credential.trim(),
        None if raw.eq_ignore_ascii_case(BEARER) => "",
        _ => raw,
    }
}

fn is_signed_token(value: &str) -> bool {
    value.starts_with(SIGNED_TOKEN_START) && value.matches('.').count() == 2
}
