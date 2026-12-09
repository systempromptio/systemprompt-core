//! Graceful shutdown: signal wait, pre-stop delay, child termination,
//! forced-exit backstop. Every window comes from the profile's
//! `server.shutdown` block ([`ShutdownConfig`]).
//!
//! On the first signal `/readyz` flips to `draining` at once, but the listener
//! keeps accepting for the pre-stop delay so a balancer can deregister the
//! node before connections are refused. The connection drain then gets its
//! full window measured from the end of that delay. When it runs out, the
//! process's [`StreamDrain`] is raised so open streams close themselves with a
//! terminal error frame, and the listener gets a short flush window before the
//! remaining connections are dropped.
//!
//! The wait resolves on `SIGTERM`, `Ctrl-C`, or the [`ShutdownRequest`] the
//! listener was bound with — the handle an admin action raises when it needs
//! the supervisor to restart the process on new content.
//!
//! Ordering matters. Axum starts draining connections only once
//! `shutdown_signal` resolves, so the run loop bounds that drain with
//! [`join_within_drain_grace`] and arms the hard `arm_forced_exit` deadline
//! only afterwards — a single deadline spanning both would let a wedged SSE
//! stream consume the whole budget and kill the process before any child was
//! signalled. A second signal forces an immediate exit in either window: the
//! drain guard watches for it, and so does the backstop the run loop holds
//! (and aborts once teardown completes). [`drain`] then shuts the process's
//! [`BackgroundTasks`] down alongside
//! child termination and before the log writer flushes, so post-response
//! audit and analytics writes still land. A forced exit reports a non-zero
//! status: the teardown did not complete.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;
use systemprompt_database::{ServiceModule, ServiceRepository};
use systemprompt_events::EventBridgeHandle;
use systemprompt_loader::subprocess::{ChildClaim, ChildKind, SpawnStamp, StopOutcome};
use systemprompt_logging::LoggingRuntime;
use systemprompt_manifest::Config;
use systemprompt_manifest::profile::ShutdownConfig;
use systemprompt_provider_contracts::MissingDependency;
use systemprompt_runtime::{AppContext, ShutdownRequest};
use systemprompt_scheduler::SchedulerHandle;
use systemprompt_traits::{BackgroundTasks, DrainOutcome, OwnedTask, StreamDrain};

use super::readiness::ReadinessState;

const FORCED_EXIT_CODE: i32 = 1;

pub(super) async fn shutdown_signal(
    restart: ShutdownRequest,
    timings: ShutdownConfig,
    readiness: Arc<ReadinessState>,
) {
    wait_for_signal(&restart).await;
    readiness.signal_shutdown();
    let delay = timings.pre_stop_delay();
    if delay.is_zero() {
        return;
    }
    tracing::info!(
        pre_stop_delay_secs = timings.pre_stop_delay_secs,
        "Readiness draining; still accepting connections for the pre-stop delay"
    );
    tokio::select! {
        () = tokio::time::sleep(delay) => {},
        never = exit_on_second_signal(&restart) => match never {},
    }
}

async fn wait_for_signal(restart: &ShutdownRequest) {
    let restart_requested = restart.requested();

    let ctrl_c = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %e, "Failed to install Ctrl-C handler");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            },
            Err(e) => {
                tracing::error!(error = %e, "Failed to install SIGTERM handler");
                std::future::pending::<()>().await;
            },
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => tracing::info!("Received Ctrl-C, shutting down"),
        () = terminate => tracing::info!("Received SIGTERM, shutting down"),
        () = restart_requested => tracing::info!("Restart requested in-process, shutting down"),
    }
}

async fn exit_on_second_signal(restart: &ShutdownRequest) -> Infallible {
    wait_for_signal(restart).await;
    tracing::warn!("Second shutdown signal received, forcing immediate exit");
    force_exit();
}

pub(super) fn arm_forced_exit(restart: ShutdownRequest, timings: ShutdownConfig) -> OwnedTask<()> {
    OwnedTask::spawn("forced_exit_backstop", async move {
        tokio::select! {
            () = tokio::time::sleep(timings.forced_exit_grace()) => {
                tracing::warn!(
                    grace_secs = timings.forced_exit_grace_secs,
                    "Shutdown teardown exceeded grace window, forcing exit"
                );
                force_exit();
            },
            never = exit_on_second_signal(&restart) => match never {},
        }
    })
}

#[expect(
    clippy::exit,
    reason = "forced process exit is the explicit purpose of the shutdown backstops"
)]
fn force_exit() -> ! {
    std::process::exit(FORCED_EXIT_CODE);
}

