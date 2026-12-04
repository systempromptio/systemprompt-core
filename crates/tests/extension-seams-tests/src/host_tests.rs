use systemprompt_identifiers::HostProductId;
use systemprompt_models::bridge::host::{
    ConfigOwner, HookFamily, HostAppKind, HostCatalog, HostCatalogError, HostDescriptor,
    InstanceHosts,
};
use systemprompt_models::origin::ClientKind;

use crate::support::host;

fn fixture_host() -> HostDescriptor {
    HostDescriptor {
        id: host(),
        product: HostProductId::try_new("fixture").expect("product id"),
        app_kind: HostAppKind::DesktopApp,
        config_owner: ConfigOwner::Host,
        min_bridge_version: None,
        hook_family: HookFamily::HostOwned,
    }
}

fn catalog() -> HostCatalog {
    HostCatalog::bridge_hosts()
        .with(fixture_host())
        .expect("fixture host added")
}

#[test]
fn a_host_owned_descriptor_joins_the_catalog_beside_the_bridge_hosts() {
    let catalog = catalog();
    let added = catalog.get(&host()).expect("fixture host");
    assert_eq!(added.hook_family, HookFamily::HostOwned);
    assert_eq!(catalog.config_owner(&host()), Some(ConfigOwner::Host));
    assert_eq!(
        catalog.iter().count(),
        HostCatalog::bridge_hosts().iter().count() + 1
    );
}

#[test]
fn a_host_declared_twice_is_refused() {
    assert_eq!(
        catalog().with(fixture_host()),
        Err(HostCatalogError::Duplicate(host()))
    );
}

#[test]
fn the_client_kind_of_a_host_owned_host_round_trips() {
    let kind = ClientKind::for_host(&host());
    assert_eq!(kind, ClientKind::Host(host()));
    assert_eq!(kind.as_str(), "fixture-host");
    let wire = serde_json::to_value(&kind).expect("serialised");
    assert_eq!(wire, serde_json::json!("fixture-host"));
    assert_eq!(
        serde_json::from_value::<ClientKind>(wire).expect("parsed"),
        kind
    );
    assert_eq!(
        ClientKind::parse("fixture-host").expect("parsed"),
        ClientKind::Host(host())
    );
}

#[test]
fn an_instance_serves_the_host_only_when_it_names_it() {
    let served = InstanceHosts {
        enabled: vec![host()],
        opt_in: std::collections::BTreeSet::new(),
        catalog: catalog(),
    };
    assert!(served.serves(&host()));
    assert!(served.configures_itself(&host()));
    assert_eq!(served.by_default().count(), 0);
    let withheld = InstanceHosts {
        enabled: Vec::new(),
        ..served
    };
    assert!(!withheld.serves(&host()));
}
