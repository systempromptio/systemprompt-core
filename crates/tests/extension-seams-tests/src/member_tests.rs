use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Map, Value, json};
use systemprompt::device::accounts::{
    Accounts, AccountsConfig, Browser, BrowserError, FileAccountStore,
};
use systemprompt::device::secure::MemorySealer;
use systemprompt::engine::config::Paths;
use systemprompt::harness::contract::{
    Dependencies, DestinationCatalog, DestinationDecl, DestinationTarget, DestinationsSlot,
    DeviceContributions, DeviceSlotError, DeviceStanding, RunExecutor, RunExecutorError,
    RunExecutors, RunExecutorsSlot, RunHandle, RunRequest, SettingsSection, SettingsSections,
    SettingsSectionsSlot, SpExtension, assemble,
};
use systemprompt::harness::extension::{
    Enablement, ExtensionMetadata, HostInfo, SettingsAccess, SpContext, SpPaths,
};
use systemprompt_identifiers::engine::{
    DestinationKey, ExtensionId, RunExecutorKind, SettingsSectionId,
};
use systemprompt_identifiers::{ContextId, InstallId, PhoneFeatureId};
use tokio::sync::watch;
use url::Url;

use crate::support::{host, http};

#[derive(Debug)]
struct NoBrowser;

impl Browser for NoBrowser {
    fn open(&self, _url: &Url) -> Result<(), BrowserError> {
        Ok(())
    }
}

struct NoSettings(watch::Sender<u64>);

impl SettingsAccess for NoSettings {
    fn read(&self, _extension: &ExtensionId) -> Option<Map<String, Value>> {
        None
    }

    fn write(&self, _extension: &ExtensionId, _values: Map<String, Value>) {}

    fn changes(&self) -> watch::Receiver<u64> {
        self.0.subscribe()
    }
}

fn context(root: &Path) -> SpContext {
    let accounts = Accounts::open(AccountsConfig {
        http: http(),
        sealer: Arc::new(MemorySealer::for_tests()),
        store: Arc::new(FileAccountStore::new(root.join("accounts.json"))),
        product: "Fixture".to_owned(),
        install_id: InstallId::new("install-1"),
        browser: Arc::new(NoBrowser),
        device_name: "Fixture on WS-1".to_owned(),
    })
    .expect("accounts");
    SpContext {
        host: host(),
        info: HostInfo {
            product: "Fixture",
            display_name: "Fixture",
            version: "0.0.0",
        },
        paths: SpPaths {
            engine: Paths {
                home: root.join("home"),
                data: root.join("data"),
                config: root.join("config"),
                cache: root.join("cache"),
                state: root.join("state"),
                tmp: root.join("tmp"),
            },
            layout: layout(),
            state: root.join("state"),
            cache: root.join("cache"),
            documents: None,
        },
        accounts,
        http: http(),
        settings: Arc::new(NoSettings(watch::channel(0).0)),
        enablement: Enablement::new(),
    }
}

fn layout() -> systemprompt::engine::config::Layout {
    systemprompt::engine::config::Layout {
        project_dir: ".fixture".to_owned(),
        settings_file: "fixture.json".to_owned(),
        compat_dirs: false,
        instruction_limit: 64 * 1024,
    }
}

fn owner() -> ExtensionId {
    ExtensionId::try_new("fixture").expect("extension id")
}

fn kind() -> RunExecutorKind {
    RunExecutorKind::try_new("fixture-exec").expect("executor kind")
}

struct FixtureExecutor(RunExecutorKind);

#[async_trait]
impl RunExecutor for FixtureExecutor {
    fn kind(&self) -> &RunExecutorKind {
        &self.0
    }

    async fn start(&self, request: RunRequest) -> Result<RunHandle, RunExecutorError> {
        Ok(RunHandle {
            context: request.context,
            executor: self.0.clone(),
        })
    }
}

struct FixtureMember;

