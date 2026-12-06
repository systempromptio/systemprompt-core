//! The `files-http` host is withheld, not failed, when no user provider is
//! provided, so a route state that reads it fails closed at the mount while
//! the host boots.

use std::sync::Arc;

use systemprompt_extension::ProvideError;
use systemprompt_files_entry::http::host::files_http_host;
use systemprompt_provider_contracts::Dependencies;
use systemprompt_runtime::Kernel;
use systemprompt_traits::{BackgroundTasks, DatabaseHandle};

#[derive(Debug)]
struct StubDb;

impl DatabaseHandle for StubDb {
    fn is_connected(&self) -> bool {
        true
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn into_any(self: Arc<Self>) -> Arc<dyn std::any::Any + Send + Sync> {
        self
    }
}

#[test]
fn the_host_is_withheld_without_a_user_provider() {
    let kernel = Kernel::new(
        Arc::new(StubDb),
        BackgroundTasks::new(),
        Dependencies::default(),
    );
    let outcome = files_http_host(&kernel.resolved());
    assert!(
        matches!(&outcome, Err(ProvideError::Withheld)),
        "{outcome:?}"
    );
}
