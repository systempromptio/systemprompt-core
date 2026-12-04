//! Registration, discovery and the engine halves.

use std::sync::Arc;

use systemprompt_harness::contract::{
    BackgroundServices, BackgroundServicesSlot, Dependencies, DeviceContributions,
    EngineExtensions, EngineExtensionsSlot, SpExtension, SpExtensionRegistration, SpExtensions,
};
use systemprompt_harness::extension::{
    BackgroundService, CancellationToken, EngineExtension, ExtensionError, ExtensionMetadata,
    extension_id,
};

use crate::extension::support::{context, id, plain};

#[derive(Default)]
struct Registered;

impl SpExtension for Registered {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(extension_id!("registered"), "registered")
    }

    fn contribute(&self, _c: &mut DeviceContributions<'_>) {}
}

#[test]
fn a_registered_extension_is_discovered() {
    let registered = [SpExtensionRegistration::of::<Registered>(extension_id!(
        "registered"
    ))];
    let found = SpExtensions::from_registrations(&registered).unwrap();
    assert!(
        found
            .entries()
            .iter()
            .any(|entry| entry.metadata.id == id("registered"))
    );
}

#[test]
fn a_higher_priority_shadows_a_stock_extension() {
    let resolved = SpExtensions::from_extensions([
        plain("drive", 100),
        plain("drive", 500),
        plain("brain", 100),
    ])
    .unwrap();
    let kept: Vec<_> = resolved
        .entries()
        .iter()
        .map(|entry| (entry.metadata.id.as_str(), entry.metadata.priority))
        .collect();
    assert_eq!(kept, [("drive", 500), ("brain", 100)]);
}

#[test]
fn a_missing_dependency_fails_discovery() {
    let dependent: Arc<dyn SpExtension> = Arc::new(crate::extension::support::Plain(
        ExtensionMetadata::new(id("slack"), "slack").depends_on(id("notifications")),
    ));
    let error = SpExtensions::from_extensions([dependent]).unwrap_err();
    assert!(matches!(error, ExtensionError::Resolve(_)));
}

struct Half(ExtensionMetadata);

impl EngineExtension for Half {
    fn metadata(&self) -> ExtensionMetadata {
        self.0.clone()
    }
}

struct WithHalves {
    own: &'static str,
    halves: &'static [&'static str],
}

struct Ticker;

#[async_trait::async_trait]
impl BackgroundService for Ticker {
    fn name(&self) -> &'static str {
        "ticker"
    }

    async fn run(&self, cancel: CancellationToken) {
        cancel.cancelled().await;
    }
}

impl SpExtension for WithHalves {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(id(self.own), "with halves")
    }

    fn contribute(&self, c: &mut DeviceContributions<'_>) {
        let own = self.own.len();
        c.provide(move |_| Ok(Arc::new(own)));
        for half in self.halves {
            let extension: Arc<dyn EngineExtension> =
                Arc::new(Half(ExtensionMetadata::new(id(half), "half")));
            c.slot::<EngineExtensionsSlot>().add(extension);
        }
        c.slot::<BackgroundServicesSlot>().add(Arc::new(Ticker));
    }
}

fn with_halves(own: &'static str, halves: &'static [&'static str]) -> Arc<dyn SpExtension> {
    Arc::new(WithHalves { own, halves })
}

#[tokio::test]
async fn engine_halves_resolve_under_their_own_ids() {
    let root = tempfile::tempdir().unwrap();
    let ctx = context(root.path());
    let extensions = SpExtensions::from_extensions([with_halves("drive", &["drive"])]).unwrap();
    let deps = extensions.assemble(&ctx, Dependencies::new()).unwrap();
    assert_eq!(deps.get_arc::<usize>().ok().as_deref(), Some(&5));
    let set = deps
        .get::<Arc<EngineExtensions>>()
        .unwrap()
        .resolve()
        .unwrap();
    assert_eq!(set.entries().len(), 1);
    assert_eq!(set.entries()[0].metadata.id, id("drive"));
    let services = deps.get::<Arc<BackgroundServices>>().unwrap();
    assert_eq!(services.len(), 1);
    let service = services.iter().next().unwrap();
    assert_eq!(service.extension, id("drive"));
    assert_eq!(service.item.name(), "ticker");
}

#[tokio::test]
async fn one_member_contributes_several_engine_extensions_under_their_own_ids() {
    let root = tempfile::tempdir().unwrap();
    let ctx = context(root.path());
    let extensions =
        SpExtensions::from_extensions([with_halves("drive", &["drive", "brain"])]).unwrap();
    let deps = extensions.assemble(&ctx, Dependencies::new()).unwrap();
    let set = deps
        .get::<Arc<EngineExtensions>>()
        .unwrap()
        .resolve()
        .unwrap();
    let ids: Vec<_> = set
        .entries()
        .iter()
        .map(|entry| entry.metadata.id.as_str().to_owned())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&"drive".to_owned()) && ids.contains(&"brain".to_owned()));
}

#[tokio::test]
async fn an_engine_extension_id_contributed_twice_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let ctx = context(root.path());
    let extensions =
        SpExtensions::from_extensions([with_halves("drive", &["brain", "brain"])]).unwrap();
    let deps = extensions.assemble(&ctx, Dependencies::new()).unwrap();
    assert!(
        deps.get::<Arc<EngineExtensions>>()
            .unwrap()
            .resolve()
            .is_err()
    );
}
