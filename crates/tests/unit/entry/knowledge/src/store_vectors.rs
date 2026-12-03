//! The vector arm on a database with pgvector.
//!
//! Each test returns early when no knowledge database is configured, or when
//! the database cannot have pgvector: `knowledge_enable_vectors()` answers
//! false there and the search runs on text alone.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_knowledge::ingest::embed::{DIMENSIONS, EmbedFailure, Embedder, Embedding};
use systemprompt_knowledge::ingest::indexer::Indexer;
use systemprompt_knowledge::search::service::Searcher;
use systemprompt_knowledge_entry::backend::{KnowledgeBackend, KnowledgeStoreBackend};
use systemprompt_models::knowledge::exchange::{
    KnowledgeCreate, KnowledgeSearchMode, KnowledgeSearchQuery,
};
use systemprompt_models::knowledge::{
    KnowledgeVariantWrite, NewKnowledgeDocument, NewKnowledgeSpace, PropertySchema, RagMode,
};

use crate::store_fixture::{open, unique};

/// Puts every text naming the marker or the probe on one axis, the rest on
/// another.
#[derive(Debug)]
struct Axis {
    marker: String,
    probe: String,
}

#[async_trait]
impl Embedder for Axis {
    fn fingerprint(&self) -> String {
        format!("test:axis-{}:{DIMENSIONS}", self.marker)
    }

    async fn embed(&self, texts: &[String]) -> Result<Embedding, EmbedFailure> {
        let vectors = texts
            .iter()
            .map(|text| {
                let mut vector = vec![0.0; DIMENSIONS];
                let on = text.contains(&self.marker) || text.contains(&self.probe);
                vector[usize::from(!on)] = 1.0;
                vector
            })
            .collect();
        Ok(Embedding {
            vectors,
            input_tokens: 1,
            cost_microdollars: 0,
        })
    }
}

#[tokio::test]
async fn a_query_no_word_of_the_text_matches_is_found_by_its_vector() {
    let Some(fixture) = open().await else { return };
    let enabled: bool = sqlx::query_scalar("SELECT knowledge_enable_vectors()")
        .fetch_one(&fixture.pool)
        .await
        .expect("the vector switch");
    if !enabled {
        // skip-ok: this Postgres has no pgvector, so there is no vector store to test.
        return;
    }
    let marker = unique("okapi").replace('-', "");
    let probe = unique("quagga").replace('-', "");
    let embedder: Arc<dyn Embedder> = Arc::new(Axis {
        marker: marker.clone(),
        probe: probe.clone(),
    });
    let searcher = Searcher::new(Arc::new(fixture.repo.clone()), Some(Arc::clone(&embedder)));
    let backend = KnowledgeStoreBackend::new(
        fixture.repo.clone(),
        searcher,
        None,
        fixture.assets.clone(),
        fixture.users.clone(),
    );
    let owner = fixture.person("owner", &[]).await;
    let space = backend
        .create_space(
            &owner,
            &NewKnowledgeSpace {
                slug: unique("v"),
                name: "Vectors".to_owned(),
                default_lang: "en".to_owned(),
                langs: vec!["en".to_owned()],
                properties: PropertySchema::default(),
            },
        )
        .await
        .expect("a space");
    let read = backend
        .create_document(
            &owner,
            &KnowledgeCreate {
                document: NewKnowledgeDocument {
                    space: space.id,
                    parent: None,
                    position: None,
                    slug: unique("d"),
                    icon: None,
                    rag_mode: RagMode::Always,
                },
                lang: "en".to_owned(),
                variant: KnowledgeVariantWrite {
                    title: "Wildlife".to_owned(),
                    description: String::new(),
                    body: format!("# Animals\n\nThe {marker} grazes at dawn."),
                    front_matter: serde_json::Map::new(),
                    properties: std::collections::BTreeMap::new(),
                },
            },
        )
        .await
        .expect("a document");
    let document = read.document.id;
    fixture.indexed_document(&document).await;
    let report = Indexer::new(Arc::new(fixture.repo.clone()), Some(embedder))
        .run()
        .await
        .expect("the embedding run");
    assert!(report.embedded >= 1, "{}", report.summary());
    let found = backend
        .search(
            &owner,
            &KnowledgeSearchQuery {
                query: probe,
                ..KnowledgeSearchQuery::default()
            },
        )
        .await
        .expect("search");
    assert_eq!(found.mode, KnowledgeSearchMode::Hybrid);
    assert_eq!(found.hits.first().map(|hit| &hit.document), Some(&document));
}
