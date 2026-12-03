//! The indexing pipeline: the chunker against dynbrain, hashes, re-index plans,
//! bisection and the indexer.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use systemprompt_identifiers::{ContentHash, KnowledgeChunkId, KnowledgeDocumentId};
use systemprompt_knowledge::assets::markdown::index_text;
use systemprompt_knowledge::ingest::bisect::{
    EmbedCandidate, EmbeddingRun, Spend, Vectored, embed_bisecting,
};
use systemprompt_knowledge::ingest::chunker::{MAX_CHARS, chunk_document};
use systemprompt_knowledge::ingest::embed::{DIMENSIONS, EmbedFailure, Embedder, Embedding};
use systemprompt_knowledge::ingest::hash::{chunk_hash, document_hash, embedding_input};
use systemprompt_knowledge::ingest::indexer::Indexer;
use systemprompt_knowledge::ingest::reindex::{ReindexPlan, StoredChunk, plan};
use systemprompt_knowledge::ingest::store::{
    EmbedTask, IndexSource, IndexStore, IndexStoreError, KnowledgeVariantKey, VectorSupport,
};

fn same_as_python(document: &str, expected: &str) {
    let want: Vec<[String; 2]> = serde_json::from_str(expected).expect("the fixture is JSON");
    let got = chunk_document(document);
    assert_eq!(got.len(), want.len(), "the number of chunks");
    for (index, (got, want)) in got.iter().zip(&want).enumerate() {
        assert_eq!(got.content, want[0], "the text of chunk {index}");
        assert_eq!(
            got.heading_path, want[1],
            "the heading path of chunk {index}"
        );
    }
}

fn cid(n: i64) -> KnowledgeChunkId {
    KnowledgeChunkId::new(format!("00000000-0000-4000-8000-{n:012}"))
}

#[test]
fn the_retrieval_pipeline_doc_is_cut_as_python_cuts_it() {
    same_as_python(
        include_str!("../fixtures/chunker/retrieval-pipeline.md"),
        include_str!("../fixtures/chunker/retrieval-pipeline.json"),
    );
}

#[test]
fn the_git_knowledge_readme_is_cut_as_python_cuts_it() {
    same_as_python(
        include_str!("../fixtures/chunker/knowledge-git.md"),
        include_str!("../fixtures/chunker/knowledge-git.json"),
    );
}

#[test]
fn the_ai_mcp_readme_is_cut_as_python_cuts_it() {
    same_as_python(
        include_str!("../fixtures/chunker/ai-mcp-knowledge.md"),
        include_str!("../fixtures/chunker/ai-mcp-knowledge.json"),
    );
}

#[test]
fn headings_fences_unicode_stops_and_overlong_words_are_cut_as_python_cuts_them() {
    same_as_python(
        include_str!("../fixtures/chunker/edge-cases.md"),
        include_str!("../fixtures/chunker/edge-cases.json"),
    );
}

#[test]
fn no_chunk_is_longer_than_the_cap_and_blank_text_has_none() {
    let long = include_str!("../fixtures/chunker/edge-cases.md");
    assert!(
        chunk_document(long)
            .iter()
            .all(|chunk| chunk.content.chars().count() <= MAX_CHARS)
    );
    assert_eq!(chunk_document("").len(), 0);
    assert_eq!(chunk_document(" \n\t\n ").len(), 0);
}

#[test]
fn a_document_without_headings_has_empty_paths_and_overlapping_chunks() {
    let sentences: Vec<String> = (0..70)
        .map(|n| format!("w{n}a w{n}b w{n}c w{n}d w{n}e w{n}f w{n}g w{n}h w{n}i end{n}."))
        .collect();
    let chunks = chunk_document(&sentences.join(" "));
    assert_eq!(chunks.len(), 3);
    assert!(chunks.iter().all(|chunk| chunk.heading_path.is_empty()));
    assert!(chunks[1].content.starts_with(&sentences[25]));
    assert!(chunks[0].content.ends_with(&sentences[29]));
}

#[test]
fn a_file_reference_becomes_its_alt_text_and_no_url_reaches_a_chunk() {
    let body = "# Design\n\nThe layout is in ![Architecture diagram](asset://a3) and the rules in [the spec](asset://a4). See asset://a5 too.";
    let chunks = chunk_document(&index_text(body));
    assert_eq!(chunks.len(), 1);
    let text = &chunks[0].content;
    assert!(
        text.contains("Architecture diagram") && text.contains("the spec"),
        "{text}"
    );
    assert!(!text.contains("asset://"), "{text}");
    assert_eq!(chunks[0].heading_path, "Design");
}

