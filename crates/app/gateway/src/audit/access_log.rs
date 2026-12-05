//! Access-log records for gateway requests.
//!
//! A gateway request produces two records. The `headers` record is written by
//! the HTTP middleware [`layer`] wraps the gateway surface in, when the
//! response head is ready; for a streamed
//! response that is long before the outcome is known, so a `terminal` record
//! is written by [`log_gateway_terminal`] once the body has finished —
//! carrying the true status, the full elapsed time, and any upstream error.
//! Without the second record a stream that fails mid-body is logged as the 200
//! its headers promised.
//!
//! Timer-driven bridge routes are the exception. A bridge polls `profile`,
//! `profile/usage` and `heartbeat` on a fixed interval and checks `latest` and
//! `manifest` on its own schedule, and a harness checks its own `latest` the
//! same way, so a successful hit on one of those is
//! evidence of nothing: persisting every one of them made those five routes
//! nine of every ten rows in a production `logs` table (392k of 439k in three
//! weeks) while the ten thousand inference calls the table exists to record sat
//! underneath. Successes on a polling route are emitted to the tracing
//! subscriber at debug and never reach the database
//! ([`persists_access_record`]); failures on the same routes still persist,
//! because a 401 heartbeat or a 502 update check is the signal an operator
//! looks for.
//!
//! The gateway router assigns no trace of its own. A `headers` record is
//! logged on the trace the handler resolved ([`GatewayLogIdentity`]), else on
//! the trace the caller sent (`x-trace-id` or `traceparent`), else on
//! [`TraceId::system`], the sentinel the trace facts projection never queues.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Instant;

use axum::Router;
use axum::extract::{OriginalUri, Request, State};
use axum::middleware::Next;
use axum::response::Response;
use systemprompt_identifiers::TraceId;
use systemprompt_logging::{LogActor, LogEntry, LogLevel, LoggingRuntime};
use systemprompt_models::ApiPaths;
use systemprompt_security::HeaderExtractor;

use crate::surface::GatewayLogIdentity;

pub const PHASE_HEADERS: &str = "headers";
pub const PHASE_TERMINAL: &str = "terminal";
pub const LOG_TARGET: &str = "systemprompt_api::gateway";

const POLLING_ROUTES: [&str; 6] = [
    "/v1/bridge/profile",
    "/v1/bridge/profile/usage",
    "/v1/bridge/heartbeat",
    "/v1/bridge/latest",
    "/v1/bridge/manifest",
    "/v1/harness/latest",
];

pub fn persists_access_record(path: &str, status: u16) -> bool {
    status >= 400 || !POLLING_ROUTES.contains(&path)
}

/// Method, path, and start instant captured by the gateway access-log
/// middleware, carried so terminal outcomes can be logged against the same
/// request line after the response body has finished streaming.
#[derive(Debug, Clone)]
pub struct GatewayAccessLog {
    pub method: String,
    pub path: String,
    pub started: Instant,
}

pub const fn level_for(status: u16) -> LogLevel {
    if status >= 500 {
        LogLevel::Error
    } else if status >= 400 {
        LogLevel::Warn
    } else {
        LogLevel::Info
    }
}

#[derive(Debug)]
pub struct TerminalOutcome<'a> {
    pub access: &'a GatewayAccessLog,
    pub status: u16,
    pub actor: LogActor,
    pub error: Option<&'a str>,
    pub dropped_frames: u32,
}

