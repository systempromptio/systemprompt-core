//! Which admitted sets the server places without the composition's request
//! extensions: the bases moved from the server's own mount, and the
//! well-known group only at the web root.

use systemprompt_api::services::server::routes::carries_composition_extensions;
use systemprompt_extension::RouteGroup;
use systemprompt_extension::router::{ApiBase, BasePath, BaseRef, WebBase};

const ROOT: BaseRef = BaseRef::Path(BasePath::Web(WebBase::Root));

#[test]
fn the_well_known_set_at_the_web_root_is_undecorated() {
    assert!(!carries_composition_extensions(ROOT, RouteGroup::WellKnown));
    assert!(!carries_composition_extensions(
        BaseRef::Path(BasePath::Api(ApiBase::Sync)),
        RouteGroup::ContentAndMisc
    ));
}

#[test]
fn a_well_known_set_at_another_base_is_still_decorated() {
    assert!(carries_composition_extensions(
        BaseRef::Path(BasePath::Api(ApiBase::Extension("/api/probe"))),
        RouteGroup::WellKnown
    ));
    assert!(carries_composition_extensions(
        ROOT,
        RouteGroup::ContentAndMisc
    ));
}
