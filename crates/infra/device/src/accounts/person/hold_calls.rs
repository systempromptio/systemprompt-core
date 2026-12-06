//! A [`PersonHold`]'s calls: the only way its UI-session token leaves the
//! device.
//!
//! A call names a request path; one that is not a [`PersonRoute`], before or
//! after it is resolved against the instance, is refused before anything is
//! sent. A call may name the revision it was made over, sent as `If-Match`,
//! the one header a person route reads beside the body's media type. The token
//! is renewed when it is about to expire, and once more after the instance
//! refuses it with `401`; a second refusal of the token ends the person
//! session. A `401` whose challenge asks for a more recent sign-in is answered
//! as [`PersonAnswer::step_up`] at once: no renewal satisfies it, and the
//! session stays held.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use reqwest::Method;
use reqwest::header::{CONTENT_TYPE, IF_MATCH};
use systemprompt_identifiers::DocumentRevisionId;
use systemprompt_models::bridge::person_routes::PersonRoute;

use crate::client::http::{DEFAULT_TIMEOUT, exchange};
use crate::client::{ClientError, CredentialError, Freshness};
use crate::protocol::Jwt;

use super::challenge::{PersonStepUp, Refusal};
use super::hold::PersonHold;

const PERSON_CALL: &str = "a person route";
const CALL_BODY_LIMIT: usize = 16 * 1024 * 1024;
const RENEW_MARGIN: Duration = Duration::from_secs(30);

/// A request to one of the person routes, and the revision it was made over
/// when the route takes one.
#[derive(Debug, Clone)]
pub struct PersonRequest {
    pub method: Method,
    pub path: String,
    pub body: Option<PersonBody>,
    pub if_match: Option<DocumentRevisionId>,
}

/// A request body and its media type.
#[derive(Debug, Clone)]
pub struct PersonBody {
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// What the instance answered a person call, and whether a `401` asked for a
/// more recent sign-in.
#[derive(Debug, Clone)]
pub struct PersonAnswer {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
    pub step_up: Option<PersonStepUp>,
}

/// Why a person call was not answered.
#[derive(Debug, thiserror::Error)]
pub enum PersonCallError {
    #[error("the path is not a route that takes the person's session")]
    NotPersonRoute,
    #[error("no person session is held")]
    Absent,
    #[error("the person's session token could not be had")]
    Credential(#[source] CredentialError),
    #[error("the instance could not be reached")]
    Client(#[source] Box<ClientError>),
}

impl PersonHold {
    pub async fn call(&self, request: &PersonRequest) -> Result<PersonAnswer, PersonCallError> {
        if PersonRoute::admitting(&request.path).is_none() {
            tracing::warn!("a person call to a route outside the person routes was refused");
            return Err(PersonCallError::NotPersonRoute);
        }
        if !self.is_held() {
            return Err(PersonCallError::Absent);
        }
        let token = self
            .access(Freshness::ValidFor(RENEW_MARGIN))
            .await
            .map_err(PersonCallError::Credential)?;
        let (answer, refusal) = self.send(request, &token).await?;
        if refusal != Some(Refusal::Token) {
            return Ok(answer);
        }
        let fresh = self
            .access(Freshness::Fresh)
            .await
            .map_err(PersonCallError::Credential)?;
        let (answer, refusal) = self.send(request, &fresh).await?;
        if refusal == Some(Refusal::Token) {
            tracing::warn!(
                "the instance refused a fresh UI-session token; ending the person session"
            );
            self.end();
        }
        Ok(answer)
    }

    async fn send(
        &self,
        request: &PersonRequest,
        token: &Jwt,
    ) -> Result<(PersonAnswer, Option<Refusal>), PersonCallError> {
        let instance = &self.inner.parts.instance;
        let url = instance
            .at(&request.path)
            .map_err(|error| PersonCallError::Client(Box::new(error)))?;
        if PersonRoute::admitting(url.path()).is_none() {
            tracing::warn!("a person call resolved outside the person routes and was refused");
            return Err(PersonCallError::NotPersonRoute);
        }
        let mut builder = instance
            .request(request.method.clone(), url)
            .bearer_auth(token.expose());
        if let Some(base) = &request.if_match {
            builder = builder.header(IF_MATCH, format!("\"{}\"", base.as_str()));
        }
        if let Some(body) = &request.body {
            builder = builder
                .header(CONTENT_TYPE, body.content_type.as_str())
                .body(body.bytes.clone());
        }
        let answer = exchange(PERSON_CALL, builder, DEFAULT_TIMEOUT, CALL_BODY_LIMIT)
            .await
            .map_err(|error| PersonCallError::Client(Box::new(error)))?;
        let content_type = answer
            .headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        let refusal = (answer.status == reqwest::StatusCode::UNAUTHORIZED)
            .then(|| Refusal::of(&answer.headers));
        let step_up = match refusal {
            Some(Refusal::StepUp(step_up)) => Some(step_up),
            Some(Refusal::Token) | None => None,
        };
        Ok((
            PersonAnswer {
                status: answer.status.as_u16(),
                content_type,
                body: answer.body,
                step_up,
            },
            refusal,
        ))
    }
}
