//! A context over a throwaway accounts store, in-memory settings, and small
//! extensions to resolve.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value};
use systemprompt_device::accounts::{
    Accounts, AccountsConfig, Browser, BrowserError, FileAccountStore,
};
use systemprompt_device::client::HttpClient;
use systemprompt_device::protocol::ids::InstallId;
use systemprompt_engine::config::{Layout, Paths};
use systemprompt_harness::contract::{DeviceContributions, SpExtension};
use systemprompt_harness::extension::{
    Enablement, ExtensionId, ExtensionMetadata, HostInfo, SettingsAccess, SpContext, SpPaths,
};
use systemprompt_identifiers::HostId;
use tokio::sync::watch;
use url::Url;

#[derive(Debug)]
struct NoBrowser;

impl Browser for NoBrowser {
    fn open(&self, _url: &Url) -> Result<(), BrowserError> {
        Ok(())
    }
}

pub(crate) struct MemorySettings {
    values: Mutex<std::collections::BTreeMap<ExtensionId, Map<String, Value>>>,
    changes: watch::Sender<u64>,
}

impl MemorySettings {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            values: Mutex::new(std::collections::BTreeMap::new()),
            changes: watch::channel(0).0,
        })
    }
}

impl SettingsAccess for MemorySettings {
    fn read(&self, extension: &ExtensionId) -> Option<Map<String, Value>> {
        self.values.lock().unwrap().get(extension).cloned()
    }

    fn write(&self, extension: &ExtensionId, values: Map<String, Value>) {
        self.values
            .lock()
            .unwrap()
            .insert(extension.clone(), values);
        self.changes.send_modify(|count| *count += 1);
    }

    fn changes(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }
}

fn engine_paths(root: &Path) -> Paths {
    Paths {
        home: root.join("home"),
        data: root.join("data"),
        config: root.join("config"),
        cache: root.join("cache"),
        state: root.join("state"),
        tmp: root.join("tmp"),
    }
}

pub(crate) fn context(root: &Path) -> SpContext {
    let host = HostId::new("harness");
    let http = HttpClient::new("harness-tests/0", host.clone()).unwrap();
    let accounts = Accounts::open(AccountsConfig {
        http: http.clone(),
        sealer: Arc::new(systemprompt_device::secure::MemorySealer::for_tests()),
        store: Arc::new(FileAccountStore::new(root.join("accounts.json"))),
        product: "Harness Tests".to_owned(),
        install_id: InstallId::new("install-1"),
        browser: Arc::new(NoBrowser),
        device_name: "Harness Tests on WS-1".to_owned(),
    })
    .unwrap();
    SpContext {
        host,
        info: HostInfo {
            product: "Harness Tests",
            display_name: "Harness Tests",
            version: "0.0.0",
        },
        paths: SpPaths {
            engine: engine_paths(root),
            layout: Layout::new(".harness", "harness.json"),
            state: root.join("state"),
            cache: root.join("cache"),
            documents: None::<PathBuf>,
        },
        accounts,
        http,
        settings: MemorySettings::new(),
        enablement: Enablement::new(),
    }
}

pub(crate) fn id(value: &str) -> ExtensionId {
    ExtensionId::try_new(value).unwrap()
}

pub(crate) struct Plain(pub(crate) ExtensionMetadata);

impl SpExtension for Plain {
    fn metadata(&self) -> ExtensionMetadata {
        self.0.clone()
    }

    fn contribute(&self, _c: &mut DeviceContributions<'_>) {}
}

pub(crate) fn plain(value: &str, priority: u32) -> Arc<dyn SpExtension> {
    Arc::new(Plain(
        ExtensionMetadata::new(id(value), "plain").with_priority(priority),
    ))
}
