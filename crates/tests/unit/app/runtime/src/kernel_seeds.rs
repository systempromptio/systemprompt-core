//! Each kernel seed is what a provide fn reads: withheld, resolving a member
//! that reads it fails naming the seed's type; supplied, the same member
//! resolves. The admitted views the kernel inserts on resolve are present to
//! every provide fn and absent from a kernel that never resolved. The fixture
//! seed set a test resolves members over names the same open and sealed host
//! types as the API host's, apart from the seeds only the API composes and the
//! reservation a member's withheld provide leaves (the `ai` member withholds
//! its service when the test profile configures no inference).

use std::collections::BTreeSet;
use std::sync::Arc;

use systemprompt_config::paths::AppPaths;
use systemprompt_database::DbPool;
use systemprompt_events::{EventBroadcasters, EventRouter};
use systemprompt_extension::prelude::Dependencies;
use systemprompt_extension::{
    Admitted, AdmittedAssets, AdmittedConfigs, AdmittedMigrations, AdmittedProjections,
    AdmittedPurge, AdmittedSchedule, MissingDependency, Resolved,
};
use systemprompt_files::FilesConfig;
use systemprompt_files::documents::DocumentsHandlesSlot;
use systemprompt_identifiers::InstanceId;
use systemprompt_manifest::services::ServicesView;
use systemprompt_storage::LocalFileStorage;
use systemprompt_test_fixtures::{
    ComposedParts, FixtureSeedParts, Probe, ensure_test_bootstrap, fixture_documents_admitted,
    fixture_kernel, fixture_kernel_seed, lazy_pg_pool, probe_admitted, resolved_kernel,
    test_app_context, test_database_url,
};
use systemprompt_traits::{BackgroundTasks, FileStorage};

#[derive(Clone)]
struct SeedRead;

fn reader_of<T: Clone + Send + Sync + 'static>() -> Admitted {
    probe_admitted(ComposedParts {
        probes: vec![Probe::new("seed-reader", |c| {
            c.provide::<SeedRead, _>(|r: &Resolved<'_>| {
                r.get::<T>()?;
                Ok(SeedRead)
            });
        })],
        ..ComposedParts::default()
    })
}

fn offline_pool() -> DbPool {
    Arc::new(systemprompt_database::Database::from_pools(
        lazy_pg_pool(),
        None,
    ))
}

async fn kernel_state() -> Dependencies {
    ensure_test_bootstrap();
    test_app_context(&test_database_url())
        .await
        .kernel()
        .state()
        .clone()
}

async fn assert_seed<T: Clone + Send + Sync + 'static>() {
    let value = kernel_state()
        .await
        .find::<T>()
        .cloned()
        .unwrap_or_else(|| panic!("the kernel state seeds {}", std::any::type_name::<T>()));
    let admitted = reader_of::<T>();
    let pool = offline_pool();

    let withheld = resolved_kernel(&pool, &admitted, Dependencies::new())
        .err()
        .unwrap_or_else(|| {
            panic!(
                "{} withheld must refuse the reader",
                std::any::type_name::<T>()
            )
        });
    let mut rendered = withheld.to_string();
    let mut source = std::error::Error::source(&withheld);
    while let Some(cause) = source {
        rendered.push_str(": ");
        rendered.push_str(&cause.to_string());
        source = cause.source();
    }
    assert!(
        rendered.contains(std::any::type_name::<T>()),
        "the refusal names the withheld seed: {rendered}"
    );

    let kernel = resolved_kernel(&pool, &admitted, Dependencies::new().with(value))
        .unwrap_or_else(|e| panic!("{} supplied resolves: {e:#}", std::any::type_name::<T>()));
    assert!(kernel.resolved().get::<SeedRead>().is_ok());
}

fn assert_admitted_view<T: Clone + Send + Sync + 'static>() {
    let unresolved = fixture_kernel(&offline_pool(), Dependencies::new());
    assert_eq!(
        unresolved.resolved().get::<T>().err(),
        Some(MissingDependency::of::<T>()),
        "a kernel that never resolved holds no {}",
        std::any::type_name::<T>()
    );
    let kernel = resolved_kernel(&offline_pool(), &reader_of::<T>(), Dependencies::new())
        .unwrap_or_else(|e| {
            panic!(
                "{} is inserted on resolve: {e:#}",
                std::any::type_name::<T>()
            )
        });
    assert!(kernel.resolved().get::<SeedRead>().is_ok());
}