#[test]
fn hashes_change_with_any_indexed_field_and_the_embedding_input_carries_its_context() {
    let base = document_hash("T", "D", "B");
    assert_eq!(base.as_str().len(), 64);
    assert_ne!(base, document_hash("T2", "D", "B"));
    assert_ne!(base, document_hash("T", "D2", "B"));
    assert_ne!(base, document_hash("T", "D", "B2"));
    assert_ne!(chunk_hash("A", "text"), chunk_hash("B", "text"));
    assert_eq!(
        embedding_input("Guide", "Setup", "Run it."),
        "Guide > Setup\n\nRun it."
    );
    assert_eq!(embedding_input("", "", "Run it."), "Run it.");
}

fn stored_from(text: &str) -> Vec<StoredChunk> {
    chunk_document(text)
        .iter()
        .enumerate()
        .map(|(n, chunk)| StoredChunk {
            id: cid(i64::try_from(n).expect("small") + 100),
            content_hash: chunk_hash(&chunk.heading_path, &chunk.content),
        })
        .collect()
}

#[test]
fn an_unchanged_document_keeps_every_chunk() {
    let text = include_str!("../fixtures/chunker/retrieval-pipeline.md");
    let reindex = plan(&stored_from(text), &chunk_document(text));
    assert!(reindex.is_unchanged());
    assert_eq!(reindex.kept.len(), chunk_document(text).len());
}

#[test]
fn an_edit_at_the_end_keeps_the_chunks_before_it() {
    let before = "# A\n\nFirst part stays.\n\n# B\n\nOld ending.";
    let after = "# A\n\nFirst part stays.\n\n# B\n\nNew ending here.";
    let stored = stored_from(before);
    let reindex = plan(&stored, &chunk_document(after));
    assert_eq!(
        reindex.kept.len() + reindex.inserted.len(),
        chunk_document(after).len()
    );
    assert_eq!(reindex.inserted.len(), 1);
    assert_eq!(reindex.deleted.len(), 1);
    assert!(reindex.inserted[0].content.contains("New ending"));
}

#[test]
fn an_empty_document_deletes_every_chunk() {
    let stored = stored_from("# A\n\nSomething.");
    let reindex = plan(&stored, &[]);
    assert_eq!(reindex.deleted, vec![cid(100)]);
    assert!(reindex.kept.is_empty() && reindex.inserted.is_empty());
}

#[derive(Default)]
struct Scripted {
    bad: Vec<String>,
    refuse_all: bool,
    limited: bool,
    short_vectors: bool,
    calls: Mutex<Vec<usize>>,
}

impl Scripted {
    fn calls(&self) -> Vec<usize> {
        self.calls.lock().expect("the call log").clone()
    }
}

#[async_trait]
impl Embedder for Scripted {
    fn fingerprint(&self) -> String {
        format!("test:model:{DIMENSIONS}")
    }

    async fn embed(&self, texts: &[String]) -> Result<Embedding, EmbedFailure> {
        self.calls.lock().expect("the call log").push(texts.len());
        if self.limited {
            return Err(EmbedFailure::RateLimited);
        }
        if self.refuse_all || texts.iter().any(|text| self.bad.contains(text)) {
            return Err(EmbedFailure::Rejected(Arc::new(std::io::Error::other(
                "refused",
            ))));
        }
        let size = if self.short_vectors { 3 } else { DIMENSIONS };
        Ok(Embedding {
            vectors: texts.iter().map(|_| vec![0.5; size]).collect(),
            input_tokens: u32::try_from(texts.len()).expect("small"),
            cost_microdollars: 7,
        })
    }
}

fn candidates(count: i64) -> Vec<EmbedCandidate> {
    (0..count)
        .map(|id| EmbedCandidate {
            id: cid(id),
            text: format!("text {id}"),
            context_hash: chunk_hash("", &format!("hash {id}")),
        })
        .collect()
}

async fn run(embedder: &Scripted, count: i64) -> EmbeddingRun {
    embed_bisecting(embedder, &candidates(count)).await
}

