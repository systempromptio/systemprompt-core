//! A device's side of the local sessions it runs, on the instance's
//! `/v1/bridge/sessions` routes: the upload of a session's log, the read of
//! its engine changes, the index of the device's own sessions, the control
//! queued for the device after a cursor, and its acknowledgement.
//!
//! Each call presents the user's JWT and the enrolled device credential
//! together; the instance answers only when both name the same user. An
//! answer the instance gives on purpose (`400`, `403`, `404`, `409`,
//! `422`, or a `401` that refuses the device credential) is a
//! [`SessionRefusal`] with its `error_key`, never a [`ClientError`], so a
//! refused device or session is not read as a refused session token.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use systemprompt_identifiers::ContextId;
use systemprompt_identifiers::headers::DEVICE_CREDENTIAL;
use systemprompt_models::ApiPaths;
use systemprompt_models::sessions::{
    ControlAck, ControlBatch, DeviceEngineIndex, EngineChanges, PublishAck, PublishBatch,
};

use crate::client::error::ClientError;
use crate::client::http::{Answer, SMALL_BODY, decode, exchange, failure, rejection_key};
use crate::client::instance::SpClient;
use crate::protocol::{DeviceCredential, Jwt};

const EVENTS_ENDPOINT: &str = "POST /v1/bridge/sessions/{context_id}/events";
const ENGINE_ENDPOINT: &str = "GET /v1/bridge/sessions/{context_id}/engine";
const INDEX_ENDPOINT: &str = "GET /v1/bridge/sessions/engine";
const CONTROL_ENDPOINT: &str = "GET /v1/bridge/sessions/control";
const ACK_ENDPOINT: &str = "POST /v1/bridge/sessions/control/ack";

const SESSIONS_TIMEOUT: Duration = Duration::from_secs(20);
const CONTROL_BODY: usize = 4 * 1024 * 1024;
const ENGINE_BODY: usize = 256 * 1024 * 1024;
const REFUSED: [u16; 5] = [400, 403, 404, 409, 422];
const DEVICE_REFUSED_KEY: &str = "invalid_device_credential";

/// The instance answered and would not take the request: its status and the
/// `error_key` it named.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the instance refused the session request ({status})")]
pub struct SessionRefusal {
    pub status: u16,
    pub error_key: Option<String>,
}

impl SessionRefusal {
    #[must_use]
    pub fn refuses_device(&self) -> bool {
        self.status == 401 && self.error_key.as_deref() == Some(DEVICE_REFUSED_KEY)
    }
}

/// An answer of a session route: the value, or the instance's refusal.
pub type SessionAnswer<T> = Result<T, SessionRefusal>;

impl SpClient {
    pub async fn publish_session(
        &self,
        jwt: &Jwt,
        device: &DeviceCredential,
        context_id: &ContextId,
        batch: &PublishBatch,
    ) -> Result<SessionAnswer<PublishAck>, ClientError> {
        let path = ApiPaths::bridge_session_events(context_id);
        let request = self
            .post(self.at(&path)?)
            .bearer_auth(jwt.expose())
            .header(DEVICE_CREDENTIAL, device.expose())
            .json(batch);
        let answer = exchange(EVENTS_ENDPOINT, request, SESSIONS_TIMEOUT, SMALL_BODY).await?;
        match settled(EVENTS_ENDPOINT, &answer, 200)? {
            Ok(()) => decode(EVENTS_ENDPOINT, &answer).map(Ok),
            Err(refusal) => Ok(Err(refusal)),
        }
    }

    pub async fn session_engine_changes(
        &self,
        jwt: &Jwt,
        device: &DeviceCredential,
        context_id: &ContextId,
    ) -> Result<SessionAnswer<EngineChanges>, ClientError> {
        let path = ApiPaths::bridge_session_engine(context_id);
        let request = self
            .get(self.at(&path)?)
            .bearer_auth(jwt.expose())
            .header(DEVICE_CREDENTIAL, device.expose());
        let answer = exchange(ENGINE_ENDPOINT, request, SESSIONS_TIMEOUT, ENGINE_BODY).await?;
        match settled(ENGINE_ENDPOINT, &answer, 200)? {
            Ok(()) => decode(ENGINE_ENDPOINT, &answer).map(Ok),
            Err(refusal) => Ok(Err(refusal)),
        }
    }

    pub async fn session_engine_index(
        &self,
        jwt: &Jwt,
        device: &DeviceCredential,
    ) -> Result<SessionAnswer<DeviceEngineIndex>, ClientError> {
        let request = self
            .get(self.at(ApiPaths::BRIDGE_SESSION_ENGINE_INDEX)?)
            .bearer_auth(jwt.expose())
            .header(DEVICE_CREDENTIAL, device.expose());
        let answer = exchange(INDEX_ENDPOINT, request, SESSIONS_TIMEOUT, ENGINE_BODY).await?;
        match settled(INDEX_ENDPOINT, &answer, 200)? {
            Ok(()) => decode(INDEX_ENDPOINT, &answer).map(Ok),
            Err(refusal) => Ok(Err(refusal)),
        }
    }

    pub async fn session_controls(
        &self,
        jwt: &Jwt,
        device: &DeviceCredential,
        after: Option<u64>,
    ) -> Result<SessionAnswer<ControlBatch>, ClientError> {
        let mut url = self.at(ApiPaths::BRIDGE_SESSION_CONTROL)?;
        if let Some(after) = after {
            url.query_pairs_mut()
                .append_pair("after", &after.to_string());
        }
        let request = self
            .get(url)
            .bearer_auth(jwt.expose())
            .header(DEVICE_CREDENTIAL, device.expose());
        let answer = exchange(CONTROL_ENDPOINT, request, SESSIONS_TIMEOUT, CONTROL_BODY).await?;
        match settled(CONTROL_ENDPOINT, &answer, 200)? {
            Ok(()) => decode(CONTROL_ENDPOINT, &answer).map(Ok),
            Err(refusal) => Ok(Err(refusal)),
        }
    }

    pub async fn acknowledge_session_controls(
        &self,
        jwt: &Jwt,
        device: &DeviceCredential,
        through: u64,
    ) -> Result<SessionAnswer<()>, ClientError> {
        let request = self
            .post(self.at(ApiPaths::BRIDGE_SESSION_CONTROL_ACK)?)
            .bearer_auth(jwt.expose())
            .header(DEVICE_CREDENTIAL, device.expose())
            .json(&ControlAck { through });
        let answer = exchange(ACK_ENDPOINT, request, SESSIONS_TIMEOUT, SMALL_BODY).await?;
        settled(ACK_ENDPOINT, &answer, 204)
    }
}

fn settled(
    endpoint: &'static str,
    answer: &Answer,
    expected: u16,
) -> Result<SessionAnswer<()>, ClientError> {
    let status = answer.status.as_u16();
    if status == expected {
        return Ok(Ok(()));
    }
    let refusal = SessionRefusal {
        status,
        error_key: rejection_key(&answer.body),
    };
    if REFUSED.contains(&status) || refusal.refuses_device() {
        return Ok(Err(refusal));
    }
    Err(failure(endpoint, answer))
}
