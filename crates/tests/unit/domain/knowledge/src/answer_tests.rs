//! The grounded answer: the context, the prompt, citations and the refusal.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use systemprompt_identifiers::{KnowledgeChunkId, KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_knowledge::answer::context::{
    BLOCK_SEPARATOR, ContextChunk, ContextSource, GAP_MARK, QUOTA_CHARS, TRUNCATED_MARK, blocks,
    document_text, select_chunks,
};
use systemprompt_knowledge::answer::prompt::{
    AnswerPrompt, NOT_FOUND, cited, is_not_found, prompt,
};
use systemprompt_knowledge::answer::service::{
    AnswerFailure, AnswerWriter, Answerer, KnowledgeAnswer, WrittenAnswer,
};
use systemprompt_knowledge::ingest::store::{IndexStoreError, VectorSupport};
use systemprompt_knowledge::search::scope::ReaderScope;
use systemprompt_knowledge::search::service::{KnowledgeSearchRequest, Searcher};
use systemprompt_knowledge::search::store::{
    KnowledgeSearchFilters, Passage, SearchStore, VectorQuery,
};

fn chunk(id: i64, sequence: i32, content: &str) -> ContextChunk {
    ContextChunk {
        id: cid(id),
        sequence,
        content: content.to_owned(),
    }
}

fn cid(n: i64) -> KnowledgeChunkId {
    KnowledgeChunkId::new(format!("00000000-0000-4000-8000-{n:012}"))
}

#[test]
fn every_document_is_granted_25000_characters_and_one_that_fits_is_whole() {
    assert_eq!(QUOTA_CHARS, 25_000);
    assert_eq!(
        document_text("# Title\n\nAll of it.", 100, &[chunk(1, 0, "ignored")]),
        "# Title\n\nAll of it."
    );
}

#[test]
fn a_long_document_gives_its_best_chunks_whole_in_reading_order() {
    let ranked = [
        chunk(13, 3, "dddd dddd"),
        chunk(11, 1, "bbbb bbbb"),
        chunk(14, 2, "eeee eeee eeee eeee eeee"),
        chunk(10, 0, "aaaa aaaa"),
    ];
    let text = document_text(&"x".repeat(200), 30, &ranked);
    assert_eq!(text, format!("aaaa aaaa\nbbbb bbbb\n{GAP_MARK}\ndddd dddd"));
}

#[test]
fn only_the_best_chunk_is_ever_cut_and_a_chunkless_document_is_cut_to_its_head() {
    let ranked = [chunk(1, 0, &"y".repeat(50)), chunk(2, 1, "small")];
    assert_eq!(
        select_chunks(&ranked, 20),
        format!("{}{TRUNCATED_MARK}", "y".repeat(20))
    );
    assert_eq!(
        document_text(&"z".repeat(40), 10, &[]),
        format!("{}{TRUNCATED_MARK}", "z".repeat(10))
    );
    assert_eq!(document_text("", 10, &[]), "");
}

#[test]
fn blocks_are_numbered_by_the_position_of_their_source() {
    let source = |title: &str, lang: &str, text: &str| ContextSource {
        title: title.to_owned(),
        path: format!("handbook/{}", title.to_lowercase()),
        lang: lang.to_owned(),
        text: text.to_owned(),
    };
    let context = blocks(&[
        source("Backups", "es", "Copias diarias."),
        source("Empty", "en", ""),
        source("Restore", "", "Restore steps."),
    ]);
    assert_eq!(
        context,
        format!(
            "[1] Backups (handbook/backups, lang=es)\nCopias diarias.{BLOCK_SEPARATOR}[3] Restore (handbook/restore, lang=?)\nRestore steps."
        )
    );
}

#[test]
fn the_prompt_demands_citations_and_the_reply_is_read_back() {
    let asked = prompt("  How are backups kept? ", "[1] A\ntext");
    assert!(asked.system.contains(NOT_FOUND) && asked.system.contains("[1]"));
    assert!(asked.user.ends_with("Question: How are backups kept?"));
    assert_eq!(
        cited("Nightly [2], kept 30 days [1][2] and [9] [x].", 3),
        [2, 1]
    );
    assert!(is_not_found(" NOT_FOUND. "));
    assert!(!is_not_found("NOT_FOUND because"));
}

struct Store(Vec<Passage>);

