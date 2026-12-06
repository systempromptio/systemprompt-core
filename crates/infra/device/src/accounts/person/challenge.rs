//! What a person route's `401` says through its `WWW-Authenticate` challenge.
//!
//! [`Refusal::of`] reads every `Bearer` challenge of the answer's header
//! lines, taken together as one list (RFC 6750 §3, with the RFC 9470
//! `max_age` parameter), and tells a step-up refusal, which a renewed token
//! cannot satisfy, from a refused token. The `max_age`
//! is the one of the challenge that names the step-up. Headers that cannot be
//! read, or `Bearer` challenges naming different codes, read as a refused
//! token.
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
        let mut lines = Vec::new();
        for value in headers.get_all(WWW_AUTHENTICATE) {
            let Ok(text) = value.to_str() else {
                return Self::Token;
            };
            lines.push(text);
        }
        let Some(challenges) = bearer_challenges(&lines.join(", ")) else {
            return Self::Token;
        };
        let mut errors: Vec<String> = Vec::new();
        let mut max_age = None;
        for params in challenges {
            let error = param(&params, "error");
            if error == Some(STEP_UP) {
                max_age = param(&params, "max_age").and_then(|age| age.parse::<u64>().ok());
            }
            if let Some(error) = error
                && !errors.iter().any(|seen| seen == error)
            {
                errors.push(error.to_owned());
            }
        }
        match errors.as_slice() {
            [only] if only == STEP_UP => Self::StepUp(PersonStepUp {
                max_age_secs: max_age,
            }),
            _ => Self::Token,
        }
    }
}

fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn bearer_challenges(header: &str) -> Option<Vec<Vec<(String, String)>>> {
    let mut challenges: Vec<Vec<(String, String)>> = Vec::new();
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
                if in_bearer {
                    challenges.push(Vec::new());
                }
                rest.trim()
            },
            _ if !element.contains('=') => {
                in_bearer = element.eq_ignore_ascii_case(BEARER);
                if in_bearer {
                    challenges.push(Vec::new());
                }
                continue;
            },
            _ => element,
        };
        if !in_bearer || param.is_empty() {
            continue;
        }
        let (key, value) = param.split_once('=')?;
        let pair = (key.trim().to_owned(), unquote(value.trim())?);
        challenges.last_mut()?.push(pair);
    }
    Some(challenges)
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