#[tokio::test]
async fn a_batch_the_provider_accepts_is_one_request() {
    let embedder = Scripted::default();
    let done = run(&embedder, 50).await;
    assert_eq!(embedder.calls(), [50]);
    assert_eq!(done.vectors.len(), 50);
    assert!(done.rejected.is_empty() && done.stopped.is_none());
    assert_eq!(done.spends[0].cost_microdollars, 7);
    assert_eq!(done.vectors[3].id, cid(3));
    assert_eq!(done.vectors[3].context_hash, chunk_hash("", "hash 3"));
}

#[tokio::test]
async fn one_refused_text_is_found_in_a_few_requests_and_the_rest_is_embedded() {
    let embedder = Scripted {
        bad: vec!["text 17".to_owned()],
        ..Scripted::default()
    };
    let done = run(&embedder, 50).await;
    assert_eq!(done.rejected, [cid(17)]);
    assert_eq!(done.vectors.len(), 49);
    assert!(embedder.calls().len() <= 14);
    assert!(done.stopped.is_none());
}

#[tokio::test]
async fn a_provider_that_refuses_everything_costs_three_requests_and_marks_nobody() {
    let embedder = Scripted {
        refuse_all: true,
        ..Scripted::default()
    };
    let done = run(&embedder, 50).await;
    assert_eq!(embedder.calls(), [50, 25, 25]);
    assert!(done.rejected.is_empty() && done.vectors.is_empty() && done.stopped.is_none());
}

#[tokio::test]
async fn vectors_of_the_wrong_size_are_a_refusal_of_the_batch() {
    let embedder = Scripted {
        short_vectors: true,
        ..Scripted::default()
    };
    let done = run(&embedder, 10).await;
    assert!(done.vectors.is_empty() && done.rejected.is_empty() && done.spends.is_empty());
}

#[tokio::test]
async fn a_rate_limit_stops_the_run_and_marks_nobody() {
    let embedder = Scripted {
        limited: true,
        ..Scripted::default()
    };
    let done = run(&embedder, 50).await;
    assert_eq!(embedder.calls(), [50]);
    assert!(matches!(done.stopped, Some(EmbedFailure::RateLimited)));
}

#[tokio::test]
async fn a_lone_text_that_is_refused_is_marked() {
    let embedder = Scripted {
        refuse_all: true,
        ..Scripted::default()
    };
    let done = run(&embedder, 1).await;
    assert_eq!(done.rejected, [cid(0)]);
    assert_eq!(embedder.calls(), [1]);
}

#[derive(Default)]
struct Memory {
    vectors: Option<VectorSupport>,
    queue: Mutex<Vec<KnowledgeVariantKey>>,
    sources: BTreeMap<KnowledgeVariantKey, IndexSource>,
    applied: Mutex<Vec<(KnowledgeVariantKey, ReindexPlan)>>,
    purged: Mutex<Vec<KnowledgeVariantKey>>,
    pending: Mutex<Vec<EmbedTask>>,
    stored: Mutex<Vec<Vectored>>,
    spends: Mutex<Vec<Spend>>,
}

#[async_trait]
impl IndexStore for Memory {
    async fn vector_support(&self) -> Result<VectorSupport, IndexStoreError> {
        Ok(self.vectors.unwrap_or(VectorSupport::Available))
    }
    async fn claim_queued(&self, limit: i64) -> Result<Vec<KnowledgeVariantKey>, IndexStoreError> {
        let mut queue = self.queue.lock().expect("queue");
        let take = queue.len().min(usize::try_from(limit).expect("positive"));
        Ok(queue.drain(..take).collect())
    }
    async fn source(
        &self,
        variant: &KnowledgeVariantKey,
    ) -> Result<Option<IndexSource>, IndexStoreError> {
        Ok(self.sources.get(variant).cloned())
    }
    async fn stored_chunks(
        &self,
        _: &KnowledgeVariantKey,
    ) -> Result<Vec<StoredChunk>, IndexStoreError> {
        Ok(Vec::new())
    }
    async fn apply(
        &self,
        variant: &KnowledgeVariantKey,
        _: &ContentHash,
        plan: &ReindexPlan,
    ) -> Result<(), IndexStoreError> {
        self.applied
            .lock()
            .expect("applied")
            .push((variant.clone(), plan.clone()));
        Ok(())
    }
    async fn purge(&self, variant: &KnowledgeVariantKey) -> Result<(), IndexStoreError> {
        self.purged.lock().expect("purged").push(variant.clone());
        Ok(())
    }
    async fn settle(&self, _: &KnowledgeVariantKey) -> Result<(), IndexStoreError> {
        Ok(())
    }
    async fn unembedded(&self, _: &str, _: i64) -> Result<Vec<EmbedTask>, IndexStoreError> {
        Ok(std::mem::take(&mut *self.pending.lock().expect("pending")))
    }
    async fn store_vectors(&self, _: &str, vectors: &[Vectored]) -> Result<(), IndexStoreError> {
        self.stored
            .lock()
            .expect("stored")
            .extend_from_slice(vectors);
        Ok(())
    }
    async fn mark_rejected(&self, _: &[KnowledgeChunkId]) -> Result<(), IndexStoreError> {
        Ok(())
    }
    async fn record_spends(&self, _: &str, spends: &[Spend]) -> Result<(), IndexStoreError> {
        self.spends
            .lock()
            .expect("spends")
            .extend_from_slice(spends);
        Ok(())
    }
}

