//! Prometheus recorder installation and HTTP metrics rendering.
//!
//! The recorder installs once per process with core's histogram buckets plus
//! those every extension declares through `Extension::metrics`; each
//! extension descriptor is described after install so `/metrics` carries its
//! help text. The gateway's latency histograms and stream gauge are the
//! `gateway` member's descriptors, so a node without it installs none.
//!
//! [`http_load_snapshot`] sums the installed recorder's own series, so a host
//! can show HTTP load without a metrics port: `requests_total`,
//! `failed_total` (5xx) and `in_flight` are the requests [`track_metrics`]
//! sees, which are the admitted ones; `shed_total` and `in_flight_limit`
//! (0 when no ceiling is set) are the load shedder's. Before the recorder is
//! installed every count is 0.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use axum::extract::{MatchedPath, Request};
use axum::http::header::CONTENT_TYPE;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use metrics_exporter_prometheus::{Matcher, PrometheusBuilder, PrometheusHandle};
use systemprompt_events::EventBroadcasters;

use super::readiness::ReadinessState;
use systemprompt_extension::{MetricDescriptor, MetricKind};
use systemprompt_identifiers::InstanceId;
use systemprompt_traits::OwnedTask;

const METRICS_CONTENT_TYPE: &str = "text/plain; version=0.0.4; charset=utf-8";

const HTTP_REQUESTS_TOTAL: &str = "http_requests_total";
pub(crate) const HTTP_REQUEST_DURATION_SECONDS: &str = "http_request_duration_seconds";
pub(crate) const HTTP_BUCKETS: [f64; 11] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];
const HTTP_REQUESTS_IN_FLIGHT: &str = "http_requests_in_flight";
const SSE_CONNECTIONS: &str = "sse_active_connections";

/// This process's HTTP load since start, read without a metrics recorder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HttpLoadSnapshot {
    pub requests_total: u64,
    pub failed_total: u64,
    pub in_flight: u64,
    pub in_flight_limit: u64,
    pub shed_total: u64,
}

#[must_use]
pub fn http_load_snapshot() -> HttpLoadSnapshot {
    RECORDER
        .get()
        .map_or_else(HttpLoadSnapshot::default, |handle| {
            http_load_from(&handle.render())
        })
}

fn http_load_from(rendered: &str) -> HttpLoadSnapshot {
    use crate::services::middleware::load_shed::{HTTP_IN_FLIGHT_LIMIT, HTTP_LOAD_SHED_TOTAL};
    let mut load = HttpLoadSnapshot::default();
    for line in rendered.lines().filter(|line| !line.starts_with('#')) {
        let Some((series, value)) = line.rsplit_once(' ') else {
            continue;
        };
        let Ok(count) = value.parse::<u64>() else {
            continue;
        };
        let name = series.split('{').next().unwrap_or(series);
        match name {
            HTTP_REQUESTS_TOTAL => {
                load.requests_total = load.requests_total.saturating_add(count);
                if series.contains("status=\"5") {
                    load.failed_total = load.failed_total.saturating_add(count);
                }
            },
            HTTP_REQUESTS_IN_FLIGHT => load.in_flight = load.in_flight.saturating_add(count),
            HTTP_LOAD_SHED_TOTAL => load.shed_total = load.shed_total.saturating_add(count),
            HTTP_IN_FLIGHT_LIMIT => load.in_flight_limit = count,
            _ => {},
        }
    }
    load
}

// Why: the metrics crate's global recorder is process-wide and set-once, and
// `metrics::set_global_recorder` rejects a second installation; `RECORDER`
// holds the installed handle and `RECORDER_INIT` serialises the one install.
static RECORDER: OnceLock<PrometheusHandle> = OnceLock::new();
static RECORDER_INIT: Mutex<()> = Mutex::new(());

pub fn install_recorder(
    instance_id: &InstanceId,
    extension_metrics: &[MetricDescriptor],
) -> anyhow::Result<PrometheusHandle> {
    if let Some(handle) = RECORDER.get() {
        return Ok(handle.clone());
    }
    let _guard = RECORDER_INIT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(handle) = RECORDER.get() {
        return Ok(handle.clone());
    }
    let mut builder = super::ops_metrics::with_buckets(PrometheusBuilder::new())?;
    for descriptor in extension_metrics {
        if let MetricKind::Histogram { buckets } = descriptor.kind {
            builder = builder
                .set_buckets_for_metric(Matcher::Full(descriptor.name.to_owned()), buckets)?;
        }
    }
    let handle = builder
        .add_global_label("instance", instance_id.as_str())
        .set_buckets_for_metric(
            Matcher::Full(HTTP_REQUEST_DURATION_SECONDS.to_owned()),
            &HTTP_BUCKETS,
        )?
        .install_recorder()
        .map_err(|e| anyhow::anyhow!("failed to install Prometheus recorder: {e}"))?;
    describe_metrics();
    describe_extension_metrics(extension_metrics);
    Ok(RECORDER.get_or_init(|| handle).clone())
}