#[tokio::test]
async fn the_database_pool_seed() {
    assert_seed::<DbPool>().await;
}

#[tokio::test]
async fn the_app_paths_seed() {
    assert_seed::<Arc<AppPaths>>().await;
}

#[tokio::test]
async fn the_files_config_seed() {
    assert_seed::<Arc<FilesConfig>>().await;
}

#[tokio::test]
async fn the_instance_id_seed() {
    assert_seed::<InstanceId>().await;
}

#[tokio::test]
async fn the_services_view_seed() {
    assert_seed::<ServicesView>().await;
}

#[tokio::test]
async fn the_documents_handles_seed() {
    assert_seed::<DocumentsHandlesSlot>().await;
}

#[tokio::test]
async fn the_at_rest_pepper_seed() {
    assert_seed::<systemprompt_traits::AtRestPepper>().await;
}

#[test]
fn the_admitted_purge_view() {
    assert_admitted_view::<AdmittedPurge>();
}

#[test]
fn the_admitted_schedule_view() {
    assert_admitted_view::<AdmittedSchedule>();
}

#[test]
fn the_admitted_migrations_view() {
    assert_admitted_view::<AdmittedMigrations>();
}

#[test]
fn the_admitted_configs_view() {
    assert_admitted_view::<AdmittedConfigs>();
}

#[test]
fn the_admitted_assets_view() {
    assert_admitted_view::<AdmittedAssets>();
}

#[test]
fn the_admitted_projections_view() {
    assert_admitted_view::<AdmittedProjections>();
}

const API_ONLY_SEEDS: &[&str] = &[
    "systemprompt_traits::secret::AtRestPepper",
    "systemprompt_security::keys::signing_keys::SigningKeys",
    "alloc::sync::Arc<systemprompt_loader::subprocess::spawn::Spawner>",
    "alloc::sync::Arc<dyn systemprompt_config::bootstrap::secrets::child::ChildSecretEnv>",
    "systemprompt_security::keys::verification::TokenVerificationKeys",
    "alloc::sync::Arc<dyn systemprompt_models::auth::token_authority::TokenAuthority>",
    "alloc::sync::Arc<dyn systemprompt_traits::conferred::ConferralIssuer<dyn systemprompt_models::auth::scoped_minter::ScopedTokenMinter>>",
    "systemprompt_models::late_bound::LateRead<dyn systemprompt_traits::messaging::MessagingDispatcher>",
    "systemprompt_models::late_bound::LateRead<dyn systemprompt_models::a2a::dispatch::AgentDispatch>",
    "alloc::sync::Arc<systemprompt_models::content_config::ContentConfigRaw>",
    "systemprompt_extension::contribute::conferred::ConferralsWithheld",
    "alloc::sync::Arc<dyn systemprompt_traits::conferred::ConferralIssuer<dyn systemprompt_traits::conferred::MemberCipher>>",
    "alloc::sync::Arc<dyn systemprompt_traits::conferred::ConferralIssuer<dyn systemprompt_traits::conferred::ShareTokenSigner>>",
    "alloc::sync::Arc<dyn systemprompt_traits::conferred::ConferralIssuer<dyn systemprompt_traits::conferred::BrokerCallVerifier>>",
    "systemprompt_extension::router::proxy_engine::AgentProxyEngine",
    "systemprompt_extension::router::proxy_engine::McpProxyEngine",
];

const MEMBER_WITHHELD: &[&str] = &[
    "alloc::sync::Arc<systemprompt_ai::services::core::ai_service::service::AiService>",
    "systemprompt_brain::notice_visibility::BrainHandleCell",
];

fn host_seed_names(state: &Dependencies) -> (BTreeSet<&'static str>, BTreeSet<&'static str>) {
    let host: BTreeSet<&'static str> = state.host_types().map(|(_, name)| name).collect();
    let sealed: BTreeSet<&'static str> = state
        .sealed_types()
        .map(|(_, name)| name)
        .filter(|name| host.contains(name))
        .collect();
    let open = host.difference(&sealed).copied().collect();
    (open, sealed)
}

