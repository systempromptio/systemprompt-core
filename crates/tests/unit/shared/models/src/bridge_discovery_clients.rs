use semver::Version;
use serde_json::json;
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::clients::{
    AndroidClient, ClientVersionFloors, DesktopClient, DiscoveryClients, IosClient, app_asset,
    desktop_feed_platform,
};
use systemprompt_models::bridge::host::HostKind;
use systemprompt_models::bridge::instance::{
    BridgeDiscovery, DISCOVERY_CONTRACT, InstanceBranding, WindowStatus,
};
use systemprompt_models::devices::{AppIdentifier, DevicePlatform};

fn app_id() -> AppIdentifier {
    AppIdentifier::try_new("io.example.app").unwrap()
}

fn discovery(clients: DiscoveryClients) -> BridgeDiscovery {
    BridgeDiscovery {
        contract: DISCOVERY_CONTRACT.to_owned(),
        device_link_path: "/bridge-auth/device-link".to_owned(),
        identity_path: "/v1/bridge/whoami".to_owned(),
        branding: InstanceBranding::default(),
        enabled_hosts: vec![HostKind::ClaudeCode.id()],
        clients,
        host_offers: Default::default(),
    }
}

fn both() -> DiscoveryClients {
    DiscoveryClients {
        ios: Some(IosClient {
            app_id: app_id(),
            min_version: Some(Version::new(1, 2, 0)),
            link: "https://apps.example.com/redeem".to_owned(),
        }),
        android: Some(AndroidClient::served_by_instance(
            app_id(),
            Some(Version::new(1, 3, 0)),
        )),
        ..DiscoveryClients::default()
    }
}

#[test]
fn a_document_with_no_clients_keeps_its_serialised_shape() {
    let value = serde_json::to_value(discovery(DiscoveryClients::default())).unwrap();
    assert_eq!(
        value,
        json!({
            "contract": "1",
            "device_link_path": "/bridge-auth/device-link",
            "identity_path": "/v1/bridge/whoami",
            "branding": {},
            "enabled_hosts": ["claude-code"],
        })
    );
}

#[test]
fn a_document_written_before_the_clients_section_still_parses() {
    let document: BridgeDiscovery = serde_json::from_value(json!({
        "contract": "1",
        "device_link_path": "/a",
        "identity_path": "/b",
    }))
    .unwrap();
    assert!(document.clients.is_empty());
    assert!(document.clients.version_floors().is_open());
}

#[test]
fn the_clients_section_lists_each_configured_platform() {
    let document = discovery(both());
    let value = serde_json::to_value(&document).unwrap();
    assert_eq!(
        value["clients"],
        json!({
            "ios": {
                "app_id": "io.example.app",
                "min_version": "1.2.0",
                "link": "https://apps.example.com/redeem",
            },
            "android": {
                "app_id": "io.example.app",
                "min_version": "1.3.0",
                "download_path": "/v1/bridge/download/android",
            },
        })
    );
    assert_eq!(
        serde_json::from_value::<BridgeDiscovery>(value).unwrap(),
        document
    );
}

#[test]
fn one_platform_alone_is_listed_alone() {
    let mut clients = both();
    clients.ios = None;
    clients.android.as_mut().unwrap().min_version = None;
    assert!(!clients.is_empty());
    assert_eq!(
        serde_json::to_value(&clients).unwrap(),
        json!({
            "android": {
                "app_id": "io.example.app",
                "download_path": "/v1/bridge/download/android",
            },
        })
    );
}

#[test]
fn the_android_download_is_the_instance_release_route() {
    let client = AndroidClient::served_by_instance(app_id(), None);
    assert_eq!(client.download_path, ApiPaths::bridge_download("android"));
    assert!(
        client
            .download_path
            .starts_with(&format!("{}/", ApiPaths::BRIDGE_DOWNLOAD))
    );
}

#[test]
fn a_floor_is_a_property_of_each_phone_platform() {
    let floors = both().version_floors();
    assert_eq!(
        floors,
        ClientVersionFloors {
            ios: Some(Version::new(1, 2, 0)),
            android: Some(Version::new(1, 3, 0)),
            ..ClientVersionFloors::default()
        }
    );
    assert_eq!(
        floors.floor(DevicePlatform::Ios),
        Some(&Version::new(1, 2, 0))
    );
    assert!(floors.admits(DevicePlatform::Ios, &Version::new(1, 2, 0)));
    assert!(!floors.admits(DevicePlatform::Android, &Version::new(1, 2, 0)));
    assert_eq!(
        floors.status(DevicePlatform::Android, "1.2.9"),
        WindowStatus::Below
    );
    assert_eq!(
        floors.status(DevicePlatform::Android, "1.3.0"),
        WindowStatus::Within
    );
    assert_eq!(
        floors.status(DevicePlatform::Ios, "not-a-version"),
        WindowStatus::Unknown
    );
}

#[test]
fn a_platform_with_no_floor_admits_every_version() {
    let floors = both().version_floors();
    for platform in [
        DevicePlatform::Macos,
        DevicePlatform::Windows,
        DevicePlatform::Linux,
        DevicePlatform::Unknown,
    ] {
        assert_eq!(floors.floor(platform), None);
        assert!(floors.admits(platform, &Version::new(0, 0, 1)));
    }
    let open = ClientVersionFloors::default();
    assert!(open.is_open());
    assert!(open.admits(DevicePlatform::Ios, &Version::new(0, 0, 1)));
    assert_eq!(serde_json::to_value(&open).unwrap(), json!({}));
}

