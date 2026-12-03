//! The files of documents: types from bytes, references, limits, dedupe and authorised reads.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use futures::StreamExt;
use systemprompt_identifiers::UserId;
use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId};
use systemprompt_knowledge::access::KnowledgeCaller;
use systemprompt_knowledge::assets::limits::{AssetLimits, AssetRefusal, DEFAULT_MAX_BYTES};
use systemprompt_knowledge::assets::markdown::{index_text, reference, references};
use systemprompt_knowledge::assets::service::{AssetError, AssetService, storage_path};
use systemprompt_knowledge::assets::sniff::{detect, is_inline, refine};
use systemprompt_knowledge::assets::store::{
    AssetAccess, AssetStore, KnowledgeAsset, NewKnowledgeAsset,
};
use systemprompt_knowledge::ingest::store::IndexStoreError;
use systemprompt_traits::storage::{
    ByteRange, FileStorage, FileStorageError, FileStorageResult, StoredFileId, StoredFileMetadata,
    StoredFileRead,
};

#[test]
fn the_type_of_a_file_comes_from_its_bytes() {
    let cases: [(&[u8], &str); 10] = [
        (b"\x89PNG\r\n\x1a\nrest", "image/png"),
        (b"\xff\xd8\xff\xe0rest", "image/jpeg"),
        (b"GIF89arest", "image/gif"),
        (b"RIFF\x00\x00\x00\x00WEBPVP8 ", "image/webp"),
        (b"%PDF-1.7", "application/pdf"),
        (b"PK\x03\x04rest", "application/zip"),
        (
            b"<?xml version=\"1.0\"?>\n<SVG xmlns=\"x\"></SVG>",
            "image/svg+xml",
        ),
        (b"<!DOCTYPE HTML><p>hi", "text/html"),
        (b"just words, \xc3\xa1 too", "text/plain"),
        (b"\x00\x01\xff\xfe binary", "application/octet-stream"),
    ];
    for (bytes, expected) in cases {
        assert_eq!(detect(bytes), expected, "{bytes:?}");
    }
}

