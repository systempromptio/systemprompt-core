//! The instance's side of a relayed page fetch: one GET a caller asked the
//! instance to make, under the instance's outbound policy.
//!
//! The URL is a caller's choice, so the client is a [`GuardedClient`] built
//! from the untrusted policy: a scheme other than `https` (or `http` to a
//! host the operator trusts), a loopback, private, CGNAT, link-local,
//! unique-local, unspecified, multicast or reserved literal, or the forward
//! proxy itself is refused before anything is sent, and every address a name
//! resolves to is checked by the client's resolver before a socket is opened,
//! the connection going only to an address that passed. A redirect is never
//! followed here: it goes back to the caller unfollowed, and the next hop
//! arrives as a new fetch and is checked from the start, so the hop limit is
//! the caller's. The body is capped at [`FETCH_MAX_BYTES`] while it streams,
//! and the wait at [`FETCH_MAX_TIMEOUT`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use reqwest::header::{ACCEPT, CONTENT_TYPE, LOCATION};
use systemprompt_client::{GuardedClient, GuardedClientConfig, GuardedConnectError};
use systemprompt_models::net::{
    FETCH_MAX_BYTES, FETCH_MAX_TIMEOUT, RelayedFetchReply, RelayedFetchRequest,
    trusted_http_hosts_from_env,
};

/// The hosts the operator trusts past the block list, and the `User-Agent`
/// the instance fetches with.
#[derive(Debug, Clone)]
pub struct PageFetchPolicy {
    pub trusted_hosts: Vec<String>,
    pub user_agent: String,
}

impl PageFetchPolicy {
    #[must_use]
    pub fn from_env(user_agent: impl Into<String>) -> Self {
        Self {
            trusted_hosts: trusted_http_hosts_from_env(),
            user_agent: user_agent.into(),
        }
    }
}

pub fn page_client(policy: &PageFetchPolicy) -> reqwest::Result<GuardedClient> {
    let config = GuardedClientConfig::for_untrusted()
        .with_trusted_hosts(policy.trusted_hosts.clone())
        .with_max_redirects(0)
        .with_timeout(FETCH_MAX_TIMEOUT)
        .with_user_agent(policy.user_agent.clone());
    GuardedClient::untrusted(&config)
}

#[must_use]
pub fn bounded_timeout(seconds: u64) -> Duration {
    Duration::from_secs(seconds.max(1)).min(FETCH_MAX_TIMEOUT)
}

pub async fn fetch_page(
    client: &GuardedClient,
    request: &RelayedFetchRequest,
) -> RelayedFetchReply {
    let url = request.url.as_str();
    let timeout = bounded_timeout(request.timeout_secs);
    let builder = match client.get(url) {
        Ok(builder) => builder,
        Err(error) => {
            return RelayedFetchReply::Refused {
                message: format!("{url} is not a destination the instance fetches: {error}"),
            };
        },
    };
    let sent = builder
        .header(ACCEPT, request.accept.as_str())
        .timeout(timeout)
        .send()
        .await;
    match sent {
        Ok(response) => read_page(response, timeout).await,
        Err(error) => unanswered(&format!("could not fetch {url}"), timeout, &error),
    }
}

async fn read_page(mut response: reqwest::Response, timeout: Duration) -> RelayedFetchReply {
    let status = response.status();
    if status.is_redirection() {
        return response
            .headers()
            .get(LOCATION)
            .and_then(|value| value.to_str().ok())
            .map_or_else(
                || RelayedFetchReply::Failed {
                    message: format!("{} redirects without a location", response.url()),
                },
                |location| RelayedFetchReply::Redirect {
                    location: location.to_owned(),
                },
            );
    }
    let final_url = response.url().to_string();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    if let Some(length) = response.content_length()
        && length > FETCH_MAX_BYTES as u64
    {
        return RelayedFetchReply::Refused {
            message: format!(
                "{final_url} is {length} bytes, over the {FETCH_MAX_BYTES} byte limit"
            ),
        };
    }
    let mut body: Vec<u8> = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                if body.len() + chunk.len() > FETCH_MAX_BYTES {
                    return RelayedFetchReply::Refused {
                        message: format!(
                            "{final_url} is larger than the {FETCH_MAX_BYTES} byte limit"
                        ),
                    };
                }
                body.extend_from_slice(&chunk);
            },
            Ok(None) => break,
            Err(error) => {
                return unanswered(&format!("reading {final_url} failed"), timeout, &error);
            },
        }
    }
    RelayedFetchReply::Page {
        final_url,
        status: status.as_u16(),
        content_type,
        body: BASE64.encode(&body),
    }
}

fn unanswered(what: &str, timeout: Duration, error: &reqwest::Error) -> RelayedFetchReply {
    if let Some(guarded) = guarded(error) {
        return RelayedFetchReply::Refused {
            message: format!("{what}: {guarded}"),
        };
    }
    let why = if error.is_timeout() {
        format!("no answer within {} seconds", timeout.as_secs())
    } else if error.is_connect() {
        format!("the connection failed: {}", causes(error))
    } else {
        causes(error)
    };
    RelayedFetchReply::Failed {
        message: format!("{what}: {why}"),
    }
}

// Why: the guarded client's resolver refuses a connection from inside
// `reqwest`, which only surfaces it as an opaque source in its own chain.
fn guarded(error: &reqwest::Error) -> Option<&GuardedConnectError> {
    let mut source = std::error::Error::source(error);
    while let Some(inner) = source {
        if let Some(guarded) = inner.downcast_ref::<GuardedConnectError>() {
            return Some(guarded);
        }
        source = inner.source();
    }
    None
}

fn causes(error: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![error.to_string()];
    let mut next = error.source();
    while let Some(cause) = next {
        let text = cause.to_string();
        if !parts.contains(&text) {
            parts.push(text);
        }
        next = cause.source();
    }
    parts.join(": ")
}
