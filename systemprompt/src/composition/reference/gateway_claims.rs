//! The core member that holds each built-in gateway prefix.
//!
//! They are the `gateway-http` inference, bridge and release routes, the
//! `identity-http` bridge credential exchange and the `files-http` bridge
//! Drive feed. A gateway route at the own-prefixes claim lands only under a
//! prefix its member holds here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{BUILTIN_GATEWAY_PREFIXES, GatewayPrefix};

use super::core_id::CoreId;

const fn held(owner: CoreId, prefix: &'static str) -> GatewayPrefix {
    GatewayPrefix::new(owner.id(), prefix)
}

pub(super) const MEMBER_GATEWAY_PREFIXES: &[GatewayPrefix] = &[
    held(CoreId::GatewayHttp, "/"),
    held(CoreId::GatewayHttp, "/models"),
    held(CoreId::GatewayHttp, "/messages"),
    held(CoreId::GatewayHttp, "/responses"),
    held(CoreId::GatewayHttp, "/chat/completions"),
    held(CoreId::GatewayHttp, "/fetch"),
    held(CoreId::GatewayHttp, "/me/provider-credentials"),
    held(CoreId::GatewayHttp, "/otel"),
    held(CoreId::IdentityHttp, "/auth/bridge/pat"),
    held(CoreId::IdentityHttp, "/auth/bridge/session"),
    held(CoreId::IdentityHttp, "/auth/bridge/session-pat"),
    held(CoreId::IdentityHttp, "/auth/bridge/oauth-client"),
    held(CoreId::IdentityHttp, "/auth/bridge/capabilities"),
    held(CoreId::GatewayHttp, "/bridge/pubkey"),
    held(CoreId::GatewayHttp, "/bridge/profile"),
    held(CoreId::GatewayHttp, "/bridge/whoami"),
    held(CoreId::GatewayHttp, "/bridge/manifest"),
    held(CoreId::GatewayHttp, "/bridge/plugins"),
    held(CoreId::GatewayHttp, "/bridge/device"),
    held(CoreId::GatewayHttp, "/bridge/heartbeat"),
    held(CoreId::GatewayHttp, "/bridge/stream"),
    held(CoreId::GatewayHttp, "/bridge/latest"),
    held(CoreId::GatewayHttp, "/bridge/download"),
    held(CoreId::GatewayHttp, "/harness/latest"),
    held(CoreId::GatewayHttp, "/harness/download"),
    held(CoreId::FilesHttp, "/bridge/drive/manifest"),
    held(CoreId::FilesHttp, "/bridge/drive/changes"),
    held(CoreId::FilesHttp, "/bridge/drive/blob"),
    held(CoreId::FilesHttp, "/bridge/drive/commit"),
    held(CoreId::FilesHttp, "/bridge/drive/presence"),
    held(CoreId::FilesHttp, "/bridge/drive/proposals"),
    held(CoreId::FilesHttp, "/bridge/drive/trash"),
    held(CoreId::FilesHttp, "/bridge/drive/move"),
    held(CoreId::FilesHttp, "/bridge/drive/token"),
];

const fn same(left: &str, right: &str) -> bool {
    let (left, right) = (left.as_bytes(), right.as_bytes());
    if left.len() != right.len() {
        return false;
    }
    let mut at = 0;
    while at < left.len() {
        if left[at] != right[at] {
            return false;
        }
        at += 1;
    }
    true
}

const fn each_prefix_held_once() -> bool {
    if MEMBER_GATEWAY_PREFIXES.len() != BUILTIN_GATEWAY_PREFIXES.len() {
        return false;
    }
    let mut at = 0;
    while at < BUILTIN_GATEWAY_PREFIXES.len() {
        let mut holders = 0;
        let mut row = 0;
        while row < MEMBER_GATEWAY_PREFIXES.len() {
            if same(
                MEMBER_GATEWAY_PREFIXES[row].prefix,
                BUILTIN_GATEWAY_PREFIXES[at],
            ) {
                holders += 1;
            }
            row += 1;
        }
        if holders != 1 {
            return false;
        }
        at += 1;
    }
    true
}

const _: () = assert!(
    each_prefix_held_once(),
    "every built-in gateway prefix is held by exactly one core member"
);