fn describe_extension_metrics(extension_metrics: &[MetricDescriptor]) {
    for descriptor in extension_metrics {
        match descriptor.kind {
            MetricKind::Counter => metrics::describe_counter!(descriptor.name, descriptor.help),
            MetricKind::Gauge => metrics::describe_gauge!(descriptor.name, descriptor.help),
            MetricKind::Histogram { .. } => {
                metrics::describe_histogram!(descriptor.name, descriptor.help);
            },
        }
    }
}

fn describe_metrics() {
    use crate::services::middleware::load_shed::{
        HTTP_IN_FLIGHT_LIMIT, HTTP_IN_FLIGHT_SATURATION, HTTP_LOAD_SHED_TOTAL,
        HTTP_PROBE_SHED_TOTAL,
    };
    super::pool_metrics::describe();
    super::ops_metrics::describe();
    super::config_fingerprint::describe();
    metrics::describe_counter!(
        HTTP_LOAD_SHED_TOTAL,
        "Requests refused with 503 because the in-flight ceiling was reached"
    );
    metrics::describe_counter!(
        HTTP_PROBE_SHED_TOTAL,
        "Health, readiness and metrics requests refused with 503 because the probe ceiling was \
         reached"
    );
    metrics::describe_gauge!(
        HTTP_IN_FLIGHT_LIMIT,
        "Configured server.max_in_flight ceiling"
    );
    metrics::describe_gauge!(
        HTTP_IN_FLIGHT_SATURATION,
        "Fraction of the in-flight ceiling in use (1.0 = shedding)"
    );
    metrics::describe_gauge!(
        systemprompt_scheduler::services::config_reconcile::CONFIG_DRIFT_ROWS,
        "Rows of a config plane that differ from its declaration after the last reconcile pass"
    );
    metrics::describe_gauge!(
        systemprompt_scheduler::services::config_reconcile::CONFIG_PLANE_INFO,
        "1 for the declaration hash a config plane last reconciled against"
    );
    metrics::describe_histogram!(
        HTTP_REQUEST_DURATION_SECONDS,
        metrics::Unit::Seconds,
        "HTTP request duration by method, matched path and status"
    );
}

#[derive(Clone)]
pub struct MetricsState {
    pub handle: PrometheusHandle,
    pub broadcasters: Arc<EventBroadcasters>,
}

impl std::fmt::Debug for MetricsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MetricsState")
            .field("handle", &"PrometheusHandle")
            .field("broadcasters", &self.broadcasters)
            .finish()
    }
}

pub fn metrics_router(state: MetricsState) -> axum::Router {
    axum::Router::new()
        .route("/metrics", axum::routing::get(handle_metrics))
        .with_state(state)
}

pub async fn serve_metrics_listener(
    addr: std::net::SocketAddr,
    state: MetricsState,
    readiness: &ReadinessState,
) -> anyhow::Result<OwnedTask<()>> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let mut readiness = readiness.subscribe();
    let shutdown = async move {
        loop {
            match readiness.recv().await {
                Ok(super::readiness::ReadinessEvent::ApiShuttingDown) | Err(_) => break,
                Ok(_) => {},
            }
        }
    };
    tracing::info!(%addr, "metrics listener bound");
    Ok(OwnedTask::spawn("metrics_listener", async move {
        if let Err(error) = axum::serve(listener, metrics_router(state))
            .with_graceful_shutdown(shutdown)
            .await
        {
            tracing::warn!(error = %error, "metrics listener exited with error");
        }
    }))
}

pub async fn handle_metrics(
    axum::extract::State(state): axum::extract::State<MetricsState>,
) -> Response {
    refresh_connection_gauges(&state.broadcasters).await;
    let body = state.handle.render();
    ([(CONTENT_TYPE, METRICS_CONTENT_TYPE)], body).into_response()
}

async fn refresh_connection_gauges(broadcasters: &EventBroadcasters) {
    let connections = broadcasters.total_connections().await;

    metrics::gauge!(SSE_CONNECTIONS, "channel" => "context").set(connections.context as f64);
    metrics::gauge!(SSE_CONNECTIONS, "channel" => "agui").set(connections.agui as f64);
    metrics::gauge!(SSE_CONNECTIONS, "channel" => "a2a").set(connections.a2a as f64);
    metrics::gauge!(SSE_CONNECTIONS, "channel" => "analytics").set(connections.analytics as f64);
}

pub async fn track_metrics(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| req.uri().path().to_owned(), |m| m.as_str().to_owned());

    let in_flight = metrics::gauge!(HTTP_REQUESTS_IN_FLIGHT);
    in_flight.increment(1.0);

    let start = Instant::now();
    let response = next.run(req).await;
    let elapsed = start.elapsed().as_secs_f64();

    in_flight.decrement(1.0);

    let status = response.status().as_u16().to_string();
    let method = method.to_string();

    metrics::counter!(
        HTTP_REQUESTS_TOTAL,
        "method" => method.clone(),
        "path" => path.clone(),
        "status" => status.clone(),
    )
    .increment(1);
    metrics::histogram!(
        HTTP_REQUEST_DURATION_SECONDS,
        "method" => method,
        "path" => path,
        "status" => status,
    )
    .record(elapsed);

    response
}
