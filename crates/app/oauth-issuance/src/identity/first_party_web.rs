//! The `first_party_web` client kind: the operator's own web UI, served from
//! the site itself. Its code grant mints a browser session, the same session
//! the built-in `sp_web` client carries. A declaration of this kind is a
//! public client limited to the `authorization_code` and `refresh_token`
//! grants whose redirects stay on one site: a path on the site itself
//! (`/admin/login`) or an `https` URI, every `https` one on the same host.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::ClientId;

use super::declaration::{DeclarationError, DeclaredClient, sorted_unique};

const FIRST_PARTY_WEB_GRANT_TYPES: &[&str] = &["authorization_code", "refresh_token"];

/// What a declared OAuth client is: an ordinary client, or the operator's own
/// web UI whose sign-in is a person's browser session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeclaredClientKind {
    #[default]
    Standard,
    FirstPartyWeb,
}

impl DeclaredClientKind {
    #[must_use]
    pub const fn is_standard(&self) -> bool {
        matches!(self, Self::Standard)
    }

    #[must_use]
    pub const fn is_first_party_web(&self) -> bool {
        matches!(self, Self::FirstPartyWeb)
    }
}

pub(super) fn validate(client: &DeclaredClient, id: &str) -> Result<(), DeclarationError> {
    let platform = [ClientId::web(), ClientId::bridge(), ClientId::cli()]
        .iter()
        .any(|platform| platform.as_str() == id);
    if platform || id.starts_with("sys_") || id.starts_with("https://") {
        return Err(DeclarationError::new(format!(
            "oauth client {id}: first_party_web is for an operator's own web UI client, not a \
             platform client"
        )));
    }
    if client.person_ui {
        return Err(DeclarationError::new(format!(
            "oauth client {id}: a client is either person_ui or first_party_web, not both"
        )));
    }
    if client.secret_key.is_some() {
        return Err(DeclarationError::new(format!(
            "oauth client {id}: a first_party_web client is public and takes no secret_key"
        )));
    }
    let grants = sorted_unique(&client.grant_types);
    if !grants.iter().any(|g| g == "authorization_code")
        || grants
            .iter()
            .any(|g| !FIRST_PARTY_WEB_GRANT_TYPES.contains(&g.as_str()))
    {
        return Err(DeclarationError::new(format!(
            "oauth client {id}: a first_party_web client declares authorization_code and at \
             most refresh_token"
        )));
    }
    if client.redirect_uris.is_empty() {
        return Err(DeclarationError::new(format!(
            "oauth client {id}: a first_party_web client needs a redirect URI"
        )));
    }
    let mut site: Option<String> = None;
    for uri in &client.redirect_uris {
        let uri = uri.trim();
        if is_site_path(uri) {
            continue;
        }
        let Some(host) = https_host(uri) else {
            return Err(DeclarationError::new(format!(
                "oauth client {id}: first_party_web redirect '{uri}' is neither a path on the \
                 site nor an https URI"
            )));
        };
        match &site {
            Some(first) if *first != host => {
                return Err(DeclarationError::new(format!(
                    "oauth client {id}: first_party_web redirects span {first} and {host}; \
                     they must stay on one site"
                )));
            },
            Some(_) => {},
            None => site = Some(host),
        }
    }
    Ok(())
}

fn is_site_path(uri: &str) -> bool {
    uri.starts_with('/') && !uri.starts_with("//") && !uri.contains('#')
}

fn https_host(uri: &str) -> Option<String> {
    let url = url::Url::parse(uri).ok()?;
    if url.scheme() != "https" || url.fragment().is_some() {
        return None;
    }
    url.host_str().map(str::to_ascii_lowercase)
}