pub fn log_gateway_terminal(logging: &LoggingRuntime, outcome: TerminalOutcome<'_>) {
    let TerminalOutcome {
        access,
        status,
        actor,
        error,
        dropped_frames,
    } = outcome;
    let elapsed_ms = access.started.elapsed().as_millis() as u64;
    let method = access.method.as_str();
    let path = access.path.as_str();
    let persist = persists_access_record(path, status);

    if status >= 500 {
        tracing::error!(
            method,
            path,
            status,
            elapsed_ms,
            error,
            "gateway stream failed"
        );
    } else if status >= 400 {
        tracing::warn!(
            method,
            path,
            status,
            elapsed_ms,
            error,
            "gateway stream aborted"
        );
    } else if dropped_frames > 0 {
        tracing::warn!(
            method,
            path,
            status,
            elapsed_ms,
            dropped_frames,
            "gateway stream completed with undecodable upstream frames withheld"
        );
    } else if persist {
        tracing::info!(method, path, status, elapsed_ms, "gateway stream completed");
    } else {
        tracing::debug!(method, path, status, elapsed_ms, "gateway poll completed");
    }

    if !persist {
        return;
    }
    let metadata = serde_json::json!({
        "kind": "access_log",
        "method": method,
        "path": path,
        "status": status,
        "elapsed_ms": elapsed_ms,
        "phase": PHASE_TERMINAL,
        "error": error,
        "dropped_frames": dropped_frames,
    });
    let level = if dropped_frames > 0 && status < 400 {
        LogLevel::Warn
    } else {
        level_for(status)
    };
    let entry = LogEntry::new(
        level,
        LOG_TARGET,
        format!("{method} {path} -> {status} ({elapsed_ms}ms)"),
        actor,
    )
    .with_metadata(metadata);
    logging.enqueue(entry);
}

pub fn layer(logging: &LoggingRuntime, router: Router) -> Router {
    router.layer(axum::middleware::from_fn_with_state(
        logging.clone(),
        log_gateway_request,
    ))
}

#[must_use]
pub fn gateway_log_actor(
    logging: &LoggingRuntime,
    resp: &Response,
    caller_trace: Option<TraceId>,
) -> LogActor {
    resp.extensions().get::<GatewayLogIdentity>().map_or_else(
        || logging.platform_actor(caller_trace.unwrap_or_else(TraceId::system)),
        |identity| {
            LogActor::new(
                identity.user.clone(),
                identity.session.clone(),
                identity.trace.clone(),
            )
        },
    )
}

async fn log_gateway_request(
    State(logging): State<LoggingRuntime>,
    req: Request,
    next: Next,
) -> Response {
    let method = req.method().clone();
    // Why: Axum strips the mount prefix from `req.uri()` inside a nested router.
    let path = req.extensions().get::<OriginalUri>().map_or_else(
        || format!("{}{}", ApiPaths::GATEWAY_BASE, req.uri().path()),
        |orig| orig.path().to_owned(),
    );
    let started = Instant::now();
    let caller_trace = HeaderExtractor::extract_caller_trace_id(req.headers());
    let mut req = req;
    req.extensions_mut().insert(GatewayAccessLog {
        method: method.to_string(),
        path: path.clone(),
        started,
    });
    let resp = next.run(req).await;
    let status = resp.status().as_u16();
    let elapsed_ms = started.elapsed().as_millis() as u64;

    let metadata = serde_json::json!({
        "kind": "access_log",
        "method": method.to_string(),
        "path": path,
        "status": status,
        "elapsed_ms": elapsed_ms,
        "phase": PHASE_HEADERS,
    });

    let level = level_for(status);
    let persist = persists_access_record(&path, status);

    if status >= 500 {
        tracing::error!(method = %method, path = %path, status, elapsed_ms, "gateway request failed");
    } else if status >= 400 {
        tracing::warn!(method = %method, path = %path, status, elapsed_ms, "gateway request rejected");
    } else if persist {
        tracing::info!(method = %method, path = %path, status, elapsed_ms, "gateway request");
    } else {
        tracing::debug!(method = %method, path = %path, status, elapsed_ms, "gateway poll");
    }

    if !persist {
        return resp;
    }

    let entry = LogEntry::new(
        level,
        LOG_TARGET,
        format!("{method} {path} -> {status} ({elapsed_ms}ms)"),
        gateway_log_actor(&logging, &resp, caller_trace),
    )
    .with_metadata(metadata);
    logging.enqueue(entry);

    resp
}
