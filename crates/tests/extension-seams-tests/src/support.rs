use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde_json::{Map, Value};
use systemprompt::device::accounts::{
    Accounts, AccountsConfig, Browser, BrowserError, FileAccountStore,
};
use systemprompt::device::client::{CredentialError, CredentialSource, Freshness, HttpClient};
use systemprompt::device::protocol::Jwt;
use systemprompt::device::secure::MemorySealer;
use systemprompt::engine::config::{Layout, Paths};
use systemprompt::harness::extension::{
    Enablement, ExtensionId, HostInfo, SettingsAccess, SpContext, SpPaths,
};
use systemprompt_identifiers::{HostId, InstallId};
use tokio::sync::watch;
use url::Url;

pub(crate) const FIXTURE_HOST: &str = "fixture-host";

pub(crate) fn host() -> HostId {
    HostId::try_new(FIXTURE_HOST).expect("fixture host id")
}

pub(crate) fn http() -> HttpClient {
    HttpClient::new("extension-seams-tests/0", host()).expect("http client")
}

#[derive(Debug)]
pub(crate) struct StaticJwt;

#[async_trait]
impl CredentialSource for StaticJwt {
    async fn jwt(&self, _freshness: Freshness) -> Result<Jwt, CredentialError> {
        Ok(Jwt::new("header.claims.signature").expect("jwt"))
    }

    async fn rejected(&self) {}
}

pub(crate) fn credentials() -> Arc<dyn CredentialSource> {
    Arc::new(StaticJwt)
}

#[derive(Debug)]
struct NoBrowser;

impl Browser for NoBrowser {
    fn open(&self, _url: &Url) -> Result<(), BrowserError> {
        Ok(())
    }
}

pub(crate) struct MemorySettings {
    values: Mutex<BTreeMap<ExtensionId, Map<String, Value>>>,
    changes: watch::Sender<u64>,
}

impl MemorySettings {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            values: Mutex::new(BTreeMap::new()),
            changes: watch::channel(0).0,
        })
    }

    pub(crate) fn stored(&self, extension: &ExtensionId) -> Option<Map<String, Value>> {
        self.read(extension)
    }
}

impl SettingsAccess for MemorySettings {
    fn read(&self, extension: &ExtensionId) -> Option<Map<String, Value>> {
        self.values
            .lock()
            .expect("settings lock")
            .get(extension)
            .cloned()
    }

    fn write(&self, extension: &ExtensionId, values: Map<String, Value>) {
        self.values
            .lock()
            .expect("settings lock")
            .insert(extension.clone(), values);
        self.changes.send_modify(|count| *count += 1);
    }

    fn changes(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }
}

pub(crate) fn context(root: &Path, settings: Arc<dyn SettingsAccess>) -> SpContext {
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
            layout: Layout::new(".fixture", "fixture.json"),
            state: root.join("state"),
            cache: root.join("cache"),
            documents: None,
        },
        accounts,
        http: http(),
        settings,
        enablement: Enablement::new(),
    }
}