#[test]
fn the_name_narrows_a_type_only_within_its_family_and_only_rasters_are_inline() {
    assert_eq!(
        refine("application/zip", "budget.XLSX"),
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
    assert_eq!(refine("text/plain", "rows.csv"), "text/csv");
    assert_eq!(refine("text/plain", "photo.png"), "text/plain");
    assert_eq!(refine("image/svg+xml", "photo.png"), "image/svg+xml");
    for inline in ["image/png", "image/jpeg", "image/gif", "image/webp"] {
        assert!(is_inline(inline));
    }
    for download in ["image/svg+xml", "text/html", "application/pdf"] {
        assert!(!is_inline(download));
    }
}

fn asset_id(raw: &str) -> KnowledgeAssetId {
    KnowledgeAssetId::new(raw)
}

#[test]
fn references_are_found_once_in_order_and_the_indexed_text_holds_no_url() {
    let body = "![a](asset://11111111-1111-4111-8111-111111111111) and [b](asset://22222222-2222-4222-8222-222222222222)\n\n![again](asset://11111111-1111-4111-8111-111111111111) asset://not-an-id asset://33333333-3333-4333-8333-333333333333.";
    assert_eq!(
        references(body),
        [
            asset_id("11111111-1111-4111-8111-111111111111"),
            asset_id("22222222-2222-4222-8222-222222222222"),
            asset_id("33333333-3333-4333-8333-333333333333")
        ]
    );
    assert_eq!(
        reference(&asset_id("55555555-5555-4555-8555-555555555555")),
        "asset://55555555-5555-4555-8555-555555555555"
    );
    let indexed = index_text(
        "Copias:\n\n![Diagrama](asset://11111111-1111-4111-8111-111111111111 \"t\")\n\nVer [la plantilla](asset://22222222-2222-4222-8222-222222222222), [el manual](https://example.test/m) y asset://44444444-4444-4444-8444-444444444444 suelto.",
    );
    assert_eq!(
        indexed,
        "Copias:\n\nDiagrama\n\nVer la plantilla, [el manual](https://example.test/m) y  suelto."
    );
}

#[test]
fn the_limits_refuse_each_bad_upload_by_name() {
    let limits = AssetLimits::default();
    assert_eq!(limits.max_bytes, DEFAULT_MAX_BYTES);
    assert_eq!(limits.check("a.png", 1), Ok(()));
    assert_eq!(limits.check(" ", 1), Err(AssetRefusal::NoName));
    assert_eq!(limits.check("../a", 1), Err(AssetRefusal::NameHasPath));
    assert_eq!(
        limits.check(&"n".repeat(256), 1),
        Err(AssetRefusal::NameTooLong)
    );
    assert_eq!(limits.check("a", 0), Err(AssetRefusal::Empty));
    let small = AssetLimits { max_bytes: 4 };
    assert_eq!(
        small.check("a", 5),
        Err(AssetRefusal::TooLarge { size: 5, limit: 4 })
    );
    assert_eq!(
        storage_path("abcdef").to_string_lossy(),
        "knowledge/ab/abcdef"
    );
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

#[derive(Default)]
struct Rows {
    grants: BTreeMap<(String, String), AssetAccess>,
    rows: Mutex<Vec<KnowledgeAsset>>,
}

#[async_trait]
impl AssetStore for Rows {
    async fn access(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
    ) -> Result<AssetAccess, IndexStoreError> {
        Ok(self
            .grants
            .get(&(caller.user.to_string(), document.as_str().to_owned()))
            .copied()
            .unwrap_or(AssetAccess::None))
    }
    async fn find(
        &self,
        asset: &KnowledgeAssetId,
    ) -> Result<Option<KnowledgeAsset>, IndexStoreError> {
        Ok(self
            .rows
            .lock()
            .expect("rows")
            .iter()
            .find(|row| &row.id == asset)
            .cloned())
    }
    async fn find_by_hash(
        &self,
        document: Option<&KnowledgeDocumentId>,
        sha256: &str,
    ) -> Result<Option<KnowledgeAsset>, IndexStoreError> {
        let rows = self.rows.lock().expect("rows");
        Ok(rows
            .iter()
            .find(|row| row.sha256 == sha256 && document.is_none_or(|d| &row.document == d))
            .cloned())
    }
    async fn insert(&self, asset: &NewKnowledgeAsset) -> Result<KnowledgeAsset, IndexStoreError> {
        let mut rows = self.rows.lock().expect("rows");
        let row = KnowledgeAsset {
            id: KnowledgeAssetId::generate(),
            document: asset.document.clone(),
            name: asset.name.clone(),
            mimetype: asset.mimetype.clone(),
            size_bytes: asset.size_bytes,
            sha256: asset.sha256.clone(),
            storage_ref: asset.storage_ref.clone(),
            created_by: asset.created_by.clone(),
            created_at: Utc::now(),
        };
        rows.push(row.clone());
        drop(rows);
        Ok(row)
    }
    async fn list(
        &self,
        document: &KnowledgeDocumentId,
    ) -> Result<Vec<KnowledgeAsset>, IndexStoreError> {
        let rows = self.rows.lock().expect("rows");
        Ok(rows
            .iter()
            .filter(|row| &row.document == document)
            .cloned()
            .collect())
    }
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\npixels";

fn user(name: &str) -> KnowledgeCaller {
    KnowledgeCaller {
        user: UserId::new(name),
        roles: Vec::new(),
        groups: Vec::new(),
    }
}

fn doc(name: &str) -> KnowledgeDocumentId {
    KnowledgeDocumentId::new(name)
}

fn service() -> (AssetService, Arc<Bucket>) {
    let mut rows = Rows::default();
    rows.grants
        .insert(("ana".to_owned(), "guide".to_owned()), AssetAccess::Write);
    rows.grants
        .insert(("ana".to_owned(), "faq".to_owned()), AssetAccess::Write);
    rows.grants
        .insert(("bo".to_owned(), "guide".to_owned()), AssetAccess::Read);
    let bucket = Arc::new(Bucket::default());
    (
        AssetService::new(
            Arc::new(rows),
            Arc::<Bucket>::clone(&bucket),
            AssetLimits { max_bytes: 64 },
        ),
        bucket,
    )
}

#[tokio::test]
async fn an_upload_is_typed_from_its_bytes_and_the_same_bytes_are_stored_once() {
    let (assets, bucket) = service();
    let first = assets
        .upload(&user("ana"), &doc("guide"), "diagram.svg", PNG)
        .await
        .expect("upload");
    assert_eq!(first.asset.mimetype, "image/png");
    assert!(!first.deduplicated);
    let again = assets
        .upload(&user("ana"), &doc("guide"), "copy.png", PNG)
        .await
        .expect("upload");
    assert!(again.deduplicated);
    assert_eq!(again.asset.id, first.asset.id);
    let elsewhere = assets
        .upload(&user("ana"), &doc("faq"), "faq.png", PNG)
        .await
        .expect("upload");
    assert_ne!(elsewhere.asset.id, first.asset.id);
    assert_eq!(elsewhere.asset.storage_ref, first.asset.storage_ref);
    assert_eq!(bucket.0.lock().expect("bucket").len(), 1);
}

#[tokio::test]
async fn an_upload_needs_write_access_and_passes_the_limits() {
    let (assets, _) = service();
    assert!(matches!(
        assets
            .upload(&user("bo"), &doc("guide"), "a.png", PNG)
            .await,
        Err(AssetError::Forbidden)
    ));
    let big = vec![b'a'; 65];
    assert!(matches!(
        assets
            .upload(&user("ana"), &doc("guide"), "a.txt", &big)
            .await,
        Err(AssetError::Refused(AssetRefusal::TooLarge { .. }))
    ));
}

#[tokio::test]
async fn a_read_needs_read_access_and_a_hidden_file_is_missing() {
    let (assets, _) = service();
    let uploaded = assets
        .upload(&user("ana"), &doc("guide"), "d.png", PNG)
        .await
        .expect("upload");
    let mut served = assets
        .open(&user("bo"), &uploaded.asset.id)
        .await
        .expect("read");
    assert!(served.inline);
    let body = served
        .read
        .body
        .next()
        .await
        .expect("a chunk")
        .expect("bytes");
    assert_eq!(&body[..], PNG);
    assert!(matches!(
        assets.open(&user("cy"), &uploaded.asset.id).await,
        Err(AssetError::NotFound)
    ));
    assert!(matches!(
        assets.open(&user("bo"), &asset_id("nope")).await,
        Err(AssetError::NotFound)
    ));
}

#[tokio::test]
async fn a_file_is_read_whole_and_listed_for_a_reader_only() {
    let (assets, _) = service();
    let uploaded = assets
        .upload(&user("ana"), &doc("guide"), "e.png", PNG)
        .await
        .expect("upload");
    let read = assets
        .read_all(&user("bo"), &uploaded.asset.id)
        .await
        .expect("read");
    assert_eq!(read.bytes, PNG);
    assert!(read.inline);
    let listed = assets.list(&user("bo"), &doc("guide")).await.expect("list");
    assert_eq!(listed.len(), 1);
    assert!(matches!(
        assets.list(&user("cy"), &doc("guide")).await,
        Err(AssetError::NotFound)
    ));
}
