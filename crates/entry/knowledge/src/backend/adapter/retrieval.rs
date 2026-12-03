//! Search and answers inside what the caller may read.
//!
//! The reader's scope is the live documents the access closure gives them,
//! narrowed to the spaces asked for, so nothing outside it is ever ranked.
//! The property filter is parsed against the properties the spaces in scope
//! declare. A question with no answer model configured is refused as
//! answers being unavailable.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;

use systemprompt_identifiers::KnowledgeSpaceId;
use systemprompt_knowledge::access::KnowledgeCaller;
use systemprompt_knowledge::answer::service::{Answerer, KnowledgeAnswer as Answered};
use systemprompt_knowledge::ingest::chunker::HEADING_SEPARATOR;
use systemprompt_knowledge::search::filter::PropertyFilter;
use systemprompt_knowledge::search::scope::ReaderScope;
use systemprompt_knowledge::search::service::{
    Hit, KnowledgeSearchRequest, SearchMode, TextOnlyReason,
};
use systemprompt_knowledge::search::store::KnowledgeSearchFilters;
use systemprompt_models::knowledge::PropertyError;
use systemprompt_models::knowledge::exchange::{
    KnowledgeAnswer, KnowledgeCitation, KnowledgeHighlight, KnowledgeQuestion, KnowledgeSearchHit,
    KnowledgeSearchMode, KnowledgeSearchQuery, KnowledgeSearchResults, KnowledgeSnippet,
    KnowledgeTextOnly,
};

use super::KnowledgeStoreBackend;
use crate::backend::{KnowledgeFailure, KnowledgeResult};

/// Why a question could not be put to a model.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("no answer model is configured for the knowledge base")]
pub struct NoAnswerModel;

impl KnowledgeStoreBackend {
    pub(super) async fn run_search(
        &self,
        caller: &KnowledgeCaller,
        query: &KnowledgeSearchQuery,
    ) -> KnowledgeResult<KnowledgeSearchResults> {
        let request = self
            .request(caller, &query.query, &query.spaces, query)
            .await?;
        let (scope, request) = request;
        let outcome = self.searcher.search(&scope, &request).await?;
        Ok(KnowledgeSearchResults {
            hits: outcome.hits.iter().map(wire_hit).collect(),
            mode: wire_mode(outcome.mode),
        })
    }

    pub(super) async fn run_answer(
        &self,
        caller: &KnowledgeCaller,
        question: &KnowledgeQuestion,
    ) -> KnowledgeResult<KnowledgeAnswer> {
        let Some(writer) = self
            .answers
            .as_ref()
            .and_then(|answers| answers.writer_for(&caller.user))
        else {
            return Err(KnowledgeFailure::AnswerUnavailable(Box::new(NoAnswerModel)));
        };
        let answerer = Answerer::new(self.searcher.clone(), writer);
        let asked = KnowledgeSearchQuery {
            query: question.question.clone(),
            spaces: question.spaces.clone(),
            lang: question.lang.clone(),
            properties: std::collections::BTreeMap::new(),
            limit: question.max_sources,
        };
        let (scope, request) = self
            .request(caller, &asked.query, &asked.spaces, &asked)
            .await?;
        Ok(match answerer.answer(&scope, &request).await? {
            Answered::Answered {
                text,
                citations,
                request_id,
            } => KnowledgeAnswer::Answered {
                text,
                citations: citations
                    .iter()
                    .map(|citation| KnowledgeCitation {
                        number: u32::try_from(citation.number).unwrap_or(u32::MAX),
                        hit: wire_hit(&citation.hit),
                    })
                    .collect(),
                request_id,
            },
            Answered::NotFound { searched } => KnowledgeAnswer::NotFound {
                searched: searched.iter().map(wire_hit).collect(),
            },
        })
    }

    async fn request(
        &self,
        caller: &KnowledgeCaller,
        text: &str,
        spaces: &[KnowledgeSpaceId],
        query: &KnowledgeSearchQuery,
    ) -> KnowledgeResult<(ReaderScope, KnowledgeSearchRequest)> {
        let readable = self.repo.list_readable(caller).await?;
        let kept: Vec<_> = readable
            .into_iter()
            .filter(|found| spaces.is_empty() || spaces.contains(&found.space))
            .collect();
        let in_scope: BTreeSet<&KnowledgeSpaceId> = kept.iter().map(|found| &found.space).collect();
        let mut declared = BTreeSet::new();
        for space in self.repo.list_spaces().await? {
            if in_scope.contains(&space.id) {
                declared.extend(
                    space
                        .properties
                        .definitions()
                        .iter()
                        .map(|d| d.name.clone()),
                );
            }
        }
        let properties = PropertyFilter::parse(&query.properties, &declared)
            .map_err(|undeclared| PropertyError::Unknown(undeclared.name))?;
        let scope = ReaderScope {
            spaces: BTreeSet::new(),
            documents: kept.into_iter().map(|found| found.document).collect(),
        };
        let request = KnowledgeSearchRequest {
            query: text.to_owned(),
            filters: KnowledgeSearchFilters {
                properties,
                ..KnowledgeSearchFilters::default()
            },
            prefer_lang: query.lang.clone(),
            limit: query.limit.map(|limit| limit as usize),
        };
        Ok((scope, request))
    }
}

fn wire_hit(hit: &Hit) -> KnowledgeSearchHit {
    let passage = &hit.passage;
    KnowledgeSearchHit {
        document: passage.document.clone(),
        space: passage.space.clone(),
        lang: passage.lang.clone(),
        title: passage.title.clone(),
        heading_path: passage
            .heading_path
            .split(HEADING_SEPARATOR)
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect(),
        score: hit.score,
        snippet: KnowledgeSnippet {
            text: hit.snippet.text.clone(),
            highlights: hit
                .snippet
                .highlights
                .iter()
                .map(|mark| KnowledgeHighlight {
                    start: mark.start,
                    len: mark.len,
                })
                .collect(),
            cut_before: hit.snippet.cut_before,
            cut_after: hit.snippet.cut_after,
        },
    }
}

fn wire_mode(mode: SearchMode) -> KnowledgeSearchMode {
    match mode {
        SearchMode::Hybrid => KnowledgeSearchMode::Hybrid,
        SearchMode::TextOnly { why } => KnowledgeSearchMode::TextOnly {
            why: match why {
                TextOnlyReason::NoEmbedder => KnowledgeTextOnly::NoEmbedder,
                TextOnlyReason::VectorsUnavailable => KnowledgeTextOnly::VectorsUnavailable,
                TextOnlyReason::EmbeddingFailed(detail) => {
                    KnowledgeTextOnly::EmbeddingFailed(detail)
                },
            },
        },
    }
}
