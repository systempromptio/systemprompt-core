//! The client a phone (and the desktop) uses after sign-in.
//!
//! [`PhoneClient`] holds the instance's base URL, the session credential and
//! one `reqwest::Client`. Every typed call in `agents`, `runs`,
//! `approvals`, `notifications`, `documents`, `brain`, `governance`, `models`
//! and `streams` goes through
//! the helpers here: a URL is built only from an `ApiPaths` route constant,
//! with each `{name}` segment filled and percent-encoded, and every response
//! is decoded into its contract type or mapped to one [`PhoneError`].
//!
//! A read that waits longer than three of the server's 15-second SSE
//! keep-alive intervals fails as a transport error, so a session stream
//! whose connection went silent is resumed rather than held open.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod error;

pub use error::{
    LimitRefusal, PhoneError, PhoneResult, ProtocolFailure, Refusal, TransportFailure,
};

use std::fmt;
use std::time::Duration;

use reqwest::{Client, Method, RequestBuilder, Response};
use serde::de::DeserializeOwned;
use systemprompt_identifiers::SessionToken;
use systemprompt_identifiers::headers::DEVICE_FINGERPRINT;
use systemprompt_models::bridge::envelope::ErrorEnvelope;
use systemprompt_models::net::HTTP_DEFAULT_TIMEOUT;
use url::Url;

const READ_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Clone)]
pub struct PhoneClient {
    base: Url,
    token: SessionToken,
    device_fingerprint: Option<String>,
    http: Client,
}

impl fmt::Debug for PhoneClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PhoneClient")
            .field("base", &self.base.as_str())
            .field("token", &self.token)
            .field("device_fingerprint", &self.device_fingerprint.is_some())
            .finish_non_exhaustive()
    }
}

impl PhoneClient {
    pub fn new(base_url: &str, token: SessionToken) -> PhoneResult<Self> {
        let http = Client::builder()
            .https_only(base_url.trim_start().starts_with("https:"))
            .connect_timeout(HTTP_DEFAULT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(PhoneError::transport)?;
        Self::with_http(base_url, token, http)
    }

    pub fn with_http(base_url: &str, token: SessionToken, http: Client) -> PhoneResult<Self> {
        let base = Url::parse(base_url.trim_end_matches('/'))
            .map_err(|_unparsable| PhoneError::Protocol(ProtocolFailure::UnusableBaseUrl))?;
        if base.cannot_be_a_base() {
            return Err(PhoneError::Protocol(ProtocolFailure::UnusableBaseUrl));
        }
        Ok(Self {
            base,
            token,
            device_fingerprint: None,
            http,
        })
    }

    #[must_use]
    pub fn with_device_fingerprint(mut self, fingerprint: impl Into<String>) -> Self {
        self.device_fingerprint = Some(fingerprint.into());
        self
    }

    pub fn set_token(&mut self, token: SessionToken) {
        self.token = token;
    }

    #[must_use]
    pub fn base_url(&self) -> &str {
        self.base.as_str()
    }

    #[must_use]
    pub const fn token(&self) -> &SessionToken {
        &self.token
    }

    pub(crate) fn url(
        &self,
        route: &'static str,
        params: &[(&'static str, &str)],
    ) -> PhoneResult<Url> {
        let mut url = self.base.clone();
        {
            let mut segments = url
                .path_segments_mut()
                .map_err(|()| PhoneError::Protocol(ProtocolFailure::UnusableBaseUrl))?;
            segments.pop_if_empty();
            for segment in route.split('/').filter(|segment| !segment.is_empty()) {
                match segment
                    .strip_prefix('{')
                    .and_then(|rest| rest.strip_suffix('}'))
                {
                    None => {
                        segments.push(segment);
                    },
                    Some(name) => {
                        let value = params
                            .iter()
                            .find(|(parameter, _)| *parameter == name)
                            .map(|(_, value)| *value)
                            .ok_or(PhoneError::Protocol(
                                ProtocolFailure::MissingRouteParameter { route },
                            ))?;
                        segments.push(value);
                    },
                }
            }
        }
        Ok(url)
    }

    pub(crate) fn request(&self, method: Method, url: Url) -> RequestBuilder {
        self.http
            .request(method, url)
            .bearer_auth(self.token.as_str())
    }

    pub(crate) fn device_request(&self, method: Method, url: Url) -> RequestBuilder {
        let request = self.request(method, url);
        match &self.device_fingerprint {
            Some(fingerprint) => request.header(DEVICE_FINGERPRINT, fingerprint),
            None => request,
        }
    }

    pub(crate) async fn call<T: DeserializeOwned>(
        &self,
        request: RequestBuilder,
    ) -> PhoneResult<T> {
        let response = send(request.timeout(HTTP_DEFAULT_TIMEOUT)).await?;
        let bytes = response.bytes().await.map_err(PhoneError::transport)?;
        serde_json::from_slice(&bytes).map_err(|error| PhoneError::undecodable(&error))
    }

    pub(crate) async fn call_empty(&self, request: RequestBuilder) -> PhoneResult<()> {
        send(request.timeout(HTTP_DEFAULT_TIMEOUT)).await?;
        Ok(())
    }
}

pub(crate) async fn send(request: RequestBuilder) -> PhoneResult<Response> {
    let response = request.send().await.map_err(PhoneError::transport)?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let envelope = response
        .bytes()
        .await
        .ok()
        .and_then(|body| serde_json::from_slice::<ErrorEnvelope>(&body).ok())
        .unwrap_or_default();
    Err(PhoneError::from_status(
        status.as_u16(),
        envelope.error_key,
        envelope.at_limit,
    ))
}
