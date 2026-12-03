//! [`AiAnswerWriter`] and [`AiSummarizer`]: generation over the inference provider.
//!
//! An answer is written as the user who asked, so it is governed and audited
//! under them; a synopsis as the index job. Both go to the provider's default
//! model with a system and a user message. Answers do not stream: the domain
//! port returns the whole reply and the answer route answers one document.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use systemprompt_identifiers::{Actor, AgentName, ContextId, SessionId, TraceId, UserId};
use systemprompt_knowledge::answer::prompt::{ANSWER_MAX_TOKENS, AnswerPrompt};
use systemprompt_knowledge::answer::service::{AnswerFailure, AnswerWriter, WrittenAnswer};
use systemprompt_knowledge::answer::synopsis::{SYNOPSIS_MAX_TOKENS, Summarizer, SynopsisPrompt};
use systemprompt_knowledge::ingest::job::JOB_NAME;
use systemprompt_models::ai::{AiMessage, AiRequest, DynAiProvider};
use systemprompt_models::execution::context::RequestContext;

use super::classify::answer_failure;

pub const KNOWLEDGE_AGENT: &str = "knowledge";

/// Grounded answers written as one user.
#[derive(Clone)]
pub struct AiAnswerWriter {
    ai: DynAiProvider,
    asker: UserId,
}

impl std::fmt::Debug for AiAnswerWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiAnswerWriter")
            .field("asker", &self.asker)
            .finish_non_exhaustive()
    }
}

impl AiAnswerWriter {
    pub const fn new(ai: DynAiProvider, asker: UserId) -> Self {
        Self { ai, asker }
    }
}

#[async_trait]
impl AnswerWriter for AiAnswerWriter {
    async fn write(&self, prompt: &AnswerPrompt) -> Result<WrittenAnswer, AnswerFailure> {
        let actor = Actor::user(self.asker.clone());
        let request = request(
            &self.ai,
            &prompt.system,
            &prompt.user,
            ANSWER_MAX_TOKENS,
            actor,
        );
        let response = self.ai.generate(&request).await.map_err(answer_failure)?;
        Ok(WrittenAnswer {
            text: response.content,
            request_id: Some(response.request_id.to_string()),
        })
    }
}

/// Synopses written as the index job, on behalf of the job's owner.
#[derive(Clone)]
pub struct AiSummarizer {
    ai: DynAiProvider,
    owner: UserId,
}

impl std::fmt::Debug for AiSummarizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiSummarizer")
            .field("owner", &self.owner)
            .finish_non_exhaustive()
    }
}

impl AiSummarizer {
    pub const fn new(ai: DynAiProvider, owner: UserId) -> Self {
        Self { ai, owner }
    }
}

#[async_trait]
impl Summarizer for AiSummarizer {
    async fn summarize(&self, prompt: &SynopsisPrompt) -> Result<String, AnswerFailure> {
        let actor = Actor::job(self.owner.clone(), JOB_NAME);
        let request = request(
            &self.ai,
            &prompt.system,
            &prompt.user,
            SYNOPSIS_MAX_TOKENS,
            actor,
        );
        let response = self.ai.generate(&request).await.map_err(answer_failure)?;
        Ok(response.content)
    }
}

fn request(
    ai: &DynAiProvider,
    system: &str,
    user: &str,
    max_tokens: u32,
    actor: Actor,
) -> AiRequest {
    let context = RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::new(KNOWLEDGE_AGENT),
        actor,
    );
    AiRequest::builder(
        vec![AiMessage::system(system), AiMessage::user(user)],
        ai.default_provider(),
        ai.default_model(),
        max_tokens,
        context,
    )
    .build()
}
