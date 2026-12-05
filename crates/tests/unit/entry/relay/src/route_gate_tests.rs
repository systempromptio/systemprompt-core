//! The host gate in front of the relay routes. The pairing token, the
//! `sprd1_` and `sprm1_` credentials and the `relay-mobile` token are not
//! tokens the host's context middleware knows, so every credentialed relay
//! route is handler-verified, naming the credential its handler checks, with
//! the handler-resolved context and no bearer window (which would read the
//! bearer as a JWT before the handler). Only the phone's sign-in steps, the
//! routes the relay route member's public privileged shape pins, are public.

use systemprompt_extension::router::{ApiBase, BasePath, BaseRef};
use systemprompt_extension::{AuthzPolicy, ContextKind, HandlerVerifier};
use systemprompt_relay_entry::mount::RELAY_BASE_PATH;
use systemprompt_relay_entry::paths::{
    DESKTOP_SOCKET, DEVICE, DEVICE_SOCKET, DEVICES, MOBILE_AUTHORIZE, MOBILE_DECISION,
    MOBILE_DISCOVERY, MOBILE_REFRESH, MOBILE_REVOKE, MOBILE_SESSION, MOBILE_TOKEN, PAIRING_CLAIM,
    PAIRINGS,
};
use systemprompt_relay_entry::relay_routes;

fn expected(method: &str, path: &str) -> Option<HandlerVerifier> {
    let table: [(&str, &str, Option<HandlerVerifier>); 13] = [
        (
            "GET",
            DESKTOP_SOCKET,
            Some(HandlerVerifier::RelayPersonToken),
        ),
        ("POST", PAIRINGS, Some(HandlerVerifier::RelayPersonToken)),
        ("GET", DEVICES, Some(HandlerVerifier::RelayPersonToken)),
        ("DELETE", DEVICE, Some(HandlerVerifier::RelayPersonToken)),
        (
            "GET",
            DEVICE_SOCKET,
            Some(HandlerVerifier::RelayDeviceCredential),
        ),
        (
            "POST",
            MOBILE_REFRESH,
            Some(HandlerVerifier::RelayMobileCredential),
        ),
        (
            "POST",
            MOBILE_REVOKE,
            Some(HandlerVerifier::RelayMobileCredential),
        ),
        (
            "GET",
            MOBILE_SESSION,
            Some(HandlerVerifier::RelayMobileToken),
        ),
        (
            "POST",
            PAIRING_CLAIM,
            Some(HandlerVerifier::RelayPairingToken),
        ),
        ("GET", MOBILE_DISCOVERY, None),
        ("GET", MOBILE_AUTHORIZE, None),
        ("POST", MOBILE_DECISION, None),
        ("POST", MOBILE_TOKEN, None),
    ];
    table
        .iter()
        .find(|(m, p, _)| *m == method && *p == path)
        .unwrap_or_else(|| panic!("{method} {path} is not a relay route"))
        .2
}

#[test]
fn every_credentialed_relay_route_names_its_verifier() {
    let set = relay_routes();
    assert_eq!(set.base(), BaseRef::Path(RELAY_BASE_PATH));
    assert_eq!(RELAY_BASE_PATH, BasePath::Api(ApiBase::Relay));
    let defs = set.defs();
    assert_eq!(defs.len(), 13, "{defs:?}");
    for def in defs {
        let method = def.method.to_string();
        let spec = (def.spec.policy, def.spec.context);
        match expected(&method, def.path.as_str()) {
            Some(verifier) => assert_eq!(
                spec,
                (
                    AuthzPolicy::handler_verified(verifier),
                    ContextKind::HandlerResolved
                ),
                "{def:?}"
            ),
            None => assert_eq!(
                spec,
                (AuthzPolicy::public(), ContextKind::Public),
                "{def:?}"
            ),
        }
        assert!(!def.spec.limits.rate.bearer_window, "{def:?}");
    }
}

#[test]
fn the_public_relay_routes_are_exactly_the_pinned_sign_in_steps() {
    let public: Vec<(String, &str)> = relay_routes()
        .defs()
        .iter()
        .filter(|def| def.spec.policy == AuthzPolicy::public())
        .map(|def| (def.method.to_string(), def.path.as_str()))
        .collect();
    let pinned: Vec<(String, &str)> = systemprompt::composition::reservations()
        .shapes()
        .filter(|shape| shape.owner == "relay-http" && shape.shape.policy == AuthzPolicy::public())
        .filter_map(|shape| shape.routes)
        .flatten()
        .map(|(method, path)| (method.to_string(), *path))
        .collect();
    assert_eq!(public, pinned);
}