impl SpExtension for FixtureMember {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(owner(), "fixture")
    }

    fn contribute(&self, c: &mut DeviceContributions<'_>) {
        let key = DestinationKey::try_new("fixture").expect("destination key");
        c.slot::<DestinationsSlot>()
            .destination(DestinationDecl::member(key, owner()));
        c.slot::<SettingsSectionsSlot>().section(SettingsSection {
            id: SettingsSectionId::try_new("fixture").expect("section id"),
            owner: owner(),
            schema: json!({ "type": "object" })
                .as_object()
                .cloned()
                .unwrap_or_default(),
        });
        c.slot::<RunExecutorsSlot>()
            .executor(kind(), Arc::new(FixtureExecutor(kind())));
    }
}

fn assembled(ctx: &SpContext, members: usize) -> Result<Dependencies, DeviceSlotError> {
    let contributions = (0..members)
        .map(|_| {
            let mut c = DeviceContributions::new(ctx, owner(), DeviceStanding::Composition);
            FixtureMember.contribute(&mut c);
            c
        })
        .collect();
    assemble(ctx, Dependencies::default(), contributions)
}

#[tokio::test]
async fn a_member_contributes_a_destination_a_settings_section_and_an_executor() {
    let root = tempfile::tempdir().expect("root");
    let ctx = context(root.path());
    let dependencies = assembled(&ctx, 1).expect("assembled");
    let key = DestinationKey::try_new("fixture").expect("destination key");
    let destinations = dependencies
        .get::<Arc<DestinationCatalog>>()
        .expect("destinations");
    assert_eq!(
        destinations.resolve(&key, "row-1"),
        Some(DestinationTarget::Member {
            key: key.clone(),
            subject: "row-1".to_owned()
        })
    );
    let sections = dependencies
        .get::<Arc<SettingsSections>>()
        .expect("sections");
    assert!(
        sections
            .get(&SettingsSectionId::try_new("fixture").expect("section id"))
            .is_some()
    );
    let executors = dependencies.get::<Arc<RunExecutors>>().expect("executors");
    let context = ContextId::generate();
    let handle = executors
        .get(&kind())
        .expect("fixture executor")
        .start(RunRequest {
            context: context.clone(),
            prompt: "run".to_owned(),
            parameters: Map::new(),
        })
        .await
        .expect("started");
    assert_eq!(
        handle,
        RunHandle {
            context,
            executor: kind()
        }
    );
}

#[tokio::test]
async fn an_executor_kind_contributed_twice_is_refused() {
    let root = tempfile::tempdir().expect("root");
    let ctx = context(root.path());
    assert!(matches!(
        assembled(&ctx, 2),
        Err(DeviceSlotError::Duplicate { .. })
    ));
}

struct Seed;

struct Needy;

impl SpExtension for Needy {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(owner(), "fixture")
    }

    fn contribute(&self, c: &mut DeviceContributions<'_>) {
        c.requires::<Seed>();
    }
}

fn needing(ctx: &SpContext, seed: Dependencies) -> Result<Dependencies, DeviceSlotError> {
    let mut contributions = DeviceContributions::new(ctx, owner(), DeviceStanding::Composition);
    Needy.contribute(&mut contributions);
    assemble(ctx, seed, vec![contributions])
}

#[tokio::test]
async fn a_value_a_member_requires_must_be_seeded_by_the_composition() {
    let root = tempfile::tempdir().expect("root");
    let ctx = context(root.path());
    assert!(matches!(
        needing(&ctx, Dependencies::default()),
        Err(DeviceSlotError::Unmet { .. })
    ));
    assert!(needing(&ctx, Dependencies::default().with(Seed)).is_ok());
}

#[test]
fn a_phone_feature_is_named_without_a_core_edit() {
    assert_eq!(
        PhoneFeatureId::try_new("fixture")
            .expect("feature id")
            .as_str(),
        "fixture"
    );
    assert!(PhoneFeatureId::try_new("Fixture Feature").is_err());
}
