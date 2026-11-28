//! The one process-wide async runtime the binding library owns.
//!
//! Every exported `async fn` hands its body to [`run`], which spawns it on
//! this runtime and awaits the join handle. The generated Swift `async` and
//! Kotlin `suspend` functions poll only that handle, so the foreign executor
//! never drives Rust I/O and every task (a call, a stream, a state machine)
//! shares one scheduler, one timer wheel and one connection pool.
//!
//! The runtime is sized for a phone: two worker threads, a small blocking
//! pool, built on first use and kept for the life of the process.
//!
//! # How a change reaches the app
//!
//! A state machine reports a change by calling a UniFFI callback interface
//! the app implemented. That call is made from a runtime worker thread,
//! never from the app's main thread. The app hops to its UI thread in one
//! place: the implementation of the callback interface (a `MainActor` hop on
//! iOS, a main-dispatcher hop on Android). Rust never waits on that hop, and
//! a callback never calls back into the library synchronously.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::sync::OnceLock;

use tokio::runtime::{Builder, Runtime};

use crate::error::MobileError;

const WORKER_THREADS: usize = 2;
const MAX_BLOCKING_THREADS: usize = 4;
const THREAD_NAME: &str = "systemprompt-mobile";

static RUNTIME: OnceLock<Option<Runtime>> = OnceLock::new();

/// The library's runtime, built on first use.
pub fn runtime() -> Result<&'static Runtime, MobileError> {
    RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(WORKER_THREADS)
                .max_blocking_threads(MAX_BLOCKING_THREADS)
                .thread_name(THREAD_NAME)
                .enable_all()
                .build()
                .inspect_err(|error| {
                    tracing::error!(%error, "the mobile runtime could not be built");
                })
                .ok()
        })
        .as_ref()
        .ok_or_else(MobileError::runtime_unavailable)
}

/// Runs `work` on the library's runtime and waits for its result. The body
/// of every exported `async fn` goes through here.
pub async fn run<F, T>(work: F) -> Result<T, MobileError>
where
    F: Future<Output = Result<T, MobileError>> + Send + 'static,
    T: Send + 'static,
{
    let handle = runtime()?.spawn(work);
    handle
        .await
        .map_err(|error| MobileError::internal(&error))?
}
