//! How a feed or download request is authenticated. The bridge passes its
//! gateway bearer and the harness its instance session token; either can
//! supply its own [`FeedAuth`] that sets whatever headers it needs.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// Adds the caller's credentials to a feed or download request.
pub trait FeedAuth: Send + Sync {
    fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder;
}

/// A bearer token sent as `Authorization: Bearer <token>`.
pub struct BearerAuth(String);

impl BearerAuth {
    #[must_use]
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }
}

impl std::fmt::Debug for BearerAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BearerAuth(<redacted>)")
    }
}

impl FeedAuth for BearerAuth {
    fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request.bearer_auth(&self.0)
    }
}