const CONTEXT_BUILT: [&str; 14] = [
    "alloc::sync::Arc<dyn systemprompt_governance::authz::hook::AuthzDecisionHook>",
    "alloc::sync::Arc<systemprompt_database::repository::coordination::CoordinationRepositories>",
    "alloc::sync::Arc<systemprompt_database::repository::service::repo::ServiceRepository>",
    "alloc::sync::Arc<systemprompt_events::services::bridge_handle::EventBridgeHandle>",
    "alloc::sync::Arc<systemprompt_models::routing::RouteClassifier>",
    "alloc::sync::Arc<systemprompt_runtime::schema_currency::SchemaState>",
    "alloc::sync::Arc<systemprompt_runtime::services_refresh::ServicesRefreshAuthority>",
    "systemprompt_loader::boot::BootContext",
    "systemprompt_loader::services_state::ServicesState",
    "systemprompt_logging::runtime::LoggingRuntime",
    "systemprompt_models::build::BuildIdentity",
    "systemprompt_runtime::builder::kernel_binders::PendingBinders",
    "systemprompt_runtime::context::shutdown::ShutdownRequest",
    "systemprompt_traits::config_watch::ConfigWatch<systemprompt_governance::policy::engine::GovernanceEngine>",
];

#[tokio::test]
async fn the_fixture_seed_set_names_the_hosts_open_and_sealed_types() {
    let host = kernel_state().await;
    let pool = offline_pool();
    let storage = tempfile::tempdir().expect("storage dir");
    let file_storage: Arc<dyn FileStorage> =
        Arc::new(LocalFileStorage::new(storage.path().to_path_buf()));
    let (documents, _binder) = DocumentsHandlesSlot::unbound();
    let seed = fixture_kernel_seed(
        &pool,
        FixtureSeedParts {
            file_storage,
            background_tasks: BackgroundTasks::new(),
            event_router: EventRouter::local_only(Arc::new(EventBroadcasters::new())),
            documents,
        },
    );
    let fixture = resolved_kernel(&pool, &fixture_documents_admitted(), seed)
        .unwrap_or_else(|e| panic!("the document members resolve over the fixture seeds: {e:#}"))
        .state()
        .clone();

    let (host_open, host_sealed) = host_seed_names(&host);
    for name in API_ONLY_SEEDS {
        assert!(
            host_open.contains(name) || host_sealed.contains(name),
            "the API host seeds or reserves {name}"
        );
    }
    let (fixture_open, fixture_sealed) = host_seed_names(&fixture);
    let host_open: BTreeSet<_> = host_open
        .into_iter()
        .filter(|name| !API_ONLY_SEEDS.contains(name) && !MEMBER_WITHHELD.contains(name))
        .collect();
    let host_sealed: BTreeSet<_> = host_sealed
        .into_iter()
        .filter(|name| !API_ONLY_SEEDS.contains(name) && !CONTEXT_BUILT.contains(name))
        .collect();
    for (kind, fixture, host) in [
        ("open", &fixture_open, &host_open),
        ("sealed", &fixture_sealed, &host_sealed),
    ] {
        let only_fixture: Vec<_> = fixture.difference(host).collect();
        let only_host: Vec<_> = host.difference(fixture).collect();
        assert!(
            only_fixture.is_empty() && only_host.is_empty(),
            "{kind} host seeds differ: only the fixture seeds {only_fixture:?}; only the host seeds {only_host:?}"
        );
    }
}

#[derive(Clone)]
struct HostOnly;

#[test]
fn a_withheld_provide_reserves_its_type_and_resolves() {
    let admitted = probe_admitted(ComposedParts {
        probes: vec![Probe::new("host-only", |c| {
            c.provide::<HostOnly, _>(|_: &Resolved<'_>| {
                Err(systemprompt_extension::ProvideError::Withheld)
            });
        })],
        ..ComposedParts::default()
    });
    let kernel = resolved_kernel(&offline_pool(), &admitted, Dependencies::new())
        .unwrap_or_else(|e| panic!("a withheld provide does not fail the resolve: {e:#}"));
    assert_eq!(
        kernel.resolved().get::<HostOnly>().err(),
        Some(MissingDependency::withheld::<HostOnly>())
    );
    assert!(kernel.state().find::<HostOnly>().is_none());
}
