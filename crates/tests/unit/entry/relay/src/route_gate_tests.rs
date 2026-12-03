//! The host gate in front of the relay routes. The pairing token, the
//! `sprd1_` and `sprm1_` credentials and the `relay-mobile` token are not
//! tokens the host's context middleware knows, so every relay route must be
//! declared public with the public context (the host's session middleware
//! gives such a request an anonymous context and never reads its
//! `Authorization` header) and no bearer window, which would read the
//! bearer as a JWT before the handler.

use systemprompt_extension::router::{BasePath, BaseRef};
use systemprompt_extension::{AuthzPolicy, ContextKind};
use systemprompt_relay_entry::mount::RELAY_BASE_PATH;
use systemprompt_relay_entry::relay_routes;

#[test]
fn every_relay_route_leaves_its_bearer_to_the_handler() {
    let set = relay_routes();
    assert_eq!(set.base(), BaseRef::Path(RELAY_BASE_PATH));
    assert!(matches!(RELAY_BASE_PATH, BasePath::Api(_)));
    let defs = set.defs();
    assert_eq!(defs.len(), 13, "{defs:?}");
    for def in defs {
        assert_eq!(
            (def.spec.policy, def.spec.context),
            (AuthzPolicy::public(), ContextKind::Public),
            "{def:?}"
        );
        assert!(!def.spec.limits.rate.bearer_window, "{def:?}");
    }
}