pub async fn join_within_drain_grace(
    serve: impl Future<Output = anyhow::Result<()>>,
    restart: &ShutdownRequest,
    timings: &ShutdownConfig,
    streams: &StreamDrain,
    readiness: &ReadinessState,
) -> anyhow::Result<()> {
    use super::readiness::ReadinessEvent;
    use tokio::sync::broadcast::error::RecvError;

    let mut serve = std::pin::pin!(serve);
    let mut readiness = readiness.subscribe();

    loop {
        tokio::select! {
            result = &mut serve => return result,
            event = readiness.recv() => match event {
                Ok(ReadinessEvent::ApiShuttingDown) => break,
                Ok(ReadinessEvent::ApiReady) | Err(RecvError::Lagged(_)) => (),
                Err(RecvError::Closed) => return serve.await,
            },
        }
    }

    tokio::select! {
        result = &mut serve => return result,
        never = exit_on_second_signal(restart) => match never {},
        () = tokio::time::sleep(timings.pre_stop_delay() + timings.stream_drain_deadline()) => {},
    }

    tracing::warn!(
        pre_stop_delay_secs = timings.pre_stop_delay_secs,
        drain_grace_secs = timings.drain_grace_secs,
        longest_stream_secs = timings.longest_stream_secs,
        stream_drain_secs = timings.stream_drain_deadline().as_secs(),
        "Connection drain exceeded grace window; ending open streams before terminating children"
    );
    streams.end_streams();
    tokio::select! {
        result = &mut serve => result,
        never = exit_on_second_signal(restart) => match never {},
        () = tokio::time::sleep(ShutdownConfig::stream_flush_grace()) => Ok(()),
    }
}

pub async fn drain(
    ctx: &AppContext,
    scheduler: Option<SchedulerHandle>,
) -> Result<(), MissingDependency> {
    let state = ctx.kernel().state();
    let config = state.get::<Arc<Config>>()?;
    let timings = config.shutdown;
    let background_tasks = state.get::<BackgroundTasks>()?;
    let logging = state.get::<LoggingRuntime>()?;
    state.get::<Arc<EventBridgeHandle>>()?.shutdown().await;

    if let Some(handle) = scheduler
        && let Err(e) = handle.shutdown().await
    {
        tracing::warn!(error = %e, "Scheduler failed to drain cleanly");
    }

    let (background, children) = tokio::join!(
        background_tasks.shutdown(timings.background_grace()),
        terminate_children(ctx),
    );
    if let DrainOutcome::TimedOut { in_flight } = background {
        tracing::warn!(
            in_flight,
            grace_secs = timings.background_grace_secs,
            "Background work still running when the shutdown drain expired"
        );
    }

    if let Err(e) = logging.sink().shutdown().await {
        tracing::warn!(error = %e, "Database log writer failed to flush on shutdown");
    }
    children
}

pub async fn terminate_children(ctx: &AppContext) -> Result<(), MissingDependency> {
    let state = ctx.kernel().state();
    let repo = state.get::<Arc<ServiceRepository>>()?;
    let grace = state.get::<Arc<Config>>()?.shutdown.child_grace();

    tokio::join!(
        terminate_agent_children(repo, grace),
        terminate_mcp_children(repo, grace),
    );
    Ok(())
}

async fn terminate_agent_children(repo: &ServiceRepository, grace: Duration) {
    let names = match repo.list_all_agent_service_names().await {
        Ok(names) => names,
        Err(e) => {
            tracing::warn!(error = %e, "Failed to list agent services for shutdown");
            return;
        },
    };

    futures_util::future::join_all(names.into_iter().map(|name| async move {
        if let Ok(Some(service)) = repo.find_service_by_name(ServiceModule::Agent, &name).await {
            terminate_service_child(repo, &service, ChildKind::Agent, grace).await;
        }
    }))
    .await;
}

async fn terminate_mcp_children(repo: &ServiceRepository, grace: Duration) {
    let services = match repo.list_mcp_services().await {
        Ok(services) => services,
        Err(e) => {
            tracing::warn!(error = %e, "Failed to list MCP services for shutdown");
            return;
        },
    };

    futures_util::future::join_all(services.into_iter().map(|service| async move {
        terminate_service_child(repo, &service, ChildKind::Mcp, grace).await;
    }))
    .await;
}

async fn terminate_service_child(
    repo: &ServiceRepository,
    service: &systemprompt_database::ServiceConfig,
    kind: ChildKind,
    grace: Duration,
) {
    let name = &service.name;
    let Some(pid) = service.pid.and_then(|p| u32::try_from(p).ok()) else {
        return;
    };
    let claim = ChildClaim::spawned(
        kind,
        name,
        SpawnStamp::recorded(service.pid, service.spawn_nonce.as_ref()),
    );
    match systemprompt_loader::subprocess::stop_owned(pid, &claim, grace).await {
        Ok(StopOutcome::NotRunning) => {},
        Ok(StopOutcome::NotOurs) => {
            tracing::warn!(
                service = %name,
                pid,
                "Recorded PID is alive but is not our child (recycled/stale); clearing registry row without signalling"
            );
            if let Err(e) = repo.update_service_stopped(service.module_name, name).await {
                tracing::warn!(service = %name, error = %e, "Failed to clear stale service PID");
            }
        },
        Ok(StopOutcome::Stopped(termination)) => {
            tracing::info!(service = %name, pid, ?termination, "Terminated child process group on shutdown");
        },
        Err(e) => {
            tracing::warn!(service = %name, pid, error = %e, "Child process group survived shutdown signal");
        },
    }
}
