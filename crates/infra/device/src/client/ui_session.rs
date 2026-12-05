//! The person's UI session: the `person_ui` client a device signs in as, the
//! request it adds to the device-link page, and its two token-endpoint grants.
//!
//! A device link redeemed with a PKCE request carries a `ui_code`; the client
//! that holds the verifier redeems it at the token endpoint for a UI-session
//! token and a refresh token, and later rotates the refresh token for a new
//! pair, presenting the device's PAT beside it (the session is bound to that
//! device key). Signing the person out revokes the refresh token's family with
//! the UI-session token as the bearer. The UI-session token is the person on
//! the instance's person routes; the device's PAT and the session tokens minted
//! from it stay an agent. A `400` or `401` from the token endpoint means the
//! grant no longer stands ([`ClientError::ends_ui_session`]); anything else may
//! be retried.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, TimeDelta, Utc};
use systemprompt_identifiers::ClientId;
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::gateway::{
    DEVICE_LINK_UI_CLIENT_ID, DEVICE_LINK_UI_CODE_CHALLENGE, DEVICE_LINK_UI_CODE_CHALLENGE_METHOD,
    DEVICE_LINK_UI_REDIRECT_URI, DEVICE_LINK_UI_SCOPE, UI_REFRESH_DEVICE_PAT,
};
use url::Url;

use crate::protocol::wire::{SessionPatResponse, UiSessionAnswer};
use crate::protocol::{Jwt, Pat, RefreshToken, UiCode};

use crate::client::error::ClientError;
use crate::client::http::{DEFAULT_TIMEOUT, SMALL_BODY, decode, exchange, failure};
use crate::client::instance::SpClient;

const TOKEN_ENDPOINT: &str = "POST /api/v1/core/oauth/token";
const REVOKE_ENDPOINT: &str = "POST /api/v1/core/oauth/revoke";
const S256: &str = "S256";

/// The operator's `person_ui` OAuth client this build signs the person in as.
///
/// `client_id` and `redirect_uri` must match the client declared in the
/// instance's `services/identity/*.yaml` (a public client, loopback or
/// private-use-scheme redirect); `scope` must be one the client declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonUiClient {
    pub client_id: ClientId,
    pub redirect_uri: String,
    pub scope: String,
}

/// What a device-link code redeemed for: the device's PAT and, when the link
/// was approved for a `person_ui` client, the UI session's authorization code.
#[derive(Debug, Clone)]
pub struct ExchangedCode {
    pub pat: Pat,
    pub ui_code: Option<UiCode>,
}

/// A UI-session token, when it expires, and the refresh token that renews it
/// (absent when the instance did not rotate it).
#[derive(Debug, Clone)]
pub struct UiSession {
    pub access: Jwt,
    pub expires_at: DateTime<Utc>,
    pub refresh: Option<RefreshToken>,
}

impl From<SessionPatResponse> for ExchangedCode {
    fn from(response: SessionPatResponse) -> Self {
        Self {
            pat: response.pat,
            ui_code: response.ui_code,
        }
    }
}

impl PersonUiClient {
    #[must_use]
    pub fn device_link_page(&self, mut page: Url, code_challenge: &str) -> Url {
        page.query_pairs_mut()
            .append_pair(DEVICE_LINK_UI_CLIENT_ID, self.client_id.as_str())
            .append_pair(DEVICE_LINK_UI_REDIRECT_URI, &self.redirect_uri)
            .append_pair(DEVICE_LINK_UI_SCOPE, &self.scope)
            .append_pair(DEVICE_LINK_UI_CODE_CHALLENGE, code_challenge)
            .append_pair(DEVICE_LINK_UI_CODE_CHALLENGE_METHOD, S256);
        page
    }
}

impl SpClient {
    pub async fn redeem_ui_code(
        &self,
        client: &PersonUiClient,
        code: &UiCode,
        verifier: &str,
    ) -> Result<UiSession, ClientError> {
        let form = [
            ("grant_type", "authorization_code"),
            ("code", code.expose()),
            ("client_id", client.client_id.as_str()),
            ("redirect_uri", client.redirect_uri.as_str()),
            ("code_verifier", verifier),
        ];
        self.ui_token(&form).await
    }

    pub async fn refresh_ui_session(
        &self,
        client: &PersonUiClient,
        refresh: &RefreshToken,
        device: &Pat,
    ) -> Result<UiSession, ClientError> {
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh.expose()),
            ("client_id", client.client_id.as_str()),
            (UI_REFRESH_DEVICE_PAT, device.expose()),
        ];
        self.ui_token(&form).await
    }

    pub async fn revoke_ui_session(
        &self,
        bearer: &Jwt,
        refresh: &RefreshToken,
    ) -> Result<(), ClientError> {
        let form = [
            ("token", refresh.expose()),
            ("token_type_hint", "refresh_token"),
        ];
        let request = self
            .post(self.at(ApiPaths::OAUTH_REVOKE)?)
            .bearer_auth(bearer.expose())
            .form(&form);
        let answer = exchange(REVOKE_ENDPOINT, request, DEFAULT_TIMEOUT, SMALL_BODY).await?;
        if answer.status.as_u16() != 200 {
            return Err(failure(REVOKE_ENDPOINT, &answer));
        }
        Ok(())
    }

    async fn ui_token(&self, form: &[(&str, &str)]) -> Result<UiSession, ClientError> {
        let request = self.post(self.at(ApiPaths::OAUTH_TOKEN)?).form(form);
        let answer = exchange(TOKEN_ENDPOINT, request, DEFAULT_TIMEOUT, SMALL_BODY).await?;
        if answer.status.as_u16() != 200 {
            return Err(failure(TOKEN_ENDPOINT, &answer));
        }
        let answer: UiSessionAnswer = decode(TOKEN_ENDPOINT, &answer)?;
        let now = Utc::now();
        let expires_at = answer.access_token.expires_at().unwrap_or_else(|| {
            TimeDelta::try_seconds(answer.expires_in.max(0))
                .and_then(|lifetime| now.checked_add_signed(lifetime))
                .unwrap_or(now)
        });
        Ok(UiSession {
            access: answer.access_token,
            expires_at,
            refresh: answer.refresh_token,
        })
    }
}

impl ClientError {
    #[must_use]
    pub const fn ends_ui_session(&self) -> bool {
        matches!(
            self,
            Self::Unauthorized { .. }
                | Self::Protocol {
                    status: Some(400),
                    ..
                }
        )
    }
}
