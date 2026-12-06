use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;

use systemprompt_engine::config::{Layout, Paths};
use systemprompt_engine::llm::HttpTransport;
use systemprompt_engine::mcp::ClientInfo;
use systemprompt_engine::run::{Engine, EngineOptions, ExtensionSet, Governor};
use systemprompt_engine::store::{IdClock, SessionId, Store};
use systemprompt_harness::governance::Governance;
use systemprompt_identifiers::HostId;
use systemprompt_traits::CancellationToken;

fn engine(root: &Path, cancel: &CancellationToken) -> Engine {
    let governor: Arc<dyn Governor> = Governance::new(cancel, HostId::new("harness"));
    Engine::new(EngineOptions {
        paths: Paths {
            home: root.join("home"),
            data: root.join("data"),
            config: root.join("config"),
            cache: root.join("cache"),
            state: root.join("state"),
            tmp: root.join("tmp"),
        },
        layout: Layout::new(".harness", "harness.json"),
        store: Store::open_in_memory().unwrap(),
        governor,
        transport: Arc::new(HttpTransport::new().unwrap()),
        client_info: ClientInfo::new("harness-test", "0"),
        search_path: Some(OsString::new()),
        path_ext: None,
        extensions: ExtensionSet::default(),
        lsp_client_name: None,
    })
    .unwrap()
}

#[tokio::test]
async fn a_session_the_store_does_not_hold_is_not_found_to_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let engine = engine(dir.path(), &cancel);
    let unknown = SessionId::mint(&IdClock::new());

    assert!(engine.get(&unknown).await.unwrap().is_none());
}
