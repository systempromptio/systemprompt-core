//! Unit tests for the systemprompt-gateway crate: protocol adapters, outbound
//! dispatch and retry, failover, pricing, safety, stream tap, audit journal,
//! and the gateway-policy spec, loader, ingestion and extension contracts.

#[cfg(test)]
mod abandon_guard;
#[cfg(test)]
mod admission_shed;
#[cfg(test)]
mod audit_metrics;
#[cfg(test)]
mod audit_payload;
#[cfg(test)]
mod audit_phases;
#[cfg(test)]
mod bridge_views;
#[cfg(test)]
mod bulkhead_stream_hold;
#[cfg(test)]
mod canonical_inbound;
#[cfg(test)]
mod canonical_request;
#[cfg(test)]
mod canonical_response;
#[cfg(test)]
mod canonical_tool_result;
#[cfg(test)]
mod chain_plan;
#[cfg(test)]
mod credentials_resolve;
#[cfg(test)]
mod engines_injected;
#[cfg(test)]
mod failover;
#[cfg(test)]
mod gateway_access_log_trace;
#[cfg(test)]
mod gateway_slots;
#[cfg(test)]
mod google_credentials;
#[cfg(test)]
mod image_fetch;
#[cfg(test)]
mod inbound_anthropic;
#[cfg(test)]
mod inbound_anthropic_deep;
#[cfg(test)]
mod inbound_anthropic_render;
#[cfg(test)]
mod inbound_openai;
#[cfg(test)]
mod inbound_openai_chat;
#[cfg(test)]
mod inbound_openai_deep;
#[cfg(test)]
mod inbound_openai_render;
#[cfg(test)]
mod inbound_stream_abort;
#[cfg(test)]
mod inbound_stream_usage;
#[cfg(test)]
mod inbound_tool_choice;
#[cfg(test)]
mod inbound_trait_defaults;
#[cfg(test)]
mod inspect_equals_send;
#[cfg(test)]
mod journal_open;
#[cfg(test)]
mod journal_recovery_admission;
#[cfg(test)]
mod journal_upgrade;
#[cfg(test)]
mod openai_chat_reasoning;
#[cfg(test)]
mod openai_passthrough;
#[cfg(test)]
mod outbound;
#[cfg(test)]
mod outbound_bounds;
#[cfg(test)]
mod outbound_caller;
#[cfg(test)]
mod outbound_deep;
#[cfg(test)]
mod outbound_passthrough;
#[cfg(test)]
mod outbound_passthrough_terminal;
#[cfg(test)]
mod outbound_refused_betas;
#[cfg(test)]
mod outbound_refused_fields;
#[cfg(test)]
mod outbound_retry;
#[cfg(test)]
mod outbound_unparsable;
#[cfg(test)]
mod outbound_vertex;
#[cfg(test)]
mod page_fetch;
#[cfg(test)]
mod parse;
#[cfg(test)]
mod policies;
#[cfg(test)]
mod pricing;
#[cfg(test)]
mod pricing_cache_table;
#[cfg(test)]
mod pricing_selected;
#[cfg(test)]
mod pricing_tiers;
#[cfg(test)]
mod prompt_cache_control;
#[cfg(test)]
mod prompt_recovery;
#[cfg(test)]
mod prompt_recovery_transport;
#[cfg(test)]
mod quota_afford;
#[cfg(test)]
mod quota_calendar;
#[cfg(test)]
mod quota_estimate;
#[cfg(test)]
mod quota_subject_kind;
#[cfg(test)]
mod recall_encoding;
#[cfg(test)]
mod recall_principal;
#[cfg(test)]
mod registry;
#[cfg(test)]
mod route_match_descriptor;
#[cfg(test)]
mod route_requirements;
#[cfg(test)]
mod safety;
#[cfg(test)]
mod safety_fail_mode;
#[cfg(test)]
mod safety_redaction;
#[cfg(test)]
mod signature_cache;
#[cfg(test)]
mod stream_tap;
#[cfg(test)]
mod stream_tap_accumulator;
#[cfg(test)]
mod stream_tap_retained;
#[cfg(test)]
mod support;
#[cfg(test)]
mod tool_validity;
#[cfg(test)]
mod turns_new_turn;
#[cfg(test)]
mod upstream_error;

#[cfg(test)]
pub(crate) fn offline_rate_windows() -> systemprompt_governance::policy::RateWindowRepository {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .idle_timeout(None)
        .max_lifetime(None)
        .connect_lazy("postgres://offline:offline@127.0.0.1:1/offline")
        .unwrap();
    systemprompt_governance::policy::RateWindowRepository::new(pool)
}
#[cfg(test)]
mod session_capture;
