//! The fetch tool's GET made by the instance on the session's behalf.
//!
//! A session whose only network destination is its instance cannot open a
//! page itself, so its composition gives the tool a [`FetchRelay`]: the
//! instance endpoint and the session's own credential. The URL, the `Accept`
//! header and the timeout go to [`ApiPaths::GATEWAY_FETCH`] instead, the
//! instance makes the request under its outbound policy, and the answer comes
//! back as the same page or unfollowed redirect a local GET gives, so the
//! permission asked per host, the redirect limit and the rendering do not
//! change. A destination the instance refuses is invalid input; a request it
//! could not complete, or a relay it refused, is a failure.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use systemprompt_models::ApiPaths;
use systemprompt_models::net::{RelayedFetchReply, RelayedFetchRequest};
use url::Url;

use super::download::{Fetched, Reply, Request, join_location, page};
use crate::llm::Endpoint;
use crate::tools::error::ToolError;

const RELAY_GRACE: Duration = Duration::from_secs(15);

/// Names where the fetch tool sends each GET.
///
/// The answer is the instance endpoint, signed with the session's credential,
/// or none when the tool fetches pages itself. Asked once per call. The tool
/// holds it as `dyn FetchRelay`, which is why it uses `async_trait`.
#[async_trait]
pub trait FetchRelay: Send + Sync {
    async fn endpoint(&self) -> Result<Option<Endpoint>, ToolError>;
}

fn relay_url(base: &Url) -> String {
    format!(
        "{}{}",
        base.as_str().trim_end_matches('/'),
        ApiPaths::gateway_relative(ApiPaths::GATEWAY_FETCH)
    )
}

fn relayed_request(request: Request<'_>) -> RelayedFetchRequest {
    RelayedFetchRequest {
        url: request.url.to_string(),
        accept: request.accept.to_owned(),
        timeout_secs: request.timeout.as_secs().max(1),
    }
}

pub(super) async fn relay(
    client: &reqwest::Client,
    endpoint: &Endpoint,
    request: Request<'_>,
) -> Result<Reply, ToolError> {
    let url = request.url;
    let mut builder = client
        .post(relay_url(&endpoint.base_url))
        .json(&relayed_request(request))
        .timeout(request.timeout + RELAY_GRACE);
    for (name, value) in &endpoint.headers {
        builder = builder.header(name.as_str(), value.as_str());
    }
    let response = builder.send().await.map_err(|err| {
        ToolError::caused(
            format!("the instance could not be asked to fetch {url}"),
            err,
        )
    })?;
    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.map_err(|err| {
            ToolError::caused(
                format!("the instance refused to fetch {url}: {status}"),
                err,
            )
        })?;
        let snippet: String = text.chars().take(300).collect();
        return Err(ToolError::failed(format!(
            "the instance refused to fetch {url}: {status} {}",
            snippet.trim()
        )));
    }
    let reply: RelayedFetchReply = response.json().await.map_err(|err| {
        ToolError::caused(
            format!("the instance's answer for {url} could not be read"),
            err,
        )
    })?;
    answered(url, reply, request.max_bytes)
}

fn answered(url: &Url, reply: RelayedFetchReply, max_bytes: usize) -> Result<Reply, ToolError> {
    match reply {
        RelayedFetchReply::Page {
            final_url,
            status,
            content_type,
            body,
        } => {
            let body = base64::engine::general_purpose::STANDARD
                .decode(body)
                .map_err(|err| {
                    ToolError::malformed(format!("the page {url} came back unreadable"), err)
                })?;
            if body.len() > max_bytes {
                return Err(ToolError::invalid(format!(
                    "{final_url} is larger than the {max_bytes} byte limit"
                )));
            }
            let status = reqwest::StatusCode::from_u16(status).map_err(|err| {
                ToolError::malformed(format!("{final_url} came back with an invalid status"), err)
            })?;
            page(
                Fetched {
                    final_url,
                    content_type,
                    body,
                },
                status,
            )
        },
        RelayedFetchReply::Redirect { location } => {
            join_location(url, &location).map(Reply::Redirect)
        },
        RelayedFetchReply::Refused { message } => Err(ToolError::invalid(message)),
        RelayedFetchReply::Failed { message } => Err(ToolError::failed(message)),
    }
}
