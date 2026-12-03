//! How a failed AI call reads to the knowledge base: about the provider or
//! about the text.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_ai::error::{AiError, ProviderError};
use systemprompt_knowledge::answer::service::AnswerFailure;
use systemprompt_knowledge::ingest::embed::EmbedFailure;
use systemprompt_models::errors::AiInferenceError;

pub fn embed_failure(error: AiError) -> EmbedFailure {
    match &error {
        AiError::Provider(ProviderError::HttpStatus { status: 429, .. }) => {
            EmbedFailure::RateLimited
        },
        AiError::Provider(ProviderError::HttpStatus {
            status: 401 | 403, ..
        })
        | AiError::Routing(_) => EmbedFailure::NotConfigured(Arc::new(error)),
        AiError::Provider(
            ProviderError::HttpStatus {
                status: 500..=599, ..
            }
            | ProviderError::Timeout { .. }
            | ProviderError::CircuitOpen { .. }
            | ProviderError::DependencyUnavailable { .. }
            | ProviderError::Http(_),
        ) => EmbedFailure::Unavailable(Arc::new(error)),
        _ => EmbedFailure::Rejected(Arc::new(error)),
    }
}

pub fn answer_failure(error: AiInferenceError) -> AnswerFailure {
    match &error {
        AiInferenceError::NoProviderForModel { .. }
        | AiInferenceError::AuthenticationFailed { .. }
        | AiInferenceError::Configuration(_) => AnswerFailure::NotConfigured(Arc::new(error)),
        AiInferenceError::RateLimited { .. }
        | AiInferenceError::Unavailable { .. }
        | AiInferenceError::Storage(_)
        | AiInferenceError::Internal(_) => AnswerFailure::Unavailable(Arc::new(error)),
        _ => AnswerFailure::Refused(Arc::new(error)),
    }
}