#[test]
fn a_prerelease_is_below_the_release_it_precedes() {
    let floors = both().version_floors();
    assert_eq!(
        floors.status(DevicePlatform::Ios, "1.2.0-beta.1"),
        WindowStatus::Below
    );
}

#[test]
fn attachment_limits_admit_by_size_and_type() {
    let limits = systemprompt_models::bridge::clients::AttachmentLimits {
        max_bytes: 10,
        allowed_types: vec!["image/*".to_owned(), "application/pdf".to_owned()],
    };
    assert!(limits.admits("image/png", 10));
    assert!(limits.admits("application/pdf", 1));
    assert!(!limits.admits("image/png", 11));
    assert!(!limits.admits("text/plain", 1));
    assert!(!limits.admits("imagex/png", 1));
}

#[test]
fn a_phone_member_policy_hides_disabled_features() {
    use systemprompt_identifiers::PhoneFeatureId;
    use systemprompt_models::bridge::manifest::{FeatureRule, PhoneMemberPolicy};
    let policy: PhoneMemberPolicy = serde_json::from_value(serde_json::json!({
        "features": {"runs": "disabled", "documents": "required"}
    }))
    .expect("decodes");
    assert!(!policy.admits(&PhoneFeatureId::new("approvals"), true));
    assert!(policy.admits(&PhoneFeatureId::new("chat"), true));
    assert!(!policy.admits(&PhoneFeatureId::new("chat"), false));
    assert_eq!(
        policy.required().cloned().collect::<Vec<_>>(),
        vec![PhoneFeatureId::new("documents")]
    );
    assert!(
        PhoneMemberPolicy::try_new([
            (PhoneFeatureId::new("approvals"), FeatureRule::Required),
            (PhoneFeatureId::new("runs"), FeatureRule::Disabled),
        ])
        .is_err()
    );
}

#[test]
fn a_desktop_client_round_trips_and_downloads_from_the_harness_feed() {
    let windows = DesktopClient::served_by_instance(
        DevicePlatform::Windows,
        app_id(),
        Some(Version::new(0, 87, 0)),
    )
    .unwrap();
    assert_eq!(windows.download_path, ApiPaths::harness_download("windows"));
    let clients = DiscoveryClients {
        windows: Some(windows.clone()),
        ..DiscoveryClients::default()
    };
    let value = serde_json::to_value(discovery(clients.clone())).unwrap();
    assert_eq!(
        value["clients"]["windows"]["download_path"],
        "/v1/harness/download/windows"
    );
    let back: BridgeDiscovery = serde_json::from_value(value).unwrap();
    assert_eq!(back.clients, clients);
    assert_eq!(
        back.clients.desktop(DevicePlatform::Windows),
        Some(&windows)
    );
    assert_eq!(back.clients.desktop(DevicePlatform::Linux), None);
    assert!(!clients.is_empty());
}

#[test]
fn a_desktop_floor_is_a_property_of_its_platform() {
    let clients = DiscoveryClients {
        linux: DesktopClient::served_by_instance(
            DevicePlatform::Linux,
            app_id(),
            Some(Version::new(0, 90, 0)),
        ),
        ..DiscoveryClients::default()
    };
    let floors = clients.version_floors();
    assert_eq!(
        floors.floor(DevicePlatform::Linux),
        Some(&Version::new(0, 90, 0))
    );
    assert_eq!(floors.floor(DevicePlatform::Windows), None);
    assert_eq!(
        floors.status(DevicePlatform::Linux, "0.87.0"),
        WindowStatus::Below
    );
    assert_eq!(
        floors.status(DevicePlatform::Linux, "0.90.0"),
        WindowStatus::Within
    );
    assert!(DesktopClient::served_by_instance(DevicePlatform::Ios, app_id(), None).is_none());
}

#[test]
fn every_harness_feed_key_of_a_desktop_reads_as_its_platform() {
    assert_eq!(
        desktop_feed_platform("windows"),
        Some(DevicePlatform::Windows)
    );
    assert_eq!(desktop_feed_platform("macos"), Some(DevicePlatform::Macos));
    assert_eq!(desktop_feed_platform("linux"), Some(DevicePlatform::Linux));
    assert_eq!(
        desktop_feed_platform("linux-x86_64"),
        Some(DevicePlatform::Linux)
    );
    assert_eq!(
        desktop_feed_platform("linux-aarch64"),
        Some(DevicePlatform::Linux)
    );
    assert_eq!(desktop_feed_platform("android"), None);
    assert_eq!(desktop_feed_platform("app-windows"), None);
}

#[test]
fn only_android_has_a_bridge_release_asset() {
    assert_eq!(app_asset(DevicePlatform::Android), Some("android"));
    for platform in [
        DevicePlatform::Windows,
        DevicePlatform::Macos,
        DevicePlatform::Linux,
        DevicePlatform::Ios,
    ] {
        assert_eq!(app_asset(platform), None);
    }
    assert!(DesktopClient::served_by_instance(DevicePlatform::Android, app_id(), None).is_none());
}
