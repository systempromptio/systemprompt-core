use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{Map, json};
use systemprompt::engine::store::Store;
use systemprompt::harness::contract::{
    Dependencies, DestinationCatalog, DestinationDecl, DestinationTarget, DestinationsSlot,
    DeviceContributions, DeviceSlotError, RunExecutor, RunExecutorError, RunExecutors,
    RunExecutorsSlot, RunHandle, RunRequest, SettingsSection, SettingsSections,
    SettingsSectionsSlot, SpExtension, SpExtensionRegistration, SpExtensions,
};
use systemprompt::harness::extension::{
    CancellationToken, EnabledExtensions, ExtensionMetadata, ExtensionSettings, SpContext,
};
use systemprompt::harness::governance::{Governance, GovernanceExtension};
use systemprompt::harness::members::core_members;
use systemprompt::routines::RoutinesConfig;
use systemprompt::routines::farm::{FarmConfig, FarmRetryPolicy};
use systemprompt_identifiers::engine::{
    DestinationKey, ExtensionId, RunExecutorKind, SettingsSectionId,
};
use systemprompt_identifiers::{ContextId, McpServerId};

use crate::support::{MemorySettings, context, host};

fn owner() -> ExtensionId {
    ExtensionId::try_new("fixture").expect("extension id")
}

fn kind() -> RunExecutorKind {
    RunExecutorKind::try_new("fixture-exec").expect("executor kind")
}

fn key() -> DestinationKey {
    DestinationKey::try_new("fixture").expect("destination key")
}

fn section() -> SettingsSectionId {
    SettingsSectionId::try_new("fixture").expect("section id")
}

struct FixtureSeed;

struct FixtureExecutor {
    kind: RunExecutorKind,
    settings: ExtensionSettings,
    state: PathBuf,
}

#[async_trait]
impl RunExecutor for FixtureExecutor {
    fn kind(&self) -> &RunExecutorKind {
        &self.kind
    }

    async fn start(&self, request: RunRequest) -> Result<RunHandle, RunExecutorError> {
        let failed = |source: Box<dyn std::error::Error + Send + Sync>| RunExecutorError::Failed {
            kind: kind(),
            source,
        };
        self.settings
            .set(&json!({ "last_prompt": request.prompt }))
            .map_err(|error| failed(Box::new(error)))?;
        std::fs::create_dir_all(&self.state).map_err(|error| failed(Box::new(error)))?;
        std::fs::write(self.state.join("last-run"), request.context.as_str())
            .map_err(|error| failed(Box::new(error)))?;
        Ok(RunHandle {
            context: request.context,
            executor: kind(),
        })
    }
}

#[derive(Default)]
struct FixtureMember;

impl SpExtension for FixtureMember {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(owner(), "fixture")
    }

    fn contribute(&self, c: &mut DeviceContributions<'_>) {
        let ctx = c.ctx();
        let executor = FixtureExecutor {
            kind: kind(),
            settings: ctx.settings_for(&owner()),
            state: ctx.paths.extension_state(&owner()),
        };
        c.requires::<FixtureSeed>();
        c.slot::<DestinationsSlot>()
            .destination(DestinationDecl::member(key(), owner()));
        c.slot::<SettingsSectionsSlot>().section(SettingsSection {
            id: section(),
            owner: owner(),
            schema: Map::from_iter([("type".to_owned(), json!("object"))]),
        });
        c.slot::<RunExecutorsSlot>()
            .executor(kind(), Arc::new(executor));
    }
}

#[derive(Default)]
struct TwinMember;

impl SpExtension for TwinMember {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(ExtensionId::try_new("fixture-twin").expect("id"), "twin")
    }

    fn contribute(&self, c: &mut DeviceContributions<'_>) {
        let executor = FixtureExecutor {
            kind: kind(),
            settings: c.ctx().settings_for(&owner()),
            state: c.ctx().paths.extension_state(&owner()),
        };
        c.slot::<RunExecutorsSlot>()
            .executor(kind(), Arc::new(executor));
    }
}

fn registrations(extra: &[SpExtensionRegistration]) -> Vec<SpExtensionRegistration> {
    let mut all = core_members();
    all.push(SpExtensionRegistration::of::<FixtureMember>(owner()));
    all.extend_from_slice(extra);
    all
}

fn routines() -> RoutinesConfig {
    RoutinesConfig {
        routines_path: "/api/fixture/routines/v1".to_owned(),
        chats_path: "/api/fixture/chats/v1".to_owned(),
        plans_dir: ".fixture/plans".into(),
        routine_context: "fixture_routine".to_owned(),
        plan_context: "fixture_plan".to_owned(),
        farm: FarmConfig {
            server: McpServerId::new("fixture-farm"),
            policy: FarmRetryPolicy::default(),
        },
    }
}

