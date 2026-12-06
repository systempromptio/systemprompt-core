//! Which admitted sets the server places without the composition's request
//! extensions: the bases moved from the server's own mount, and the
//! well-known and OAuth groups only at the web root.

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

#[test]
fn the_identity_issue_public_link_and_folder_sets_and_the_passkey_page_are_undecorated() {
    for base in [
        ApiBase::Oauth,
        ApiBase::Sso,
        ApiBase::CoreUsers,
        ApiBase::Issues,
        ApiBase::PublicDocumentLinks,
        ApiBase::DocumentFolders,
        ApiBase::Documents,
        ApiBase::Uploads,
    ] {
        assert!(!carries_composition_extensions(
            BaseRef::Path(BasePath::Api(base)),
            RouteGroup::Oauth
        ));
    }
    assert!(!carries_composition_extensions(ROOT, RouteGroup::Oauth));
}

#[test]
fn the_managed_consumer_sets_are_undecorated() {
    for base in [ApiBase::Consumer, ApiBase::ConsumerDevices] {
        assert!(!carries_composition_extensions(
            BaseRef::Path(BasePath::Api(base)),
            RouteGroup::Managed
        ));
    }
}

#[test]
fn the_live_page_and_internal_link_sets_are_undecorated() {
    for (base, group) in [
        (ApiBase::LivePages, RouteGroup::ContentAndMisc),
        (ApiBase::InternalLinks, RouteGroup::InternalLinks),
    ] {
        assert!(!carries_composition_extensions(
            BaseRef::Path(BasePath::Api(base)),
            group
        ));
    }
}

#[test]
fn the_admin_api_key_set_is_undecorated() {
    assert!(!carries_composition_extensions(
        BaseRef::Path(BasePath::Api(ApiBase::AdminApiKeys)),
        RouteGroup::ContentAndMisc
    ));
}

#[test]
fn the_scheduler_admin_sets_and_the_proxies_with_their_discovery_are_undecorated() {
    for (base, group) in [
        (ApiBase::AdminCli, RouteGroup::ContentAndMisc),
        (ApiBase::AdminServices, RouteGroup::ContentAndMisc),
        (ApiBase::Agents, RouteGroup::Agent),
        (ApiBase::Agents, RouteGroup::Discovery),
        (ApiBase::Mcp, RouteGroup::McpAndStream),
        (ApiBase::Mcp, RouteGroup::Discovery),
    ] {
        assert!(
            !carries_composition_extensions(BaseRef::Path(BasePath::Api(base)), group),
            "{base:?} {group:?}"
        );
    }
}
