//! The build the runner signs in and runs as: the harness composition with
//! its registered extensions, an in-memory sealer and settings, under one
//! fresh directory.

use std::path::Path;
use std::sync::Arc;

use systemprompt_device::secure::MemorySealer;
use systemprompt_engine::config::Layout;
use systemprompt_harness::command::{HeadlessHost, MemorySettings};
use systemprompt_harness::contract::Dependencies;
use systemprompt_harness::extension::HostInfo;
use systemprompt_harness::members::core_members;
use systemprompt_harness::members::routines::RoutinesExtension;
use systemprompt_identifiers::HostId;

pub const PRODUCT: &str = "golden-runner";
pub const PROJECT_DIR: &str = ".harness";

pub fn host(dir: &Path) -> HeadlessHost {
    HeadlessHost {
        host: HostId::new("harness"),
        info: HostInfo {
            product: PRODUCT,
            display_name: "Golden Runner",
            version: "0.0.0",
        },
        layout: Layout::new(PROJECT_DIR, "harness.json"),
        seeds: Dependencies::new(),
        device_name: "Golden runner".to_owned(),
        data_root: dir.join("root"),
        home: dir.join("home"),
        documents: None,
        sealer: Arc::new(MemorySealer::for_tests()),
        settings: Arc::new(MemorySettings::default()),
        registrations: core_members()
            .into_iter()
            .filter(|registration| registration.id != RoutinesExtension::ID)
            .collect(),
        verdicts_enabled: true,
        search_path: None,
        path_ext: None,
    }
}
