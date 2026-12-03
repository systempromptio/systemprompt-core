//! Who is signed in to the instance in this browser.
//!
//! The consent page sits behind the instance's own browser session: the
//! `access_token` cookie sign-in sets. It is verified as a session cookie,
//! must be a browser session, and must name a person: no anonymous visitor,
//! delegation, plugin scope or purpose. A bearer header is never read here,
//! so no API token opens a consent page.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::{HeaderMap, header};
use systemprompt_identifiers::UserId;
use systemprompt_models::auth::TokenAuthority;

use crate::auth::desktop::person;

const COOKIE: &str = "access_token";

/// The person signed in to this browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserUser {
    pub user: UserId,
    pub email: String,
}

fn session_cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| {
            pair.trim()
                .strip_prefix(COOKIE)
                .and_then(|rest| rest.strip_prefix('='))
        })
        .filter(|token| !token.is_empty())
}

pub fn browser_user(authority: &dyn TokenAuthority, headers: &HeaderMap) -> Option<BrowserUser> {
    let token = session_cookie(headers)?;
    let claims = authority
        .verify_session_cookie(token)
        .inspect_err(|error| tracing::debug!(%error, "relay mobile: session cookie refused"))
        .ok()?;
    if !claims.custom.browser_session || person(&claims).is_err() {
        return None;
    }
    let user = UserId::try_new(claims.registered.sub).ok()?;
    Some(BrowserUser {
        user,
        email: claims.custom.email,
    })
}
