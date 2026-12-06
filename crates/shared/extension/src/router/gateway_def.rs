//! Where a gateway route def may land.
//!
//! A gateway route def at a gateway path claim is confined to that path: its
//! gateway-relative path lies within the claim, and no built-in gateway prefix
//! covers it ([`refused_gateway_def`]). A def at the
//! [`GatewayPath::OwnPrefixes`] claim lies under a built-in gateway prefix
//! its owner holds in the reservation table, and the longest prefix covering it
//! is the owner's ([`refused_own_prefix_def`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::base_ref::GatewayPath;
use super::overlap::path_covers;
use super::shape::RouteDef;
use crate::reserved::{BUILTIN_GATEWAY_PREFIXES, Reservations};
use systemprompt_models::modules::ApiPaths;

/// Why a gateway route def is refused at the gateway path its set claims.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayDefRefusal {
    UnderBuiltin { path: String, builtin: &'static str },
    OutsideClaim { path: String, claimed: &'static str },
}

#[must_use]
pub fn refused_gateway_def(claimed: GatewayPath, def: &RouteDef) -> Option<GatewayDefRefusal> {
    let path = def.path.as_str();
    if let Some(builtin) = BUILTIN_GATEWAY_PREFIXES
        .iter()
        .copied()
        .find(|builtin| path_covers(builtin, path))
    {
        return Some(GatewayDefRefusal::UnderBuiltin {
            path: path.to_owned(),
            builtin,
        });
    }
    let claim = match claimed {
        GatewayPath::OwnPrefixes => ApiPaths::GATEWAY_BASE,
        GatewayPath::BridgeNotifications | GatewayPath::BridgeSessions => {
            ApiPaths::gateway_relative(claimed.path())
        },
    };
    (claimed == GatewayPath::OwnPrefixes || !path_covers(claim, path)).then(|| {
        GatewayDefRefusal::OutsideClaim {
            path: path.to_owned(),
            claimed: claim,
        }
    })
}

#[must_use]
pub fn refused_own_prefix_def(
    table: Reservations,
    owner: &str,
    def: &RouteDef,
) -> Option<GatewayDefRefusal> {
    let path = def.path.as_str();
    let held = table
        .gateway_prefixes()
        .filter(|row| path_covers(row.prefix, path))
        .max_by_key(|row| row.prefix.len());
    match held {
        Some(row) if row.owner == owner => None,
        Some(row) => Some(GatewayDefRefusal::UnderBuiltin {
            path: path.to_owned(),
            builtin: row.prefix,
        }),
        None => Some(GatewayDefRefusal::OutsideClaim {
            path: path.to_owned(),
            claimed: ApiPaths::GATEWAY_BASE,
        }),
    }
}
