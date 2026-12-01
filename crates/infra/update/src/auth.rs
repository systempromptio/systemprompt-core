//! How a feed or download request is authenticated.
//!
//! The bridge passes its gateway bearer and the harness its instance session
//! token; either can supply its own [`FeedAuth`] that sets whatever headers
//! it needs. A desktop app below its instance's floor has no session yet and
//! reads the feed as [`Anonymous`]; the instance serves it the platform its
//! discovery document offers.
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

/// No credential: the request goes as built.
#[derive(Debug, Clone, Copy, Default)]
pub struct Anonymous;

impl FeedAuth for Anonymous {
    fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request
    }
}

impl FeedAuth for BearerAuth {
    fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        request.bearer_auth(&self.0)
    }
}
