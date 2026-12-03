//! The indexer's synopses: written as the run's owner, waited for, refused and
//! missing.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use systemprompt_identifiers::{ContentHash, KnowledgeChunkId, UserId};
use systemprompt_knowledge::answer::service::AnswerFailure;
use systemprompt_knowledge::answer::synopsis::{
    ContextStrategy, Summarizer, Summarizers, SynopsisPrompt,
};
use systemprompt_knowledge::ingest::bisect::{Spend, Vectored};
use systemprompt_knowledge::ingest::embed::{DIMENSIONS, EmbedFailure, Embedder, Embedding};
use systemprompt_knowledge::ingest::indexer::Indexer;
use systemprompt_knowledge::ingest::reindex::{ReindexPlan, StoredChunk};
use systemprompt_knowledge::ingest::store::{
    EmbedTask, IndexSource, IndexStore, IndexStoreError, KnowledgeVariantKey, SynopsisTask,
    SynopsisWait, SynopsisWrite, VectorSupport,
};

fn chunk(n: u32) -> KnowledgeChunkId {
    KnowledgeChunkId::new(format!("00000000-0000-4000-8000-{n:012}"))
}

fn hash(n: u32) -> ContentHash {
    ContentHash::new(format!("{n:064}"))
}

#[derive(Default)]
struct Chunks {
    tasks: Vec<SynopsisTask>,
    pending: Vec<EmbedTask>,
    written: Mutex<Vec<SynopsisWrite>>,
    refused: Mutex<Vec<KnowledgeChunkId>>,
    waits: Mutex<Vec<SynopsisWait>>,
    embedded: Mutex<Vec<KnowledgeChunkId>>,
}

