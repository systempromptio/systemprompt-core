//! Axum extractors for OAuth handler state.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{FromRef, FromRequestParts};
use axum::response::Response;
use http::request::Parts;
use systemprompt_oauth::OAuthState;
use systemprompt_oauth::repository::OAuthRepository;

#[derive(Debug)]
pub struct OAuthRepo(pub OAuthRepository);

impl<S> FromRequestParts<S> for OAuthRepo
where
    OAuthState: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Response;

    #[expect(
        clippy::unused_async_trait_impl,
        reason = "async signature required by the FromRequestParts trait; this \
                  extractor constructs the repository synchronously"
    )]
    async fn from_request_parts(_parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self(OAuthState::from_ref(state).oauth_repository().clone()))
    }
}
