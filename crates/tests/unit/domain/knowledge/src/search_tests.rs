//! The search: fusion, scope, filters, snippets, collapse and the hybrid
//! searcher over a store double.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use systemprompt_identifiers::{KnowledgeChunkId, KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_knowledge::answer::rerank::{RerankFailure, Reranker};
use systemprompt_knowledge::ingest::embed::{DIMENSIONS, EmbedFailure, Embedder, Embedding};
use systemprompt_knowledge::ingest::store::{IndexStoreError, VectorSupport};
use systemprompt_knowledge::search::filter::PropertyFilter;
use systemprompt_knowledge::search::fusion::fuse;
use systemprompt_knowledge::search::scope::ReaderScope;
use systemprompt_knowledge::search::service::{
    KnowledgeSearchRequest, SearchError, SearchMode, Searcher, TextOnlyReason,
};
use systemprompt_knowledge::search::snippet::{SNIPPET_CHARS, snippet};
use systemprompt_knowledge::search::store::{
    KnowledgeSearchFilters, Passage, SearchStore, VectorQuery,
};
use systemprompt_models::knowledge::PropertyValue;

fn ids(raw: &[i64]) -> Vec<KnowledgeChunkId> {
    raw.iter().copied().map(cid).collect()
}

fn cid(n: i64) -> KnowledgeChunkId {
    KnowledgeChunkId::new(format!("00000000-0000-4000-8000-{n:012}"))
}

#[test]
fn fusion_adds_reciprocal_ranks_and_keeps_first_seen_order_on_ties() {
    let fused = fuse(&ids(&[1, 2, 3]), &ids(&[3, 4]));
    let order: Vec<KnowledgeChunkId> = fused.iter().map(|(id, _)| id.clone()).collect();
    assert_eq!(order, ids(&[3, 1, 2, 4]));
    assert!((fused[0].1 - (1.0 / 62.0 + 1.0 / 60.0)).abs() < 1e-12);
    assert!(
        (fused[2].1 - fused[3].1).abs() < 1e-12,
        "2 and 4 tie and keep first-seen order"
    );
    assert_eq!(fuse(&[], &[]).len(), 0);
}

fn space(name: &str) -> KnowledgeSpaceId {
    KnowledgeSpaceId::new(name)
}

fn doc(name: &str) -> KnowledgeDocumentId {
    KnowledgeDocumentId::new(name)
}

#[test]
fn a_scope_admits_its_spaces_and_granted_documents_and_narrowing_never_widens() {
    let scope = ReaderScope {
        spaces: BTreeSet::from([space("hr"), space("eng")]),
        documents: BTreeSet::from([doc("memo")]),
    };
    assert!(scope.admits(&space("hr"), &doc("x")));
    assert!(scope.admits(&space("legal"), &doc("memo")));
    assert!(!scope.admits(&space("legal"), &doc("x")));
    let narrowed = scope.narrowed(&[space("eng"), space("legal")]);
    assert_eq!(narrowed.spaces, BTreeSet::from([space("eng")]));
    assert!(narrowed.documents.is_empty());
    assert_eq!(scope.narrowed(&[]), scope);
    assert!(ReaderScope::default().is_empty());
}

#[test]
fn a_filter_refuses_an_undeclared_property_and_reads_blank_as_unset() {
    let declared = BTreeSet::from(["status".to_owned(), "owner".to_owned()]);
    let asked = BTreeMap::from([
        ("status".to_owned(), PropertyValue::Text("final".to_owned())),
        ("owner".to_owned(), PropertyValue::Bool(false)),
    ]);
    let filter = PropertyFilter::parse(&asked, &declared).expect("declared");
    assert_eq!(filter.unset, ["owner"]);
    let final_doc =
        BTreeMap::from([("status".to_owned(), PropertyValue::Text("final".to_owned()))]);
    assert!(filter.admits(&final_doc));
    let owned = BTreeMap::from([
        ("status".to_owned(), PropertyValue::Text("final".to_owned())),
        ("owner".to_owned(), PropertyValue::Text("ana".to_owned())),
    ]);
    assert!(!filter.admits(&owned));
    let wrong = BTreeMap::from([("colour".to_owned(), PropertyValue::Null)]);
    let refused = PropertyFilter::parse(&wrong, &declared).expect_err("undeclared");
    assert_eq!(refused.declared, "owner, status");
    assert_eq!(
        PropertyFilter::parse(&wrong, &BTreeSet::new())
            .expect_err("none")
            .declared,
        "none"
    );
}