fn doc(id: &str) -> KnowledgeVariantKey {
    KnowledgeVariantKey::new(KnowledgeDocumentId::new(id), "en")
}

fn source(body: &str, eligible: bool, indexed: bool) -> IndexSource {
    let hash = document_hash("T", "", body);
    IndexSource {
        title: "T".to_owned(),
        description: String::new(),
        body: body.to_owned(),
        indexed_hash: indexed.then(|| hash.clone()),
        content_hash: hash,
        eligible,
    }
}

fn task(id: i64) -> EmbedTask {
    EmbedTask {
        id: cid(id),
        title: "T".to_owned(),
        description: String::new(),
        heading_path: String::new(),
        synopsis: None,
        content: format!("c{id}"),
        content_hash: chunk_hash("", &format!("h{id}")),
    }
}

#[tokio::test]
async fn the_indexer_cuts_skips_purges_and_embeds() {
    let mut memory = Memory::default();
    memory
        .sources
        .insert(doc("new"), source("# A\n\nFresh text.", true, false));
    memory
        .sources
        .insert(doc("same"), source("Old text.", true, true));
    memory
        .sources
        .insert(doc("hidden"), source("Secret.", false, false));
    *memory.queue.lock().expect("queue") =
        vec![doc("new"), doc("same"), doc("hidden"), doc("gone")];
    *memory.pending.lock().expect("pending") = vec![task(1), task(2)];
    let memory = Arc::new(memory);
    let indexer = Indexer::new(
        Arc::<Memory>::clone(&memory),
        Some(Arc::new(Scripted::default())),
    );
    let report = indexer.run().await.expect("the run");
    assert_eq!(
        (
            report.indexed,
            report.unchanged,
            report.purged,
            report.embedded
        ),
        (1, 1, 2, 2)
    );
    assert_eq!(
        memory.applied.lock().expect("applied")[0].1.inserted.len(),
        1
    );
    assert_eq!(
        *memory.purged.lock().expect("purged"),
        vec![doc("hidden"), doc("gone")]
    );
    assert_eq!(memory.stored.lock().expect("stored").len(), 2);
    assert_eq!(memory.spends.lock().expect("spends").len(), 1);
}

#[tokio::test]
async fn without_pgvector_or_an_embedder_nothing_is_embedded_and_the_report_says_why() {
    let memory = Arc::new(Memory {
        vectors: Some(VectorSupport::Unavailable),
        ..Memory::default()
    });
    *memory.pending.lock().expect("pending") = vec![task(1)];
    let report = Indexer::new(
        Arc::<Memory>::clone(&memory),
        Some(Arc::new(Scripted::default())),
    )
    .run()
    .await
    .expect("run");
    assert_eq!(report.vectors, Some(VectorSupport::Unavailable));
    assert_eq!(report.embedded, 0);
    assert!(report.summary().contains("vectors unavailable"));
    let idle = Indexer::new(memory, None).run().await.expect("run");
    assert_eq!(idle.vectors, None);
    assert!(idle.summary().contains("not configured"));
}

#[tokio::test]
async fn a_rate_limited_embedding_run_stops_and_reports_it() {
    let memory = Arc::new(Memory::default());
    *memory.pending.lock().expect("pending") = vec![task(1)];
    let embedder = Arc::new(Scripted {
        limited: true,
        ..Scripted::default()
    });
    let report = Indexer::new(memory, Some(embedder))
        .run()
        .await
        .expect("run");
    assert_eq!(report.embedded, 0);
    assert_eq!(
        report.stopped.as_deref(),
        Some("the provider asked to slow down")
    );
}
