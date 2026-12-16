//! The gateway access record of a request the handler resolved no trace for
//! is logged on the trace the caller sent, and on the `system` sentinel only
//! when the caller sent none.

use axum::http::{HeaderMap, HeaderValue};
use axum::response::Response;
use systemprompt_api::routes::gateway::access_log::gateway_log_actor;
use systemprompt_identifiers::{TraceId, headers};
use systemprompt_security::HeaderExtractor;
use systemprompt_test_fixtures::fixture_logging_runtime;

fn caller_trace(name: &'static str, value: &str) -> Option<TraceId> {
    let mut map = HeaderMap::new();
    map.insert(name, HeaderValue::from_str(value).unwrap());
    HeaderExtractor::extract_caller_trace_id(&map)
}

#[test]
fn a_traced_request_logs_its_trace() {
    let logging = fixture_logging_runtime();
    let trace = caller_trace(headers::TRACE_ID, "bridge-trace-1");
    let actor = gateway_log_actor(&logging, &Response::new(axum::body::Body::empty()), trace);
    assert_eq!(actor.trace_id.as_str(), "bridge-trace-1");
}

#[test]
fn a_traceparent_names_the_logged_trace() {
    let logging = fixture_logging_runtime();
    let trace = caller_trace(
        headers::TRACEPARENT,
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
    );
    let actor = gateway_log_actor(&logging, &Response::new(axum::body::Body::empty()), trace);
    assert_eq!(actor.trace_id.as_str(), "4bf92f3577b34da6a3ce929d0e0e4736");
}

#[test]
fn an_untraced_request_logs_the_sentinel() {
    let logging = fixture_logging_runtime();
    assert!(HeaderExtractor::extract_caller_trace_id(&HeaderMap::new()).is_none());
    let actor = gateway_log_actor(&logging, &Response::new(axum::body::Body::empty()), None);
    assert_eq!(actor.trace_id, TraceId::system());
}