#[test]
fn a_snippet_opens_before_the_first_term_and_marks_every_match() {
    let text = format!(
        "{} The Backup policy says backups run nightly. {}",
        "lead ".repeat(40),
        "tail ".repeat(60)
    );
    let shown = snippet(&text, "backup nightly");
    assert!(shown.cut_before && shown.cut_after);
    assert!(shown.text.chars().count() <= SNIPPET_CHARS);
    let marked: Vec<String> = shown
        .highlights
        .iter()
        .map(|h| shown.text.chars().skip(h.start).take(h.len).collect())
        .collect();
    assert_eq!(marked, ["Backup", "backup", "nightly"]);
    let plain = snippet("Short text.", "absent");
    assert_eq!(plain.text, "Short text.");
    assert!(plain.highlights.is_empty() && !plain.cut_before && !plain.cut_after);
}

#[test]
fn a_snippet_counts_characters_not_bytes() {
    let shown = snippet("Política de café: el café es gratis.", "café");
    let marked: Vec<String> = shown
        .highlights
        .iter()
        .map(|h| shown.text.chars().skip(h.start).take(h.len).collect())
        .collect();
    assert_eq!(marked, ["café", "café"]);
}

struct Corpus {
    vectors: VectorSupport,
    text: Vec<i64>,
    vector: Vec<i64>,
    passages: Vec<Passage>,
    scopes: Mutex<Vec<ReaderScope>>,
}

fn passage(chunk: i64, document: &str, lang: &str, content: &str) -> Passage {
    Passage {
        chunk: cid(chunk),
        document: doc(document),
        space: space("eng"),
        title: document.to_owned(),
        heading_path: String::new(),
        lang: lang.to_owned(),
        sequence: 0,
        content: content.to_owned(),
    }
}

fn corpus(vectors: VectorSupport) -> Corpus {
    Corpus {
        vectors,
        text: vec![1, 2, 3],
        vector: vec![3, 4],
        passages: vec![
            passage(1, "a", "en", "backups run nightly"),
            passage(2, "a", "es", "las copias son nocturnas"),
            passage(3, "b", "en", "restore from the backup bucket"),
            passage(4, "c", "en", "restore from the backup bucket"),
        ],
        scopes: Mutex::new(Vec::new()),
    }
}

#[async_trait]
impl SearchStore for Corpus {
    async fn vector_support(&self) -> Result<VectorSupport, IndexStoreError> {
        Ok(self.vectors)
    }
    async fn vector_arm(
        &self,
        scope: &ReaderScope,
        _: &KnowledgeSearchFilters,
        query: &VectorQuery<'_>,
        _: i64,
    ) -> Result<Vec<KnowledgeChunkId>, IndexStoreError> {
        assert!(query.vector.starts_with('['));
        self.scopes.lock().expect("scopes").push(scope.clone());
        Ok(ids(&self.vector))
    }
    async fn text_arm(
        &self,
        scope: &ReaderScope,
        _: &KnowledgeSearchFilters,
        _: &str,
        _: i64,
    ) -> Result<Vec<KnowledgeChunkId>, IndexStoreError> {
        self.scopes.lock().expect("scopes").push(scope.clone());
        Ok(ids(&self.text))
    }
    async fn passages(&self, chunks: &[KnowledgeChunkId]) -> Result<Vec<Passage>, IndexStoreError> {
        Ok(self
            .passages
            .iter()
            .filter(|p| chunks.contains(&p.chunk))
            .cloned()
            .collect())
    }
}

struct Fixed(bool);

#[async_trait]
impl Embedder for Fixed {
    fn fingerprint(&self) -> String {
        "test:model:1536".to_owned()
    }
    async fn embed(&self, texts: &[String]) -> Result<Embedding, EmbedFailure> {
        if !self.0 {
            return Err(EmbedFailure::Unavailable(Arc::new(std::io::Error::other(
                "down",
            ))));
        }
        Ok(Embedding {
            vectors: texts.iter().map(|_| vec![0.1; DIMENSIONS]).collect(),
            input_tokens: 1,
            cost_microdollars: 0,
        })
    }
}

fn reader() -> ReaderScope {
    ReaderScope {
        spaces: BTreeSet::from([space("eng")]),
        documents: BTreeSet::new(),
    }
}

fn ask(query: &str) -> KnowledgeSearchRequest {
    KnowledgeSearchRequest {
        query: query.to_owned(),
        prefer_lang: Some("en".to_owned()),
        ..KnowledgeSearchRequest::default()
    }
}

