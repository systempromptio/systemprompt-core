//! The gateway paths a gateway route may claim, and a privileged shape's base.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::modules::ApiPaths;

use super::shape::BasePath;

/// The gateway paths a gateway route may claim; an install holds none.
///
/// `OwnPrefixes` claims the built-in gateway prefixes the claiming member
/// holds in the reservation table: each def lies under one of them and under
/// none another member holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GatewayPath {
    BridgeNotifications,
    BridgeSessions,
    OwnPrefixes,
}

impl GatewayPath {
    #[must_use]
    pub const fn path(self) -> &'static str {
        match self {
            Self::BridgeNotifications => ApiPaths::BRIDGE_NOTIFICATIONS,
            Self::BridgeSessions => ApiPaths::BRIDGE_SESSIONS,
            Self::OwnPrefixes => ApiPaths::GATEWAY_BASE,
        }
    }
}

/// A privileged shape's base: an API or web base, or a gateway path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BaseRef {
    Path(BasePath),
    Gateway(GatewayPath),
}

impl BaseRef {
    #[must_use]
    pub const fn path(self) -> &'static str {
        match self {
            Self::Path(base) => base.path(),
            Self::Gateway(_) => ApiPaths::GATEWAY_BASE,
        }
    }
}
