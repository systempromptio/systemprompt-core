//! The JWT contract between the client and whoever holds the account's
//! credentials.
//!
//! The client never holds a credential; a [`CredentialSource`] (implemented by
//! the accounts crate) hands out JWTs on demand. [`with_jwt`] runs one call
//! with a token, and when the instance refuses it, mints a fresh one and runs
//! the call once more. A fresh token refused again is the route's refusal,
//! not the credential's: the call fails with [`ClientError::RouteRefused`]
//! naming the route and the account stays signed in. Only the session
//! endpoint refusing the credential itself (a refused mint or refresh) signs
//! the account out, inside the source. A session mismatch earns the same
//! single retry but is not a refusal of the credential.
//!
//! A [`DeviceTokenSource`] (implemented by the same crate) hands out the
//! device token of the account's current sign-in, the credential the Drive sync
//! trades for its own sync token.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::time::Duration;

use crate::protocol::Jwt;

use crate::client::error::ClientError;

const REUSE_MARGIN: Duration = Duration::from_secs(60);

/// How fresh a JWT the caller needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    Any,
    ValidFor(Duration),
    Fresh,
}

/// Why no JWT could be handed out.
#[derive(Debug, thiserror::Error)]
pub enum CredentialError {
    #[error("no account is signed in")]
    SignedOut,
    #[error("the OS secure store does not open the credential")]
    Insecure,
    #[error("the instance refused the stored credential")]
    Refused,
    #[error("a session token could not be minted")]
    Mint(#[source] Box<ClientError>),
}

/// Hands out JWTs for one account. Implementations mint from the sealed PAT,
/// cache in memory and renew.
///
/// `jwt` answers with a token at least as fresh as asked (`Freshness::Fresh`
/// always mints a new one); `rejected` is told when the inference gateway
/// refused a freshly minted token on a governed model call. It is a report,
/// not a sign-out: the call fails and the account stays signed in. It uses
/// `#[async_trait]` because callers hold it as `dyn CredentialSource`.
#[async_trait::async_trait]
pub trait CredentialSource: Send + Sync {
    async fn jwt(&self, freshness: Freshness) -> Result<Jwt, CredentialError>;

    async fn rejected(&self);
}

/// Hands out the device token of the account's current sign-in, the credential
/// the Drive sync trades for its own. Implemented by the accounts crate; the
/// token is kept in memory only.
///
/// `device_token` answers `None` when the sign-in returned no device token;
/// `device_token_refused` is told when the instance refused it in the trade for
/// a sync token. It uses `#[async_trait]` because the sync holds it as
/// `dyn DeviceTokenSource`.
#[async_trait::async_trait]
pub trait DeviceTokenSource: Send + Sync {
    async fn device_token(&self) -> Result<Option<Jwt>, CredentialError>;

    async fn device_token_refused(&self);
}

pub async fn with_jwt<S, T, F, Fut>(source: &S, mut call: F) -> Result<T, ClientError>
where
    S: CredentialSource + ?Sized,
    F: FnMut(Jwt) -> Fut,
    Fut: Future<Output = Result<T, ClientError>>,
{
    let jwt = source
        .jwt(Freshness::ValidFor(REUSE_MARGIN))
        .await
        .map_err(ClientError::Credential)?;
    match call(jwt).await {
        Err(error) if error.refuses_token() => {
            tracing::debug!(error = %error, "session token refused; minting a fresh one");
            let fresh = source
                .jwt(Freshness::Fresh)
                .await
                .map_err(ClientError::Credential)?;
            match call(fresh).await {
                Err(ClientError::Unauthorized {
                    endpoint,
                    error_key,
                }) => {
                    tracing::warn!(
                        route = endpoint,
                        "a route refused a freshly minted session token; the account stays signed in"
                    );
                    Err(ClientError::RouteRefused {
                        endpoint,
                        error_key,
                    })
                },
                second => second,
            }
        },
        other => other,
    }
}