#[tokio::test]
async fn a_hybrid_search_fuses_collapses_and_drops_near_duplicates() {
    let store = Arc::new(corpus(VectorSupport::Available));
    let searcher = Searcher::new(Arc::<Corpus>::clone(&store), Some(Arc::new(Fixed(true))));
    let outcome = searcher
        .search(&reader(), &ask("backup"))
        .await
        .expect("search");
    assert_eq!(outcome.mode, SearchMode::Hybrid);
    let chunks: Vec<KnowledgeChunkId> = outcome
        .hits
        .iter()
        .map(|hit| hit.passage.chunk.clone())
        .collect();
    assert_eq!(
        chunks,
        ids(&[3, 1]),
        "one passage per document, the mirror of b dropped"
    );
    assert_eq!(outcome.hits[0].snippet.highlights.len(), 1);
    assert_eq!(
        store.scopes.lock().expect("scopes").len(),
        2,
        "both arms got the scope"
    );
}

#[tokio::test]
async fn the_search_says_why_it_ran_on_text_alone() {
    let cases = [
        (VectorSupport::Available, None, TextOnlyReason::NoEmbedder),
        (
            VectorSupport::Unavailable,
            Some(true),
            TextOnlyReason::VectorsUnavailable,
        ),
        (
            VectorSupport::Available,
            Some(false),
            TextOnlyReason::EmbeddingFailed("the provider is unavailable".to_owned()),
        ),
    ];
    for (vectors, embedder, why) in cases {
        let embedder: Option<Arc<dyn Embedder>> =
            embedder.map(|ok| -> Arc<dyn Embedder> { Arc::new(Fixed(ok)) });
        let searcher = Searcher::new(Arc::new(corpus(vectors)), embedder);
        let outcome = searcher
            .search(&reader(), &ask("backup"))
            .await
            .expect("search");
        assert_eq!(outcome.mode, SearchMode::TextOnly { why });
        assert_ne!(outcome.hits.len(), 0);
    }
}

#[tokio::test]
async fn a_reader_with_no_access_gets_nothing_and_the_store_is_not_asked() {
    let store = Arc::new(corpus(VectorSupport::Available));
    let searcher = Searcher::new(Arc::<Corpus>::clone(&store), None);
    let outcome = searcher
        .search(&ReaderScope::default(), &ask("backup"))
        .await
        .expect("search");
    assert_eq!(outcome.hits.len(), 0);
    let mut narrowed = ask("backup");
    narrowed.filters.spaces = vec![space("legal")];
    assert_eq!(
        searcher
            .search(&reader(), &narrowed)
            .await
            .expect("search")
            .hits
            .len(),
        0
    );
    assert!(store.scopes.lock().expect("scopes").is_empty());
    assert!(matches!(
        searcher.search(&reader(), &ask("  ")).await,
        Err(SearchError::EmptyQuery)
    ));
}

#[tokio::test]
async fn the_preferred_language_represents_a_document_and_the_limit_holds() {
    let searcher = Searcher::new(Arc::new(corpus(VectorSupport::Available)), None);
    let mut spanish = ask("copias");
    spanish.prefer_lang = Some("es".to_owned());
    spanish.limit = Some(1);
    let outcome = searcher.search(&reader(), &spanish).await.expect("search");
    assert_eq!(outcome.hits.len(), 1);
    assert_eq!(outcome.hits[0].passage.chunk, cid(2));
}

/// A cross-encoder that scores the documents in reverse.
#[derive(Debug)]
struct ReversingReranker;

#[async_trait]
impl Reranker for ReversingReranker {
    fn provider(&self) -> &'static str {
        "reversing"
    }

    fn endpoint(&self) -> &'static str {
        "test"
    }

    async fn rerank(
        &self,
        _query: &str,
        documents: &[String],
    ) -> Result<Vec<(usize, f64)>, RerankFailure> {
        Ok((0..documents.len())
            .rev()
            .map(|index| (index, 1.0))
            .collect())
    }
}

#[tokio::test]
async fn a_reranker_reorders_the_kept_hits() {
    let searcher = Searcher::new(
        Arc::new(corpus(VectorSupport::Available)),
        Some(Arc::new(Fixed(true))),
    )
    .with_reranker(Arc::new(ReversingReranker));
    let outcome = searcher
        .search(&reader(), &ask("backup"))
        .await
        .expect("search");
    let chunks: Vec<KnowledgeChunkId> = outcome
        .hits
        .iter()
        .map(|hit| hit.passage.chunk.clone())
        .collect();
    assert_eq!(chunks, ids(&[1, 3]), "the reranker's order wins");
}
