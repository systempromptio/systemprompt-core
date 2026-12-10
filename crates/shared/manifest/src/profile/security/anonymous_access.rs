//! What a caller without an account reaches on the gateway.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

const fn default_anonymous_model_catalog() -> bool {
    true
}

/// What a caller with no account of its own reaches on the gateway
/// (`security.anonymous_access`).
///
/// The web session every visitor is given carries a signed token of an
/// anonymous account. With `gateway` off, the default, the gateway refuses that
/// token wherever it verifies a credential: inference, token counting,
/// telemetry ingest and every bridge route. `model_catalog` is whether
/// `GET /v1/models` and the gateway root answer a caller that presents no
/// credential; it is on by default, as the catalogue has always been open, and
/// with it off they want the credential inference wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnonymousAccessConfig {
    #[serde(default)]
    pub gateway: bool,

    #[serde(default = "default_anonymous_model_catalog")]
    pub model_catalog: bool,
}

impl Default for AnonymousAccessConfig {
    fn default() -> Self {
        Self {
            gateway: false,
            model_catalog: default_anonymous_model_catalog(),
        }
    }
}

impl AnonymousAccessConfig {
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