fn core_seeds(cancel: &CancellationToken) -> Dependencies {
    Dependencies::new()
        .with(Governance::new(cancel, host()))
        .with(Store::open_in_memory().expect("store"))
        .with(routines())
}

fn assembled(
    ctx: &SpContext,
    extra: &[SpExtensionRegistration],
    seed: Dependencies,
) -> Result<Dependencies, DeviceSlotError> {
    SpExtensions::from_registrations(&registrations(extra))
        .expect("registrations resolve")
        .assemble(ctx, seed)
}

fn open(root: &Path) -> (SpContext, Arc<MemorySettings>) {
    let settings = MemorySettings::new();
    (context(root, Arc::clone(&settings) as _), settings)
}

#[tokio::test]
async fn a_registered_member_beside_core_members_contributes_and_runs_its_executor() {
    let root = tempfile::tempdir().expect("root");
    let (ctx, settings) = open(root.path());
    let cancel = CancellationToken::new();
    let resolved = assembled(&ctx, &[], core_seeds(&cancel).with(FixtureSeed)).expect("assembled");

    let destinations = resolved
        .get::<Arc<DestinationCatalog>>()
        .expect("destinations");
    assert_eq!(
        destinations.resolve(&key(), "row-1"),
        Some(DestinationTarget::Member {
            key: key(),
            subject: "row-1".to_owned()
        })
    );
    let sections = resolved.get::<Arc<SettingsSections>>().expect("sections");
    assert_eq!(
        sections.get(&section()).map(|found| found.owner.clone()),
        Some(owner())
    );

    let executors = resolved.get::<Arc<RunExecutors>>().expect("executors");
    let kinds: Vec<_> = executors.kinds().collect();
    assert!(kinds.len() >= 2, "{kinds:?}");
    let context_id = ContextId::generate();
    let handle = executors
        .get(&kind())
        .expect("fixture executor")
        .start(RunRequest {
            context: context_id.clone(),
            prompt: "run the fixture".to_owned(),
            parameters: Map::new(),
        })
        .await
        .expect("started");
    assert_eq!(handle.executor, kind());
    assert_eq!(
        settings
            .stored(&owner())
            .and_then(|values| values.get("last_prompt").cloned()),
        Some(json!("run the fixture"))
    );
    let marker = ctx.paths.extension_state(&owner()).join("last-run");
    assert_eq!(
        std::fs::read_to_string(marker).expect("state written"),
        context_id.as_str()
    );
    cancel.cancel();
}

#[tokio::test]
async fn assembly_refuses_a_member_whose_required_value_is_not_seeded() {
    let root = tempfile::tempdir().expect("root");
    let (ctx, _) = open(root.path());
    let cancel = CancellationToken::new();
    match assembled(&ctx, &[], core_seeds(&cancel)) {
        Err(DeviceSlotError::Unmet { owner: refused, .. }) => assert_eq!(refused, owner()),
        Err(other) => panic!("refused for another reason: {other}"),
        Ok(_) => panic!("assembly was not refused"),
    }
    cancel.cancel();
}

#[tokio::test]
async fn an_executor_kind_two_members_contribute_is_refused() {
    let root = tempfile::tempdir().expect("root");
    let (ctx, _) = open(root.path());
    let cancel = CancellationToken::new();
    let twin = SpExtensionRegistration::of::<TwinMember>(
        ExtensionId::try_new("fixture-twin").expect("id"),
    );
    assert!(matches!(
        assembled(&ctx, &[twin], core_seeds(&cancel).with(FixtureSeed)),
        Err(DeviceSlotError::Duplicate { .. })
    ));
    cancel.cancel();
}

fn admitted_ids(enabled: Option<&EnabledExtensions>) -> Vec<ExtensionId> {
    let extensions =
        SpExtensions::from_registrations(&registrations(&[])).expect("registrations resolve");
    extensions
        .admitted(enabled)
        .into_iter()
        .map(|entry| entry.metadata.id.clone())
        .collect()
}

#[test]
fn the_instance_enablement_admits_the_member_only_when_it_names_it() {
    let other = EnabledExtensions::from_iter([ExtensionId::try_new("drive").expect("id")]);
    let fixture = EnabledExtensions::from_iter([owner()]);
    assert!(!admitted_ids(None).contains(&owner()));
    assert!(admitted_ids(None).contains(&GovernanceExtension::ID));
    assert!(!admitted_ids(Some(&other)).contains(&owner()));
    assert!(admitted_ids(Some(&fixture)).contains(&owner()));
}
