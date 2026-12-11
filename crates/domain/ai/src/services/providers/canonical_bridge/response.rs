//! Maps a [`CanonicalResponse`] from the shared codec onto the agent's
//! provider-neutral response types ([`AiResponse`], [`SearchGroundedResponse`],
//! [`CodeExecutionResponse`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Instant;

use systemprompt_wire::canonical::{CanonicalContent, CanonicalResponse, GroundedSource};

use crate::models::ai::{AiResponse, SearchGroundedResponse, WebSource};
use crate::models::tools::ToolCall;
use systemprompt_identifiers::{AiRequestId, AiToolCallId};

#[derive(Debug, Clone)]
pub struct CodeExecutionResponse {
    pub generated_code: String,
    pub execution_output: String,
    pub success: bool,
    pub error: Option<String>,
    pub latency_ms: u64,
}

const GEMINI_CODE_OUTCOME_OK: &str = "OUTCOME_OK";

#[must_use]
pub fn text_content(response: &CanonicalResponse) -> String {
    let mut out = String::new();
    for part in &response.content {
        if let CanonicalContent::Text { text: t, .. } = part {
            out.push_str(t);
        }
    }
    out
}

#[must_use]
pub fn tool_calls(response: &CanonicalResponse) -> Vec<ToolCall> {
    response
        .content
        .iter()
        .filter_map(|part| match part {
            CanonicalContent::ToolUse {
                id, name, input, ..
            } => Some(ToolCall {
                ai_tool_call_id: AiToolCallId::new(id.clone()),
                name: name.clone(),
                arguments: input.clone(),
            }),
            _ => None,
        })
        .collect()
}

#[must_use]
pub fn to_ai_response(
    provider: &str,
    model: &str,
    request_id: AiRequestId,
    start: Instant,
    response: &CanonicalResponse,
) -> AiResponse {
    let mut normalised = response.usage;
    normalised.normalise_reasoning(provider);
    let usage = &normalised;
    let cache_read = (usage.cache_read_tokens > 0).then_some(usage.cache_read_tokens);
    let cache_creation = (usage.cache_creation_tokens > 0).then_some(usage.cache_creation_tokens);
    AiResponse {
        request_id,
        content: text_content(response),
        provider: provider.to_owned(),
        model: model.to_owned(),
        finish_reason: response.raw_finish_reason.clone(),
        tokens_used: Some(usage.billable_total()),
        input_tokens: Some(usage.input_tokens),
        output_tokens: Some(usage.output_tokens),
        cache_hit: usage.cache_read_tokens > 0,
        cache_read_tokens: cache_read,
        cache_creation_tokens: cache_creation,
        reasoning_tokens: (usage.reasoning_tokens > 0).then_some(usage.reasoning_tokens),
        is_streaming: false,
        latency_ms: start.elapsed().as_millis() as u64,
        tool_calls: tool_calls(response),
        tool_results: Vec::new(),
    }
}

#[must_use]
pub fn to_search_grounded(start: Instant, response: &CanonicalResponse) -> SearchGroundedResponse {
    let grounding = response.grounding.clone().unwrap_or_default();
    let sources = distinct_sources(&grounding.sources);
    let confidence_scores = sources.iter().map(|s| s.relevance).collect();
    SearchGroundedResponse {
        content: with_source_list(text_content(response), &sources),
        sources,
        confidence_scores,
        web_search_queries: grounding.queries,
        url_context_metadata: None,
        tokens_used: Some(response.usage.billable_total()),
        latency_ms: start.elapsed().as_millis() as u64,
        finish_reason: response.raw_finish_reason.clone(),
        safety_ratings: None,
    }
}

fn distinct_sources(found: &[GroundedSource]) -> Vec<WebSource> {
    let mut sources: Vec<WebSource> = Vec::new();
    for source in found {
        if let Some(seen) = sources.iter_mut().find(|seen| seen.uri == source.uri) {
            if seen.extract.is_none() {
                seen.extract.clone_from(&source.snippet);
            }
            if seen.title.is_empty()
                && let Some(title) = &source.title
            {
                seen.title.clone_from(title);
            }
            continue;
        }
        sources.push(WebSource {
            title: source.title.clone().unwrap_or_default(),
            uri: source.uri.clone(),
            relevance: source.relevance.unwrap_or(0.0),
            extract: source.snippet.clone(),
        });
    }
    sources
}

fn with_source_list(answer: String, sources: &[WebSource]) -> String {
    if sources.is_empty() {
        return answer;
    }
    let listed: Vec<String> = sources
        .iter()
        .enumerate()
        .map(|(at, source)| {
            let named = if source.title.is_empty() {
                format!("{}. {}", at + 1, source.uri)
            } else {
                format!("{}. {} ({})", at + 1, source.title, source.uri)
            };
            match source.extract.as_deref().map(str::trim) {
                Some(extract) if !extract.is_empty() => format!("{named}\n   {extract}"),
                _ => named,
            }
        })
        .collect();
    let list = listed.join("\n");
    let answer = answer.trim_end();
    if answer.is_empty() {
        format!("Sources:\n{list}")
    } else {
        format!("{answer}\n\nSources:\n{list}")
    }
}

#[must_use]
pub fn to_code_execution(start: Instant, response: &CanonicalResponse) -> CodeExecutionResponse {
    let output = response.code_execution.clone().unwrap_or_default();
    let success = output.outcome.as_deref() == Some(GEMINI_CODE_OUTCOME_OK);
    let error = (!success)
        .then(|| output.outcome.clone())
        .flatten()
        .map(|o| format!("Code execution failed: {o}"));
    CodeExecutionResponse {
        generated_code: output.code,
        execution_output: output.result.unwrap_or_default(),
        success,
        error,
        latency_ms: start.elapsed().as_millis() as u64,
    }
}
