//! What a person route's `401` says through its `WWW-Authenticate` challenge.
//!
//! [`Refusal::of`] reads every `Bearer` challenge of the answer (RFC 6750
//! §3, with the RFC 9470 `max_age` parameter) and tells a step-up refusal,
//! which a renewed token cannot satisfy, from a refused token. A challenge
//! whose parameters cannot be read, or that names its `error` twice with
//! different codes, is read as no challenge at all.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::header::{HeaderMap, WWW_AUTHENTICATE};

const BEARER: &str = "Bearer";
const STEP_UP: &str = "insufficient_user_authentication";

/// The instance's answer that the person's sign-in is older than the route
/// allows, and the most recent sign-in age it accepts when it named one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonStepUp {
    pub max_age_secs: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    StepUp(PersonStepUp),
    Token,
}

impl Refusal {
    pub(super) fn of(headers: &HeaderMap) -> Self {
        let mut errors = Vec::new();
        let mut max_age = None;
        for value in headers.get_all(WWW_AUTHENTICATE) {
            let Ok(text) = value.to_str() else {
                return Self::Token;
            };
            let Some(params) = bearer_params(text) else {
                return Self::Token;
            };
            for (key, value) in params {
                if key.eq_ignore_ascii_case("error") {
                    errors.push(value);
                } else if key.eq_ignore_ascii_case("max_age") {
                    max_age = value.parse::<u64>().ok();
                }
            }
        }
        errors.dedup();
        match errors.as_slice() {
            [only] if only == STEP_UP => Self::StepUp(PersonStepUp {
                max_age_secs: max_age,
            }),
            _ => Self::Token,
        }
    }
}

fn bearer_params(header: &str) -> Option<Vec<(String, String)>> {
    let mut params = Vec::new();
    let mut in_bearer = false;
    for element in split_outside_quotes(header)? {
        let element = element.trim();
        if element.is_empty() {
            continue;
        }
        let param = match element.split_once(char::is_whitespace) {
            Some((scheme, rest))
                if !scheme.contains('=') && !rest.trim_start().starts_with('=') =>
            {
                in_bearer = scheme.eq_ignore_ascii_case(BEARER);
                rest.trim()
            },
            _ if !element.contains('=') => {
                in_bearer = element.eq_ignore_ascii_case(BEARER);
                continue;
            },
            _ => element,
        };
        if !in_bearer || param.is_empty() {
            continue;
        }
        let (key, value) = param.split_once('=')?;
        params.push((key.trim().to_owned(), unquote(value.trim())?));
    }
    Some(params)
}

fn split_outside_quotes(header: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (at, ch) in header.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ',' if !quoted => {
                parts.push(&header[start..at]);
                start = at + 1;
            },
            _ => {},
        }
    }
    if quoted {
        return None;
    }
    parts.push(&header[start..]);
    Some(parts)
}

fn unquote(value: &str) -> Option<String> {
    let Some(inner) = value.strip_prefix('"') else {
        return (!value.contains('"')).then(|| value.to_owned());
    };
    let inner = inner.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped || ch != '\\' {
            out.push(ch);
            escaped = false;
        } else {
            escaped = true;
        }
    }
    Some(out)
}
