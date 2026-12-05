//! The composition a headless command runs in: what the window's composition
//! root builds, without a window.
//!
//! Inside the tokio runtime, in this order: the directories, the session
//! store, the instance HTTP client built for the host's id, the accounts,
//! governance installed into the [`GovernorSlot`], the registered members
//! assembled over the host's seeds, the governance and the session store
//! (each member after the members it depends on), the
//! engine built from their engine extensions, then the live sync with their
//! manifest appliers. Shutdown runs in the reverse order of dependence: sync,
//! governance cleared, engine, accounts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;
use std::sync::Arc;

use systemprompt_device::accounts::{
    Accounts, AccountsConfig, AccountsError, Browser, BrowserError, FileAccountStore,
};
use systemprompt_device::client::{HttpClient, HttpClientError};
use systemprompt_device::protocol::ids::InstallId;
use systemprompt_engine::llm::{HttpTransport, TransportError};
use systemprompt_engine::mcp::ClientInfo;
use systemprompt_engine::run::extension::ExtensionSet;
use systemprompt_engine::run::{Engine, EngineError, EngineOptions, Governor};
use systemprompt_engine::store::{Store, StoreError};
use systemprompt_provider_contracts::Dependencies;
use systemprompt_traits::CancellationToken;
use url::Url;

use crate::command::host::{DataRoot, HeadlessHost};
use crate::command::slot::GovernorSlot;
use crate::contract::{DeviceSlotError, EngineExtensions, SpExtensions};
use crate::extension::{Enablement, ExtensionError, ManifestAppliers, SpContext, SpPaths};
use crate::governance::Governance;
use crate::projection::Applier;
use crate::sync::device_credential::DeviceRenewal;
use crate::sync::{SyncDeps, SyncEngine, SyncError};

