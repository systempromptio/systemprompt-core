//! Writing the synopses chunks wait for before they are embedded.
//!
//! Only chunks the context strategy situates by synopsis are asked for one
//! (under `auto`, the chunks with no heading; under `llm` and `heading_llm`,
//! every chunk), [`SYNOPSIS_BATCH`] a run and [`SYNOPSIS_CONCURRENCY`]
//! requests at a time, each given its variant's language and whole body. A
//! transient failure is retried twice after one and two seconds; a refusal
//! marks the chunk, which is then embedded with the context it has; a model
//! that is down leaves it queued, and embedding waits for it; a run with no
//! chat model, or none for its owner, embeds everything without synopsis. This
//! is dynbrain's `ingest/synopsis.rs`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use futures::{StreamExt, stream};
use systemprompt_identifiers::UserId;

use super::indexer::{IndexReport, Indexer};
use super::store::{IndexStoreError, SynopsisTask, SynopsisWait, SynopsisWrite};
use crate::answer::service::AnswerFailure;
use crate::answer::synopsis::{ContextStrategy, Summarizer, clean_synopsis, synopsis_prompt};
use crate::assets::markdown::index_text;

pub const SYNOPSIS_BATCH: i64 = 20;
pub const SYNOPSIS_CONCURRENCY: usize = 8;
pub const SYNOPSIS_RETRIES: u32 = 2;
pub const SYNOPSIS_BACKOFF: Duration = Duration::from_secs(1);

enum Written {
    Text(String),
    Refused,
    NoModel,
    Waiting,
}

impl Indexer {
    pub(super) async fn write_synopses(
        &self,
        owner: Option<&UserId>,
        report: &mut IndexReport,
    ) -> Result<SynopsisWait, IndexStoreError> {
        let strategy = self.strategy;
        let every = strategy.wants_every_synopsis();
        if !every && strategy != ContextStrategy::Auto {
            return Ok(SynopsisWait::Nothing);
        }
        let Some(summarizer) = owner
            .zip(self.summarizers.as_ref())
            .and_then(|(owner, models)| models.summarizer_for(owner))
        else {
            return Ok(SynopsisWait::Nothing);
        };
        let tasks = self.store.synopsis_tasks(SYNOPSIS_BATCH, every).await?;
        let answers: Vec<(SynopsisTask, Written)> = stream::iter(tasks)
            .map(|task| {
                let summarizer = summarizer.as_ref();
                async move {
                    let written = summarize(summarizer, &task).await;
                    (task, written)
                }
            })
            .buffered(SYNOPSIS_CONCURRENCY)
            .collect()
            .await;
        let mut writes = Vec::new();
        let mut refused = Vec::new();
        let mut chat_available = true;
        for (task, written) in answers {
            match written {
                Written::Text(text) => writes.push(SynopsisWrite {
                    id: task.id,
                    text,
                    content_hash: task.content_hash,
                }),
                Written::Refused => refused.push(task.id),
                Written::NoModel => chat_available = false,
                Written::Waiting => report.synopses_waiting += 1,
            }
        }
        if !writes.is_empty() {
            let stored = self.store.store_synopses(&writes).await?;
            report.synopses += usize::try_from(stored).unwrap_or(usize::MAX);
        }
        if !refused.is_empty() {
            self.store.mark_synopsis_errors(&refused).await?;
            report.synopsis_errors += refused.len();
        }
        Ok(match (chat_available, every) {
            (false, _) => SynopsisWait::Nothing,
            (true, true) => SynopsisWait::Every,
            (true, false) => SynopsisWait::Headingless,
        })
    }
}

async fn summarize(summarizer: &dyn Summarizer, task: &SynopsisTask) -> Written {
    let prompt = synopsis_prompt(&task.lang, &index_text(&task.body), &task.content);
    let mut backoff = SYNOPSIS_BACKOFF;
    let mut attempt = 0;
    loop {
        match summarizer.summarize(&prompt).await {
            Ok(text) => {
                let clean = clean_synopsis(&text);
                return if clean.is_empty() {
                    Written::Refused
                } else {
                    Written::Text(clean)
                };
            },
            Err(AnswerFailure::Unavailable(cause)) if attempt < SYNOPSIS_RETRIES => {
                tracing::debug!(%cause, attempt, "knowledge: a synopsis is retried");
                attempt += 1;
                tokio::time::sleep(backoff).await;
                backoff *= 2;
            },
            Err(AnswerFailure::Unavailable(cause)) => {
                tracing::warn!(%cause, "knowledge: a synopsis is waiting for the model");
                return Written::Waiting;
            },
            Err(AnswerFailure::Refused(cause)) => {
                tracing::warn!(chunk = %task.id, %cause, "knowledge: a synopsis was refused");
                return Written::Refused;
            },
            Err(AnswerFailure::NotConfigured(cause)) => {
                tracing::warn!(%cause, "knowledge: no chat model; chunks are embedded without synopsis");
                return Written::NoModel;
            },
        }
    }
}
