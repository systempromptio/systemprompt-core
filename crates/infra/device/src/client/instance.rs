//! [`SpClient`]: one instance's base URL and the shared HTTP client.
//!
//! Every request names the host the [`HttpClient`] was built for.
//! `without_host_claim` gives the same instance with requests that name no
//! host: a phone signs in through a host's client without being that host,
//! and the manifest route refuses a host the instance does not serve.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::protocol::OriginError;
use crate::protocol::origin::{
    DebugCleartextHosts, instance_origin, normalize_instance_url, resolve_instance_path,
};
use reqwest::RequestBuilder;
use reqwest::header::ACCEPT;
use systemprompt_identifiers::{HostId, headers};
use url::Url;

use crate::client::error::ClientError;
use crate::client::http::HttpClient;

/// The client of one systemprompt instance. Cheap to clone; holds no
/// credential.
#[derive(Debug, Clone)]
pub struct SpClient {
    inner: Arc<Inner>,
    client_kind: Option<HostId>,
}

#[derive(Debug)]
struct Inner {
    base: String,
    origin: String,
    base_url: Url,
    origin_url: Url,
    http: HttpClient,
}

impl SpClient {
    pub fn new(instance_url: &str, http: HttpClient) -> Result<Self, ClientError> {
        let base =
            normalize_instance_url(instance_url, http.cleartext()).map_err(ClientError::Origin)?;
        let origin = instance_origin(&base, http.cleartext()).map_err(ClientError::Origin)?;
        let base_url =
            Url::parse(&base).map_err(|error| ClientError::Origin(OriginError::Parse(error)))?;
        let origin_url =
            Url::parse(&origin).map_err(|error| ClientError::Origin(OriginError::Parse(error)))?;
        let host = http.host().clone();
        Ok(Self {
            inner: Arc::new(Inner {
                base,
                origin,
                base_url,
                origin_url,
                http,
            }),
            client_kind: Some(host),
        })
    }

    #[must_use]
    pub fn without_host_claim(mut self) -> Self {
        self.client_kind = None;
        self
    }

    #[must_use]
    pub fn host(&self) -> &HostId {
        self.inner.http.host()
    }

    #[must_use]
    pub fn cleartext(&self) -> &DebugCleartextHosts {
        self.inner.http.cleartext()
    }

    #[must_use]
    pub fn base_url(&self) -> &Url {
        &self.inner.base_url
    }

    #[must_use]
    pub fn base(&self) -> &str {
        &self.inner.base
    }

    #[must_use]
    pub fn origin(&self) -> &Url {
        &self.inner.origin_url
    }

    pub(crate) fn at(&self, path: &str) -> Result<Url, ClientError> {
        resolve_instance_path(&self.inner.base, path).map_err(ClientError::Origin)
    }

    pub(crate) fn at_origin(&self, path: &str) -> Result<Url, ClientError> {
        resolve_instance_path(&self.inner.origin, path).map_err(ClientError::Origin)
    }

    pub(crate) fn get(&self, url: Url) -> RequestBuilder {
        self.claim(
            self.inner
                .http
                .reqwest()
                .get(url)
                .header(ACCEPT, "application/json"),
        )
    }

    pub(crate) fn post(&self, url: Url) -> RequestBuilder {
        self.claim(
            self.inner
                .http
                .reqwest()
                .post(url)
                .header(ACCEPT, "application/json"),
        )
    }

    pub(crate) fn request(&self, method: reqwest::Method, url: Url) -> RequestBuilder {
        self.claim(
            self.inner
                .http
                .reqwest()
                .request(method, url)
                .header(ACCEPT, "application/json"),
        )
    }

    pub(crate) fn get_bytes(&self, url: Url) -> RequestBuilder {
        self.claim(self.inner.http.reqwest().get(url).header(ACCEPT, "*/*"))
    }

    fn claim(&self, request: RequestBuilder) -> RequestBuilder {
        match &self.client_kind {
            Some(host) => request.header(headers::CLIENT_KIND, host.as_str()),
            None => request,
        }
    }
}

pub(crate) fn push_segments<'a>(
    url: &mut Url,
    segments: impl IntoIterator<Item = &'a str>,
) -> Result<(), ClientError> {
    let mut path = url
        .path_segments_mut()
        .map_err(|()| ClientError::InvalidInput {
            what: "the instance URL cannot carry a path",
        })?;
    path.extend(segments);
    Ok(())
}
