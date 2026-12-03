//! An instance address as typed: any http or https URL with a host, read as
//! `https` without a scheme, or `http` for a loopback host.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use url::Url;

const LOOPBACK: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// Why a typed address names no instance URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AddressProblem {
    #[error("the address is empty")]
    Empty,
    #[error("the address is not an http or https URL with a host")]
    Format,
}

/// A normalised instance base URL, without a trailing slash.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InstanceUrl {
    url: Url,
    text: String,
}

impl InstanceUrl {
    pub fn parse(typed: &str) -> Result<Self, AddressProblem> {
        let text = typed.trim();
        if text.is_empty() {
            return Err(AddressProblem::Empty);
        }
        let explicit = has_scheme(text);
        let mut url = if explicit {
            parse(text)?
        } else {
            parse(&format!("https://{text}"))?
        };
        if !explicit && url.host_str().is_some_and(|host| LOOPBACK.contains(&host)) {
            url = parse(&format!("http://{text}"))?;
        }
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none_or(str::is_empty)
            || url.cannot_be_a_base()
        {
            return Err(AddressProblem::Format);
        }
        let text = url.as_str().trim_end_matches('/').to_owned();
        Ok(Self { url, text })
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    #[must_use]
    pub const fn url(&self) -> &Url {
        &self.url
    }

    #[must_use]
    pub fn host(&self) -> String {
        match (self.url.host_str(), self.url.port()) {
            (Some(host), Some(port)) => format!("{host}:{port}"),
            (Some(host), None) => host.to_owned(),
            (None, _) => self.text.clone(),
        }
    }

    #[must_use]
    pub fn names(&self, stored: &str) -> bool {
        Self::parse(stored).is_ok_and(|other| other.text == self.text)
    }
}

impl std::fmt::Display for InstanceUrl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

fn parse(text: &str) -> Result<Url, AddressProblem> {
    Url::parse(text).map_err(|_unparsable| AddressProblem::Format)
}

// Why: `localhost:4096` is a host and port, not a `localhost:` scheme, so a
// scheme counts only when `://` follows it.
fn has_scheme(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once("://") else {
        return false;
    };
    let mut chars = scheme.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}
