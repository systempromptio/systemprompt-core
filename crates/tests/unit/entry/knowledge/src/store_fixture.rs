//! A knowledge backend over a real database, for the adapter tests.
//!
//! The database is the one `KNOWLEDGE_TEST_DATABASE_URL` names, else
//! `DATABASE_URL`, with the knowledge tables installed. Without one, or
//! without the tables, [`open`] returns `None` and each test returns early:
//! the adapter needs Postgres, and the unit run has none.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use futures::StreamExt;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use systemprompt_database::Database;
use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId, UserId};
use systemprompt_knowledge::KnowledgeRepository;
use systemprompt_knowledge::answer::prompt::AnswerPrompt;
use systemprompt_knowledge::answer::service::{
    AnswerFailure, AnswerWriter, AnswerWriters, SharedAnswerWriter, WrittenAnswer,
};
use systemprompt_knowledge::assets::limits::AssetLimits;
use systemprompt_knowledge::assets::service::AssetService;
use systemprompt_knowledge::ingest::indexer::Indexer;
use systemprompt_knowledge::search::service::Searcher;
use systemprompt_knowledge_entry::backend::{KnowledgeRequestCaller, KnowledgeStoreBackend};
use systemprompt_traits::storage::{
    ByteRange, FileStorage, FileStorageError, FileStorageResult, StoredFileId, StoredFileMetadata,
    StoredFileRead,
};
use systemprompt_users::UserRepository;

pub const MAX_TEST_BYTES: u64 = 1024;

pub struct Fixture {
    pub pool: PgPool,
    pub repo: KnowledgeRepository,
    pub backend: KnowledgeStoreBackend,
    pub bare: KnowledgeStoreBackend,
    pub assets: AssetService,
    pub users: UserRepository,
}

impl Fixture {
    pub async fn indexed(&self) {
        let indexer = Indexer::new(Arc::new(self.repo.clone()), None);
        indexer.run().await.expect("the index run");
    }

    // Why: the tests run in parallel, and another test's run may hold this
    // document's job; wait until no job of it is left open.
    pub async fn indexed_document(&self, document: &KnowledgeDocumentId) {
        for _ in 0..200 {
            self.indexed().await;
            let open: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM knowledge_index_jobs
                  WHERE document_id = $1 AND state IN ('pending', 'running')",
            )
            .bind(document.as_str())
            .fetch_one(&self.pool)
            .await
            .expect("the open jobs");
            if open == 0 {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("the document was never indexed");
    }

    pub async fn person(&self, name: &str, roles: &[&str]) -> KnowledgeRequestCaller {
        let id = KnowledgeSpaceId::generate().as_str().to_owned();
        sqlx::query("INSERT INTO users (id, name, email, display_name) VALUES ($1, $2, $3, $4)")
            .bind(&id)
            .bind(format!("{name}-{id}"))
            .bind(format!("{id}@knowledge.test"))
            .bind(format!("{name} {id}"))
            .execute(&self.pool)
            .await
            .expect("a user row");
        KnowledgeRequestCaller::new(
            UserId::new(id),
            roles.iter().map(|role| (*role).to_owned()).collect(),
        )
    }
}

pub fn unique(prefix: &str) -> String {
    let id = KnowledgeSpaceId::generate();
    let tail: String = id
        .as_str()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(16)
        .collect();
    format!("{prefix}-{tail}")
}

pub async fn open() -> Option<Fixture> {
    let url = std::env::var("KNOWLEDGE_TEST_DATABASE_URL")
        .or_else(|_| std::env::var("DATABASE_URL"))
        .ok()?;
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await
        .ok()?;
    let installed: Option<String> =
        sqlx::query_scalar("SELECT to_regclass('knowledge_chunks')::text")
            .fetch_one(&pool)
            .await
            .ok()?;
    installed?;
    let shared = Arc::new(pool.clone());
    let repo = KnowledgeRepository::from_pools(Arc::clone(&shared), Arc::clone(&shared));
    let searcher = Searcher::new(Arc::new(repo.clone()), None);
    let assets = AssetService::new(
        Arc::new(repo.clone()),
        Arc::new(Bucket::default()),
        AssetLimits {
            max_bytes: MAX_TEST_BYTES,
        },
    );
    let answers: Arc<dyn AnswerWriters> = Arc::new(SharedAnswerWriter(Arc::new(CitingWriter)));
    let users = UserRepository::new(&Arc::new(Database::from_pools(shared, None)));
    Some(Fixture {
        backend: KnowledgeStoreBackend::new(
            repo.clone(),
            searcher.clone(),
            Some(answers),
            assets.clone(),
            users.clone(),
        ),
        bare: KnowledgeStoreBackend::new(
            repo.clone(),
            searcher,
            None,
            assets.clone(),
            users.clone(),
        ),
        assets,
        users,
        repo,
        pool,
    })
}

/// An answer model that cites its first source.
struct CitingWriter;

#[async_trait]
impl AnswerWriter for CitingWriter {
    async fn write(&self, _: &AnswerPrompt) -> Result<WrittenAnswer, AnswerFailure> {
        Ok(WrittenAnswer {
            text: "The handbook says so [1].".to_owned(),
            request_id: Some("req-test".to_owned()),
        })
    }
}

#[derive(Default)]
struct Bucket(Mutex<BTreeMap<String, Vec<u8>>>);

#[async_trait]
impl FileStorage for Bucket {
    async fn store(&self, path: &Path, content: &[u8]) -> FileStorageResult<StoredFileId> {
        let key = path.to_string_lossy().into_owned();
        self.0
            .lock()
            .expect("bucket")
            .insert(key.clone(), content.to_vec());
        Ok(StoredFileId::new(key))
    }
    async fn open(
        &self,
        id: &StoredFileId,
        _: Option<ByteRange>,
    ) -> FileStorageResult<StoredFileRead> {
        let bytes = self
            .0
            .lock()
            .expect("bucket")
            .get(id.as_str())
            .cloned()
            .ok_or_else(|| FileStorageError::NotFound(id.clone()))?;
        let metadata = self.metadata(id).await?;
        let body = futures::stream::once(async move { Ok(bytes::Bytes::from(bytes)) }).boxed();
        Ok(StoredFileRead {
            metadata,
            range: None,
            body,
        })
    }
    async fn delete(&self, id: &StoredFileId) -> FileStorageResult<()> {
        self.0.lock().expect("bucket").remove(id.as_str());
        Ok(())
    }
    async fn metadata(&self, id: &StoredFileId) -> FileStorageResult<StoredFileMetadata> {
        Ok(StoredFileMetadata {
            id: id.clone(),
            path: id.to_string(),
            mime_type: String::new(),
            size_bytes: None,
            etag: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        })
    }
    async fn exists(&self, id: &StoredFileId) -> FileStorageResult<bool> {
        Ok(self.0.lock().expect("bucket").contains_key(id.as_str()))
    }
}