#[async_trait]
impl SearchStore for Store {
    async fn vector_support(&self) -> Result<VectorSupport, IndexStoreError> {
        Ok(VectorSupport::Unavailable)
    }
    async fn vector_arm(
        &self,
        _: &ReaderScope,
        _: &KnowledgeSearchFilters,
        _: &VectorQuery<'_>,
        _: i64,
    ) -> Result<Vec<KnowledgeChunkId>, IndexStoreError> {
        Ok(Vec::new())
    }
    async fn text_arm(
        &self,
        _: &ReaderScope,
        _: &KnowledgeSearchFilters,
        _: &str,
        _: i64,
    ) -> Result<Vec<KnowledgeChunkId>, IndexStoreError> {
        Ok(self.0.iter().map(|p| p.chunk.clone()).collect())
    }
    async fn passages(&self, _: &[KnowledgeChunkId]) -> Result<Vec<Passage>, IndexStoreError> {
        Ok(self.0.clone())
    }
}

struct Writer {
    reply: Result<String, AnswerFailure>,
    asked: Mutex<Vec<AnswerPrompt>>,
}

#[async_trait]
impl AnswerWriter for Writer {
    async fn write(&self, prompt: &AnswerPrompt) -> Result<WrittenAnswer, AnswerFailure> {
        self.asked.lock().expect("asked").push(prompt.clone());
        self.reply.clone().map(|text| WrittenAnswer {
            text,
            request_id: Some("req-1".to_owned()),
        })
    }
}

fn passage(chunk: i64, document: &str, content: &str) -> Passage {
    Passage {
        chunk: cid(chunk),
        document: KnowledgeDocumentId::new(document),
        space: KnowledgeSpaceId::new("eng"),
        title: document.to_owned(),
        heading_path: "Ops".to_owned(),
        lang: "en".to_owned(),
        sequence: 0,
        content: content.to_owned(),
    }
}

fn answerer(
    passages: Vec<Passage>,
    reply: Result<String, AnswerFailure>,
) -> (Answerer, Arc<Writer>) {
    let writer = Arc::new(Writer {
        reply,
        asked: Mutex::new(Vec::new()),
    });
    (
        Answerer::new(
            Searcher::new(Arc::new(Store(passages)), None),
            Arc::<Writer>::clone(&writer),
        ),
        writer,
    )
}

fn scope() -> ReaderScope {
    ReaderScope {
        spaces: BTreeSet::from([KnowledgeSpaceId::new("eng")]),
        documents: BTreeSet::new(),
    }
}

fn question() -> KnowledgeSearchRequest {
    KnowledgeSearchRequest {
        query: "backups".to_owned(),
        ..KnowledgeSearchRequest::default()
    }
}

#[tokio::test]
async fn an_answer_cites_its_sources_by_number() {
    let (answerer, writer) = answerer(
        vec![
            passage(1, "backups", "Backups run nightly."),
            passage(2, "restore", "Restore from the bucket."),
        ],
        Ok("They run nightly [1] and restore from the bucket [2].".to_owned()),
    );
    let KnowledgeAnswer::Answered {
        citations,
        request_id,
        ..
    } = answerer
        .answer(&scope(), &question())
        .await
        .expect("answer")
    else {
        panic!("expected an answer");
    };
    let cited: Vec<(usize, KnowledgeChunkId)> = citations
        .iter()
        .map(|c| (c.number, c.hit.passage.chunk.clone()))
        .collect();
    assert_eq!(cited, [(1, cid(1)), (2, cid(2))]);
    assert_eq!(request_id.as_deref(), Some("req-1"));
    assert!(
        writer.asked.lock().expect("asked")[0]
            .user
            .contains("[1] backups (Ops, lang=en)")
    );
}

#[tokio::test]
async fn nothing_found_is_a_refusal_and_no_model_is_asked() {
    let (answerer, writer) = answerer(Vec::new(), Ok("made up".to_owned()));
    assert!(matches!(
        answerer
            .answer(&scope(), &question())
            .await
            .expect("answer"),
        KnowledgeAnswer::NotFound { .. }
    ));
    assert!(writer.asked.lock().expect("asked").is_empty());
}

#[tokio::test]
async fn the_model_saying_not_found_is_a_refusal_and_a_model_failure_is_typed() {
    let (answerer, _) = answerer(
        vec![passage(1, "a", "Unrelated.")],
        Ok("NOT_FOUND".to_owned()),
    );
    let KnowledgeAnswer::NotFound { searched } = answerer
        .answer(&scope(), &question())
        .await
        .expect("answer")
    else {
        panic!("expected a refusal");
    };
    assert_eq!(searched.len(), 1);
    let (failing, _) = answerer_failing();
    assert!(failing.answer(&scope(), &question()).await.is_err());
}

fn answerer_failing() -> (Answerer, Arc<Writer>) {
    answerer(
        vec![passage(1, "a", "x")],
        Err(AnswerFailure::Unavailable(Arc::new(std::io::Error::other(
            "down",
        )))),
    )
}
