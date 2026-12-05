//! Header-based credential extraction and injection.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::{HeaderMap, HeaderValue};
use std::error::Error;
use std::fmt;
use systemprompt_identifiers::{
    AgentName, ContextId, GatewayConversationId, ProviderRequestId, SessionId, TaskId, TraceId,
    UserId, headers,
};
use systemprompt_models::execution::context::RequestContext;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeaderInjectionError;

impl fmt::Display for HeaderInjectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Header value contains invalid characters")
    }
}

impl Error for HeaderInjectionError {}

#[derive(Debug, Clone, Copy)]
pub struct HeaderExtractor;

impl HeaderExtractor {
    pub fn extract_trace_id(headers: &HeaderMap) -> TraceId {
        Self::extract_caller_trace_id(headers).unwrap_or_else(TraceId::generate)
    }

    pub fn extract_caller_trace_id(headers: &HeaderMap) -> Option<TraceId> {
        Self::extract_header(headers, headers::TRACE_ID)
            .filter(|s| !s.is_empty())
            .map(TraceId::new)
            .or_else(|| {
                Self::extract_header(headers, headers::TRACEPARENT)
                    .and_then(|value| TraceId::from_traceparent(&value))
            })
    }

    pub fn extract_context_id(headers: &HeaderMap) -> Option<ContextId> {
        Self::extract_header(headers, headers::CONTEXT_ID)
            .filter(|s| !s.is_empty())
            .and_then(|s| {
                ContextId::try_new(s)
                    .map_err(|e| {
                        tracing::warn!(error = %e, "Invalid context_id header value, ignoring");
                        e
                    })
                    .ok()
            })
    }

    pub fn extract_gateway_conversation_id(headers: &HeaderMap) -> Option<GatewayConversationId> {
        Self::extract_header(headers, headers::GATEWAY_CONVERSATION_ID)
            .filter(|s| !s.is_empty())
            .and_then(|s| {
                GatewayConversationId::try_new(s)
                    .map_err(|e| {
                        tracing::warn!(error = %e, "Invalid gateway_conversation_id header value, ignoring");
                        e
                    })
                    .ok()
            })
    }

    pub fn extract_provider_request_id(headers: &HeaderMap) -> Option<ProviderRequestId> {
        Self::extract_header(headers, headers::PROVIDER_REQUEST_ID)
            .filter(|s| !s.is_empty())
            .and_then(|s| {
                ProviderRequestId::try_new(s)
                    .map_err(|e| {
                        tracing::warn!(error = %e, "Invalid provider_request_id header value, ignoring");
                        e
                    })
                    .ok()
            })
    }

    pub fn extract_task_id(headers: &HeaderMap) -> Option<TaskId> {
        Self::extract_header(headers, headers::TASK_ID).map(TaskId::new)
    }

    pub fn extract_agent_name(headers: &HeaderMap) -> AgentName {
        Self::extract_header(headers, headers::AGENT_NAME)
            .and_then(|s| {
                AgentName::try_new(s)
                    .map_err(|e| {
                        tracing::warn!(error = %e, "Invalid agent_name header value, using system");
                        e
                    })
                    .ok()
            })
            .unwrap_or_else(AgentName::system)
    }

    fn extract_header(headers: &HeaderMap, name: &str) -> Option<String> {
        headers
            .get(name)
            .and_then(|v| {
                v.to_str()
                    .map_err(|e| {
                        tracing::debug!(error = %e, header = %name, "Header contains non-ASCII characters");
                        e
                    })
                    .ok()
            })
            .map(str::to_owned)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct HeaderInjector;

impl HeaderInjector {
    pub fn inject_session_id(
        headers: &mut HeaderMap,
        session_id: &SessionId,
    ) -> Result<(), HeaderInjectionError> {
        Self::inject_header(headers, headers::SESSION_ID, session_id.as_str())
    }

    pub fn inject_user_id(
        headers: &mut HeaderMap,
        user_id: &UserId,
    ) -> Result<(), HeaderInjectionError> {
        Self::inject_header(headers, headers::USER_ID, user_id.as_str())
    }

    pub fn inject_trace_id(
        headers: &mut HeaderMap,
        trace_id: &TraceId,
    ) -> Result<(), HeaderInjectionError> {
        Self::inject_header(headers, headers::TRACE_ID, trace_id.as_str())
    }

    pub fn inject_context_id(
        headers: &mut HeaderMap,
        context_id: &ContextId,
    ) -> Result<(), HeaderInjectionError> {
        Self::inject_header(headers, headers::CONTEXT_ID, context_id.as_str())
    }

    pub fn inject_gateway_conversation_id(
        headers: &mut HeaderMap,
        id: &GatewayConversationId,
    ) -> Result<(), HeaderInjectionError> {
        Self::inject_header(headers, headers::GATEWAY_CONVERSATION_ID, id.as_str())
    }

    pub fn inject_provider_request_id(
        headers: &mut HeaderMap,
        id: &ProviderRequestId,
    ) -> Result<(), HeaderInjectionError> {
        Self::inject_header(headers, headers::PROVIDER_REQUEST_ID, id.as_str())
    }

    pub fn inject_task_id(
        headers: &mut HeaderMap,
        task_id: &TaskId,
    ) -> Result<(), HeaderInjectionError> {
        Self::inject_header(headers, headers::TASK_ID, task_id.as_str())
    }

    pub fn inject_agent_name(
        headers: &mut HeaderMap,
        agent_name: &AgentName,
    ) -> Result<(), HeaderInjectionError> {
        Self::inject_header(headers, headers::AGENT_NAME, agent_name.as_str())
    }

    pub fn inject_from_request_context(
        headers: &mut HeaderMap,
        ctx: &RequestContext,
    ) -> Result<(), HeaderInjectionError> {
        Self::inject_session_id(headers, &ctx.request.session_id)?;
        Self::inject_user_id(headers, &ctx.auth.actor.user_id)?;
        Self::inject_trace_id(headers, &ctx.execution.trace_id)?;
        Self::inject_context_id(headers, &ctx.execution.context_id)?;
        Self::inject_agent_name(headers, &ctx.execution.agent_name)?;
        Ok(())
    }

    fn inject_header(
        headers: &mut HeaderMap,
        name: &'static str,
        value: &str,
    ) -> Result<(), HeaderInjectionError> {
        HeaderValue::from_str(value).map_or(Err(HeaderInjectionError), |header_value| {
            headers.insert(name, header_value);
            Ok(())
        })
    }
}