/// Why the headless composition could not be started.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error("the directory {} could not be created", path.display())]
    Directories {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("the session store could not be opened")]
    Store(#[source] StoreError),
    #[error("the instance HTTP client could not be built")]
    InstanceClient(#[source] HttpClientError),
    #[error("the model HTTP client could not be built")]
    ModelClient(#[source] TransportError),
    #[error("the accounts could not be opened")]
    Accounts(#[source] AccountsError),
    #[error("the registered extensions could not be resolved")]
    Extensions(#[source] ExtensionError),
    #[error("the registered extensions' contributions could not be assembled")]
    Assembly(#[source] DeviceSlotError),
    #[error("the engine could not be started")]
    Engine(#[source] EngineError),
    #[error("the live sync could not be started")]
    Sync(#[source] SyncError),
}

#[derive(Debug, Clone, Copy)]
struct NoBrowser;

impl Browser for NoBrowser {
    fn open(&self, _url: &Url) -> Result<(), BrowserError> {
        Err(BrowserError(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "a headless command opens no browser",
        )))
    }
}

/// The running pieces of one headless command, the install's device renewal
/// the sync engine and the device's session control share, and the values the
/// members provided (the sync engine among them).
#[derive(Debug)]
pub struct Composition {
    pub accounts: Accounts,
    pub store: Store,
    pub engine: Engine,
    pub governance: Arc<Governance>,
    pub sync: SyncEngine,
    pub renewal: DeviceRenewal,
    pub resolved: Dependencies,
    cancel: CancellationToken,
}

fn instance_client(host: &HeadlessHost) -> Result<HttpClient, StartupError> {
    let user_agent = format!("{}/{}", host.info.product, host.info.version);
    HttpClient::new(&user_agent, host.host.clone()).map_err(StartupError::InstanceClient)
}

fn ensure(root: &DataRoot) -> Result<(), StartupError> {
    root.ensure().map_err(|source| StartupError::Directories {
        path: root.root.clone(),
        source,
    })
}

fn accounts(
    host: &HeadlessHost,
    root: &DataRoot,
    http: &HttpClient,
) -> Result<Accounts, StartupError> {
    Accounts::open(AccountsConfig {
        http: http.clone(),
        sealer: Arc::clone(&host.sealer),
        store: Arc::new(FileAccountStore::new(root.accounts_file())),
        product: host.info.product.to_owned(),
        install_id: InstallId::new(uuid::Uuid::new_v4().to_string()),
        browser: Arc::new(NoBrowser),
        device_name: host.device_name.clone(),
    })
    .map_err(StartupError::Accounts)
}

fn client_info(host: &HeadlessHost) -> ClientInfo {
    let mut info = ClientInfo::new(host.info.product, host.info.version);
    info.title = Some(host.info.display_name.to_owned());
    info
}

fn context(
    host: &HeadlessHost,
    root: &DataRoot,
    accounts: &Accounts,
    http: HttpClient,
) -> SpContext {
    SpContext {
        host: host.host.clone(),
        info: host.info,
        paths: SpPaths {
            engine: root.engine_paths(),
            layout: host.layout.clone(),
            state: root.state.clone(),
            cache: root.cache.clone(),
            documents: host.documents.clone(),
        },
        accounts: accounts.clone(),
        http,
        settings: Arc::clone(&host.settings),
        enablement: Enablement::new(),
    }
}

fn assemble(
    host: &HeadlessHost,
    context: &SpContext,
    governance: &Arc<Governance>,
    store: &Store,
) -> Result<Dependencies, StartupError> {
    let seed = host
        .seeds
        .clone()
        .with(Arc::clone(governance))
        .with(store.clone());
    SpExtensions::from_registrations(&host.registrations)
        .map_err(StartupError::Extensions)?
        .assemble(context, seed)
        .map_err(StartupError::Assembly)
}

fn engine_extensions(resolved: &Dependencies) -> Result<ExtensionSet, StartupError> {
    resolved
        .find::<Arc<EngineExtensions>>()
        .map_or_else(
            || Ok(ExtensionSet::default()),
            |extensions| extensions.resolve(),
        )
        .map_err(|source| StartupError::Extensions(ExtensionError::Resolve(source)))
}

fn appliers(resolved: &Dependencies, context: &SpContext) -> Arc<ManifestAppliers> {
    resolved.find::<Arc<ManifestAppliers>>().map_or_else(
        || {
            Arc::new(ManifestAppliers::new(
                Vec::new(),
                context.enablement.clone(),
            ))
        },
        Arc::clone,
    )
}

impl Composition {
    pub fn open_accounts(host: &HeadlessHost, root: &DataRoot) -> Result<Accounts, StartupError> {
        ensure(root)?;
        let http = instance_client(host)?;
        accounts(host, root, &http)
    }

    pub fn start(host: &HeadlessHost, root: &DataRoot) -> Result<Self, StartupError> {
        ensure(root)?;
        let store = Store::open(root.store_file()).map_err(StartupError::Store)?;
        let http = instance_client(host)?;
        let accounts = accounts(host, root, &http)?;
        let cancel = CancellationToken::new();

        let slot = Arc::new(GovernorSlot::default());
        let governance = Governance::new(&cancel, host.host.clone());
        governance.set_verdicts_enabled(host.verdicts_enabled);
        let installed: Arc<dyn Governor> = Arc::<Governance>::clone(&governance);
        slot.install(installed);

        let context = context(host, root, &accounts, http);
        let mut resolved = assemble(host, &context, &governance, &store)?;

        let transport = HttpTransport::new().map_err(StartupError::ModelClient)?;
        let engine_governor: Arc<dyn Governor> = slot;
        let engine = Engine::new(EngineOptions {
            paths: root.engine_paths(),
            layout: host.layout.clone(),
            store: store.clone(),
            governor: engine_governor,
            transport: Arc::new(transport),
            client_info: client_info(host),
            search_path: host.search_path.clone(),
            path_ext: host.path_ext.clone(),
            extensions: engine_extensions(&resolved)?,
            lsp_client_name: Some(host.info.product.to_owned()),
        })
        .map_err(StartupError::Engine)?;

        let renewal = DeviceRenewal::new();
        let sync = SyncEngine::start(SyncDeps {
            accounts: accounts.clone(),
            governance: Arc::clone(&governance),
            appliers: appliers(&resolved, &context),
            applier: Applier::new(root.engine_paths(), host.layout.clone()),
            state_dir: root.state.clone(),
            cache_dir: root.cache.clone(),
            release_version: host.info.version.to_owned(),
            renewal: renewal.clone(),
            cancel: cancel.child_token(),
        })
        .map_err(StartupError::Sync)?;
        resolved.insert(sync.clone());
        tracing::info!(root = %root.root.display(), "headless composition started");
        Ok(Self {
            accounts,
            store,
            engine,
            governance,
            sync,
            renewal,
            resolved,
            cancel,
        })
    }

    pub async fn shutdown(&self) {
        self.sync.shutdown().await;
        self.governance.clear();
        self.engine.shutdown().await;
        self.accounts.shutdown();
        self.cancel.cancel();
        tracing::info!("headless composition stopped");
    }
}
