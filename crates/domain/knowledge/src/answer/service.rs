//! A retrieval-grounded answer: search, assemble, ask core's AI service, cite.
//!
//! The question is searched inside the reader's scope; with no passage the
//! answer is [`KnowledgeAnswer::NotFound`] and no model is asked. Otherwise the
//! hits become numbered sources ([`super::context`]) and the prompt goes to an
//! [`AnswerWriter`], which the entry layer implements over core's AI service
//! so the request is routed, audited and governed there. A reply of
//! `NOT_FOUND` is the refusal; any other reply carries the sources it cites.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::UserId;

use super::context::{ContextSource, QUOTA_CHARS, blocks};
use super::prompt::{AnswerPrompt, cited, is_not_found, prompt};
use crate::ingest::embed::FailureCause;
use crate::search::scope::ReaderScope;
use crate::search::service::{Hit, KnowledgeSearchRequest, SearchError, Searcher};

pub const ANSWER_SOURCES: usize = 5;

/// What the model wrote, with the request it was audited under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrittenAnswer {
    pub text: String,
    pub request_id: Option<String>,
}

/// Why the model could not answer.
#[derive(Debug, Clone, thiserror::Error)]
pub enum AnswerFailure {
    #[error("no answer model is configured")]
    NotConfigured(#[source] FailureCause),
    #[error("the answer model is unavailable")]
    Unavailable(#[source] FailureCause),
    #[error("the answer model refused the request")]
    Refused(#[source] FailureCause),
}

/// Writes an answer from a prompt; held as `Arc<dyn AnswerWriter>` so tests
/// swap it, hence `#[async_trait]`.
#[async_trait]
pub trait AnswerWriter: Send + Sync {
    async fn write(&self, prompt: &AnswerPrompt) -> Result<WrittenAnswer, AnswerFailure>;
}

/// The answer model as each asker reaches it; held as `Arc<dyn AnswerWriters>`.
///
/// An answer is written as the user who asked, so the writer is chosen per
/// request; `None` is an instance with no answer model.
pub trait AnswerWriters: Send + Sync + std::fmt::Debug {
    fn writer_for(&self, asker: &UserId) -> Option<Arc<dyn AnswerWriter>>;
}

/// One answer model every asker shares, as tests and single-user hosts use.
#[derive(Clone)]
pub struct SharedAnswerWriter(pub Arc<dyn AnswerWriter>);

impl std::fmt::Debug for SharedAnswerWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedAnswerWriter").finish_non_exhaustive()
    }
}

impl AnswerWriters for SharedAnswerWriter {
    fn writer_for(&self, _asker: &UserId) -> Option<Arc<dyn AnswerWriter>> {
        Some(Arc::clone(&self.0))
    }
}

/// One source an answer cites, by its number in the prompt.
#[derive(Debug, Clone, PartialEq)]
pub struct Citation {
    pub number: usize,
    pub hit: Hit,
}

/// The outcome of a question.
#[derive(Debug, Clone, PartialEq)]
pub enum KnowledgeAnswer {
    Answered {
        text: String,
        citations: Vec<Citation>,
        request_id: Option<String>,
    },
    NotFound {
        searched: Vec<Hit>,
    },
}

/// Why answering failed.
#[derive(Debug, thiserror::Error)]
pub enum AnswerError {
    #[error(transparent)]
    Search(#[from] SearchError),
    #[error(transparent)]
    Model(#[from] AnswerFailure),
}

/// Answers questions over a searcher and an answer model.
#[derive(Clone)]
pub struct Answerer {
    searcher: Searcher,
    writer: Arc<dyn AnswerWriter>,
}

impl std::fmt::Debug for Answerer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Answerer")
            .field("searcher", &self.searcher)
            .finish_non_exhaustive()
    }
}

impl Answerer {
    pub fn new(searcher: Searcher, writer: Arc<dyn AnswerWriter>) -> Self {
        Self { searcher, writer }
    }

    pub async fn answer(
        &self,
        scope: &ReaderScope,
        request: &KnowledgeSearchRequest,
    ) -> Result<KnowledgeAnswer, AnswerError> {
        let asked = KnowledgeSearchRequest {
            limit: Some(request.limit.unwrap_or(ANSWER_SOURCES)),
            ..request.clone()
        };
        let hits = self.searcher.search(scope, &asked).await?.hits;
        if hits.is_empty() {
            return Ok(KnowledgeAnswer::NotFound { searched: hits });
        }
        let sources: Vec<ContextSource> = hits.iter().map(source_of).collect();
        let written = self
            .writer
            .write(&prompt(&request.query, &blocks(&sources)))
            .await?;
        if is_not_found(&written.text) {
            return Ok(KnowledgeAnswer::NotFound { searched: hits });
        }
        let citations = cited(&written.text, hits.len())
            .into_iter()
            .map(|number| Citation {
                number,
                hit: hits[number - 1].clone(),
            })
            .collect();
        Ok(KnowledgeAnswer::Answered {
            text: written.text,
            citations,
            request_id: written.request_id,
        })
    }
}

fn source_of(hit: &Hit) -> ContextSource {
    let passage = &hit.passage;
    let text: String = passage.content.chars().take(QUOTA_CHARS).collect();
    ContextSource {
        title: passage.title.clone(),
        path: passage.heading_path.clone(),
        lang: passage.lang.clone(),
        text,
    }
}
