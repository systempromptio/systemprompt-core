//! [`GovernedSync`]: the routines API of the signed-in instance, at the root the
//! host configures, with the account's JWT.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::Method;
use reqwest::header::{ACCEPT, CONTENT_TYPE, IF_MATCH};
use systemprompt_device::client::{
    ClientError, CredentialSource, HttpClient, SpClient, TransportFailure, with_jwt,
};
use systemprompt_device::protocol::Jwt;
use systemprompt_device::protocol::origin::resolve_instance_path;

use super::{SyncAnswer, SyncCall, SyncExchange};

const ENDPOINT: &str = "routines API";
const TIMEOUT: Duration = Duration::from_secs(30);

/// One account's routines API over HTTP. Cheap to clone.
#[derive(Clone)]
pub struct GovernedSync {
    instance: SpClient,
    root: String,
    http: HttpClient,
    credentials: Arc<dyn CredentialSource>,
}

impl std::fmt::Debug for GovernedSync {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GovernedSync")
            .field("instance", &self.instance.base())
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl GovernedSync {
    pub fn new(
        instance: &SpClient,
        routines_path: &str,
        http: HttpClient,
        credentials: Arc<dyn CredentialSource>,
    ) -> Self {
        Self {
            instance: instance.clone(),
            root: routines_path.trim_end_matches('/').to_owned(),
            http,
            credentials,
        }
    }

    async fn send(&self, call: &SyncCall, jwt: Jwt) -> Result<SyncAnswer, ClientError> {
        let path = format!("{}{}", self.root, call.path);
        let mut url =
            resolve_instance_path(self.instance.base(), &path).map_err(ClientError::Origin)?;
        if !call.query.is_empty() {
            url.query_pairs_mut().extend_pairs(&call.query);
        }
        let method = Method::from_bytes(call.method.as_bytes()).map_err(|_unknown| {
            ClientError::InvalidInput {
                what: "the routines call has no HTTP method",
            }
        })?;
        let mut request = self
            .http
            .reqwest()
            .request(method, url)
            .bearer_auth(jwt.expose())
            .header(ACCEPT, "application/json")
            .timeout(TIMEOUT);
        if let Some(tag) = &call.if_match {
            request = request.header(IF_MATCH, tag.as_str());
        }
        if let Some(body) = &call.body {
            request = request
                .header(CONTENT_TYPE, "application/json")
                .body(body.clone());
        }
        let response = request.send().await.map_err(unreachable)?;
        let status = response.status().as_u16();
        if status == 401 {
            return Err(ClientError::Unauthorized {
                endpoint: ENDPOINT,
                error_key: None,
            });
        }
        let body = response.bytes().await.map_err(unreachable)?;
        Ok(SyncAnswer {
            status,
            body: body.to_vec(),
        })
    }
}

#[async_trait]
impl SyncExchange for GovernedSync {
    async fn exchange(&self, call: SyncCall) -> Option<SyncAnswer> {
        let call = &call;
        match with_jwt(&*self.credentials, |jwt| self.send(call, jwt)).await {
            Ok(answer) => Some(answer),
            Err(error) => {
                tracing::debug!(error = %error, "the routines API did not answer");
                None
            },
        }
    }
}

fn unreachable(error: reqwest::Error) -> ClientError {
    ClientError::Unreachable {
        endpoint: ENDPOINT,
        cause: TransportFailure::Request(error.without_url()),
    }
}
