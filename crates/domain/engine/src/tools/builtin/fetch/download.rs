//! The bounded GET behind the fetch tool: a redirect handed back to the
//! caller unfollowed, the declared length checked first, the body read chunk
//! by chunk up to the byte limit, and a failed status reported with the start
//! of its body. A request that gets no answer says why: no answer in time, a
//! connection that failed (a name that did not resolve, a refused or
//! unreachable address), or the transport's own error, each cause in turn.
//! A page that came back through the instance's relay is judged by the same
//! status rule ([`page`]) and its redirect joined the same way
//! ([`join_location`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use reqwest::header::{ACCEPT, CONTENT_TYPE, LOCATION};
use url::Url;

use crate::tools::error::ToolError;

#[derive(Debug)]
pub(super) struct Fetched {
    pub(super) final_url: String,
    pub(super) content_type: String,
    pub(super) body: Vec<u8>,
}

#[derive(Debug)]
pub(super) enum Reply {
    Page(Fetched),
    Redirect(Url),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Request<'a> {
    pub(super) url: &'a Url,
    pub(super) accept: &'a str,
    pub(super) timeout: Duration,
    pub(super) max_bytes: usize,
}

pub(super) async fn download(
    client: &reqwest::Client,
    request: Request<'_>,
) -> Result<Reply, ToolError> {
    let Request {
        url,
        accept,
        timeout,
        max_bytes,
    } = request;
    let mut response = client
        .get(url.clone())
        .header(ACCEPT, accept)
        .timeout(timeout)
        .send()
        .await
        .map_err(|err| failed(&format!("could not fetch {url}"), timeout, err))?;
    let status = response.status();
    if status.is_redirection() {
        return redirect_target(url, response.headers().get(LOCATION)).map(Reply::Redirect);
    }
    let final_url = response.url().to_string();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_owned();
    if let Some(length) = response.content_length()
        && length > max_bytes as u64
    {
        return Err(ToolError::invalid(format!(
            "{final_url} is {length} bytes, over the {max_bytes} byte limit"
        )));
    }
    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| failed(&format!("reading {final_url} failed"), timeout, err))?
    {
        if body.len() + chunk.len() > max_bytes {
            return Err(ToolError::invalid(format!(
                "{final_url} is larger than the {max_bytes} byte limit"
            )));
        }
        body.extend_from_slice(&chunk);
    }
    page(
        Fetched {
            final_url,
            content_type,
            body,
        },
        status,
    )
}

pub(super) fn page(fetched: Fetched, status: reqwest::StatusCode) -> Result<Reply, ToolError> {
    if !status.is_success() {
        let snippet: String = String::from_utf8_lossy(&fetched.body)
            .chars()
            .take(300)
            .collect();
        return Err(ToolError::failed(format!(
            "{} answered {status}: {}",
            fetched.final_url,
            snippet.trim()
        )));
    }
    Ok(Reply::Page(fetched))
}

fn failed(what: &str, timeout: Duration, err: reqwest::Error) -> ToolError {
    let why = if err.is_timeout() {
        format!("no answer within {} seconds", timeout.as_secs())
    } else if err.is_connect() {
        format!("the connection failed: {}", causes(&err))
    } else {
        causes(&err)
    };
    ToolError::caused(format!("{what}: {why}"), err)
}

fn causes(err: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![err.to_string()];
    let mut next = err.source();
    while let Some(cause) = next {
        let text = cause.to_string();
        if !parts.contains(&text) {
            parts.push(text);
        }
        next = cause.source();
    }
    parts.join(": ")
}

fn redirect_target(
    url: &Url,
    location: Option<&reqwest::header::HeaderValue>,
) -> Result<Url, ToolError> {
    let location = location
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| ToolError::failed(format!("{url} redirects without a location")))?;
    join_location(url, location)
}

pub(super) fn join_location(url: &Url, location: &str) -> Result<Url, ToolError> {
    url.join(location)
        .map_err(|err| ToolError::malformed(format!("{url} redirects to an invalid URL"), err))
}
