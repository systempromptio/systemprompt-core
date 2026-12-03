use std::path::{Path, PathBuf};

use systemprompt_update::{Channel, InstallStrategy, Product, UpdateError, UpdateTarget};

fn target(product: Product, channel: Option<&str>, install: InstallStrategy) -> UpdateTarget {
    UpdateTarget {
        product,
        version: "1.0.0".to_owned(),
        platform: "windows".to_owned(),
        base_url: "https://instance.example".to_owned(),
        channel: channel.map(|c| Channel::try_new(c).expect("valid channel")),
        data_dir: PathBuf::from("/var/updates"),
        binary_name: "systemprompt-harness".to_owned(),
        install,
    }
}

#[test]
fn the_harness_feed_carries_the_platform_and_channel() {
    let t = target(
        Product::Harness,
        Some("beta"),
        InstallStrategy::installer_update(),
    );
    assert_eq!(
        t.latest_url(false),
        "https://instance.example/v1/harness/latest?platform=windows&channel=beta"
    );
    assert_eq!(
        t.latest_url(true),
        "https://instance.example/v1/harness/latest?platform=windows&channel=beta&refresh=true"
    );
    assert_eq!(
        t.download_url(),
        "https://instance.example/v1/harness/download/windows?channel=beta"
    );
}

#[test]
fn the_harness_feed_without_a_channel_has_no_channel_query() {
    let t = target(Product::Harness, None, InstallStrategy::Tarball);
    assert_eq!(
        t.latest_url(false),
        "https://instance.example/v1/harness/latest?platform=windows"
    );
    assert_eq!(
        t.download_url(),
        "https://instance.example/v1/harness/download/windows"
    );
}

#[test]
fn the_bridge_feed_keeps_the_bridge_paths() {
    let t = target(Product::Bridge, None, InstallStrategy::SwapBinary);
    assert_eq!(
        t.latest_url(true),
        "https://instance.example/v1/bridge/latest?platform=windows&refresh=true"
    );
    assert_eq!(
        t.download_url(),
        "https://instance.example/v1/bridge/download/windows"
    );
    assert_eq!(Product::Bridge.name(), "bridge");
    assert_eq!(Product::Harness.name(), "harness");
}

#[test]
fn a_trailing_slash_on_the_instance_url_is_not_doubled() {
    let t = UpdateTarget::harness(
        "1.0.0",
        "https://instance.example/",
        None,
        PathBuf::from("/var/updates"),
        "systemprompt-harness",
    );
    if let Ok(t) = t {
        assert!(
            t.latest_url(false)
                .starts_with("https://instance.example/v1/harness/latest?")
        );
    } else {
        assert!(matches!(t, Err(UpdateError::UnsupportedPlatform)));
    }
}

#[test]
fn a_channel_that_would_change_the_query_is_refused() {
    let long = "a".repeat(33);
    for bad in ["", "beta&x=1", "Beta", "a b", "../x", long.as_str()] {
        assert!(
            matches!(
                Channel::try_new(bad),
                Err(UpdateError::InvalidChannel { .. })
            ),
            "{bad:?} was accepted"
        );
    }
    assert_eq!(
        Channel::try_new("rc-2_x").expect("valid").as_str(),
        "rc-2_x"
    );
}

#[test]
fn an_installer_download_is_staged_as_an_executable() {
    let installer = target(Product::Harness, None, InstallStrategy::installer_update());
    assert_eq!(
        installer.artifact_path("2.0.0"),
        Path::new("/var/updates").join("update-2.0.0-windows.exe")
    );
    let swap = target(Product::Bridge, None, InstallStrategy::SwapBinary);
    assert_eq!(
        swap.artifact_path("2.0.0"),
        Path::new("/var/updates").join("update-2.0.0-windows")
    );
}