#[async_trait]
impl IndexStore for Chunks {
    async fn vector_support(&self) -> Result<VectorSupport, IndexStoreError> {
        Ok(VectorSupport::Available)
    }
    async fn claim_queued(&self, _: i64) -> Result<Vec<KnowledgeVariantKey>, IndexStoreError> {
        Ok(Vec::new())
    }
    async fn source(
        &self,
        _: &KnowledgeVariantKey,
    ) -> Result<Option<IndexSource>, IndexStoreError> {
        Ok(None)
    }
    async fn stored_chunks(
        &self,
        _: &KnowledgeVariantKey,
    ) -> Result<Vec<StoredChunk>, IndexStoreError> {
        Ok(Vec::new())
    }
    async fn apply(
        &self,
        _: &KnowledgeVariantKey,
        _: &ContentHash,
        _: &ReindexPlan,
    ) -> Result<(), IndexStoreError> {
        Ok(())
    }
    async fn purge(&self, _: &KnowledgeVariantKey) -> Result<(), IndexStoreError> {
        Ok(())
    }
    async fn settle(&self, _: &KnowledgeVariantKey) -> Result<(), IndexStoreError> {
        Ok(())
    }
    async fn unembedded(&self, _: &str, _: i64) -> Result<Vec<EmbedTask>, IndexStoreError> {
        Ok(Vec::new())
    }
    async fn unembedded_after(
        &self,
        _: &str,
        _: i64,
        wait: SynopsisWait,
    ) -> Result<Vec<EmbedTask>, IndexStoreError> {
        let mut waits = self.waits.lock().expect("waits");
        let first = waits.is_empty();
        waits.push(wait);
        Ok(if first {
            self.pending.clone()
        } else {
            Vec::new()
        })
    }
    async fn store_vectors(&self, _: &str, vectors: &[Vectored]) -> Result<(), IndexStoreError> {
        self.embedded
            .lock()
            .expect("embedded")
            .extend(vectors.iter().map(|vector| vector.id.clone()));
        Ok(())
    }
    async fn mark_rejected(&self, _: &[KnowledgeChunkId]) -> Result<(), IndexStoreError> {
        Ok(())
    }
    async fn record_spends(&self, _: &str, _: &[Spend]) -> Result<(), IndexStoreError> {
        Ok(())
    }
    async fn synopsis_tasks(&self, _: i64, _: bool) -> Result<Vec<SynopsisTask>, IndexStoreError> {
        Ok(self.tasks.clone())
    }
    async fn store_synopses(&self, writes: &[SynopsisWrite]) -> Result<u64, IndexStoreError> {
        self.written
            .lock()
            .expect("written")
            .extend_from_slice(writes);
        Ok(u64::try_from(writes.len()).expect("small"))
    }
    async fn mark_synopsis_errors(
        &self,
        chunks: &[KnowledgeChunkId],
    ) -> Result<(), IndexStoreError> {
        self.refused
            .lock()
            .expect("refused")
            .extend_from_slice(chunks);
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Answer {
    Text,
    Refuse,
    Missing,
}

struct Model {
    answer: Answer,
    prompts: Mutex<Vec<SynopsisPrompt>>,
}

#[async_trait]
impl Summarizer for Model {
    async fn summarize(&self, prompt: &SynopsisPrompt) -> Result<String, AnswerFailure> {
        self.prompts.lock().expect("prompts").push(prompt.clone());
        let cause = || -> Arc<dyn std::error::Error + Send + Sync> {
            Arc::new(std::io::Error::other("model"))
        };
        match self.answer {
            Answer::Text => Ok("  \"Retention of invoices in Spain\"  ".to_owned()),
            Answer::Refuse => Err(AnswerFailure::Refused(cause())),
            Answer::Missing => Err(AnswerFailure::NotConfigured(cause())),
        }
    }
}

struct Owners {
    model: Arc<Model>,
    owner: UserId,
}

impl Summarizers for Owners {
    fn summarizer_for(&self, owner: &UserId) -> Option<Arc<dyn Summarizer>> {
        let model: Arc<dyn Summarizer> = Arc::<Model>::clone(&self.model);
        (owner == &self.owner).then_some(model)
    }
}

#[derive(Default)]
struct Texts(Mutex<Vec<String>>);

#[async_trait]
impl Embedder for Texts {
    fn fingerprint(&self) -> String {
        format!("test:model:{DIMENSIONS}")
    }
    async fn embed(&self, texts: &[String]) -> Result<Embedding, EmbedFailure> {
        self.0.lock().expect("texts").extend_from_slice(texts);
        Ok(Embedding {
            vectors: texts.iter().map(|_| vec![0.1; DIMENSIONS]).collect(),
            input_tokens: 1,
            cost_microdollars: 1,
        })
    }
}

fn store() -> Chunks {
    Chunks {
        tasks: vec![SynopsisTask {
            id: chunk(1),
            lang: "es".to_owned(),
            content: "Las facturas se guardan seis años.".to_owned(),
            content_hash: hash(1),
            body: "# Facturas\n\nLas facturas se guardan seis años.".to_owned(),
        }],
        pending: vec![EmbedTask {
            id: chunk(1),
            title: "Facturas".to_owned(),
            description: "Retención".to_owned(),
            heading_path: String::new(),
            synopsis: Some("Retention of invoices in Spain".to_owned()),
            content: "Las facturas se guardan seis años.".to_owned(),
            content_hash: hash(1),
        }],
        ..Chunks::default()
    }
}

fn indexer(
    store: &Arc<Chunks>,
    answer: Answer,
    owner: &UserId,
) -> (Indexer, Arc<Model>, Arc<Texts>) {
    let model = Arc::new(Model {
        answer,
        prompts: Mutex::new(Vec::new()),
    });
    let texts = Arc::new(Texts::default());
    let owners = Arc::new(Owners {
        model: Arc::clone(&model),
        owner: owner.clone(),
    });
    let indexer = Indexer::new(
        Arc::<Chunks>::clone(store),
        Some(Arc::<Texts>::clone(&texts)),
    )
    .with_synopses(owners, ContextStrategy::Auto);
    (indexer, model, texts)
}

#[tokio::test]
async fn a_run_as_its_owner_writes_the_synopsis_in_the_variant_language_and_embeds_with_it() {
    let store = Arc::new(store());
    let owner = UserId::new("index-owner");
    let (indexer, model, texts) = indexer(&store, Answer::Text, &owner);
    let report = indexer.run_as(&owner).await.expect("the run");
    assert_eq!(report.synopses, 1);
    let written = store.written.lock().expect("written").clone();
    assert_eq!(written[0].text, "Retention of invoices in Spain");
    assert_eq!(written[0].content_hash, hash(1));
    let prompt = model.prompts.lock().expect("prompts")[0].clone();
    assert!(prompt.system.contains("Spanish (es)"));
    assert!(
        prompt
            .user
            .contains("<excerpt>\nLas facturas se guardan seis años.")
    );
    assert_eq!(
        *store.waits.lock().expect("waits"),
        vec![SynopsisWait::Headingless, SynopsisWait::Headingless]
    );
    let embedded = texts.0.lock().expect("texts")[0].clone();
    assert_eq!(
        embedded,
        "Facturas\nRetención\nRetention of invoices in Spain\nLas facturas se guardan seis años."
    );
    assert_eq!(*store.embedded.lock().expect("embedded"), vec![chunk(1)]);
}

#[tokio::test]
async fn a_refused_synopsis_marks_the_chunk_and_a_run_without_an_owner_writes_none() {
    let store = Arc::new(store());
    let owner = UserId::new("index-owner");
    let (indexer, model, _) = indexer(&store, Answer::Refuse, &owner);
    let report = indexer.run_as(&owner).await.expect("the run");
    assert_eq!((report.synopses, report.synopsis_errors), (0, 1));
    assert_eq!(*store.refused.lock().expect("refused"), vec![chunk(1)]);
    let calls = model.prompts.lock().expect("prompts").len();
    let report = indexer.run().await.expect("the run");
    assert_eq!(report.synopses, 0);
    assert_eq!(model.prompts.lock().expect("prompts").len(), calls);
}

#[tokio::test]
async fn with_no_chat_model_nothing_waits_for_a_synopsis() {
    let store = Arc::new(store());
    let owner = UserId::new("index-owner");
    let (indexer, _, _) = indexer(&store, Answer::Missing, &owner);
    let report = indexer.run_as(&owner).await.expect("the run");
    assert_eq!((report.synopses, report.synopsis_errors), (0, 0));
    assert_eq!(store.waits.lock().expect("waits")[0], SynopsisWait::Nothing);
    assert!(report.summary().contains("synopses 0"));
}

#[tokio::test]
async fn another_owner_gets_no_model_and_the_heading_strategy_asks_for_nothing() {
    let store = Arc::new(store());
    let (indexer, model, _) = indexer(&store, Answer::Text, &UserId::new("index-owner"));
    indexer
        .run_as(&UserId::new("someone-else"))
        .await
        .expect("the run");
    assert!(model.prompts.lock().expect("prompts").is_empty());
    let heading = Indexer::new(Arc::<Chunks>::clone(&store), None).with_synopses(
        Arc::new(Owners {
            model: Arc::clone(&model),
            owner: UserId::new("index-owner"),
        }),
        ContextStrategy::Heading,
    );
    heading
        .run_as(&UserId::new("index-owner"))
        .await
        .expect("the run");
    assert!(model.prompts.lock().expect("prompts").is_empty());
}
