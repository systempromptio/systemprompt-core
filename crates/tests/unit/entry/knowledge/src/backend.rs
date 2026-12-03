//! A backend that answers fixtures and records who asked.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use systemprompt_identifiers::{
    ContentHash, KnowledgeAssetId, KnowledgeDocumentId, KnowledgeSpaceId, UserId,
};
use systemprompt_knowledge_entry::backend::{
    KnowledgeAssetBytes, KnowledgeAssetStream, KnowledgeBackend, KnowledgeFailure,
    KnowledgeRequestCaller, KnowledgeResult, KnowledgeTarget, KnowledgeUpload,
};
use systemprompt_models::knowledge::exchange::{
    KnowledgeAnswer, KnowledgeAssetList, KnowledgeAssetUploaded, KnowledgeAssetView,
    KnowledgeConsole, KnowledgeCreate, KnowledgeDocumentRead, KnowledgePerson, KnowledgeQuestion,
    KnowledgeReindexQueued, KnowledgeRevisionConflict, KnowledgeSave, KnowledgeSearchMode,
    KnowledgeSearchQuery, KnowledgeSearchResults, KnowledgeTree, KnowledgeTreeEntry,
    KnowledgeTreeSpace, KnowledgeVariantSummary, KnowledgeVectorState,
};
use systemprompt_models::knowledge::{
    KnowledgeAccessPanel, KnowledgeDocument, KnowledgeDocumentMove, KnowledgeGrantChange,
    KnowledgeInheritChange, KnowledgeLevel, KnowledgeRevision, KnowledgeSpace, KnowledgeSpaceEdit,
    KnowledgeVariant, NewKnowledgeSpace, PropertySchema, RagMode,
};

pub const SPACE: &str = "0190f5c2-7c1e-7a3b-9f2a-3c4d5e6f7a01";
pub const DOCUMENT: &str = "0190f5c2-7c1e-7a3b-9f2a-3c4d5e6f7a02";
pub const ASSET: &str = "0190f5c2-7c1e-7a3b-9f2a-3c4d5e6f7a03";
pub const CURRENT_REVISION: i32 = 3;

/// What the next call fails with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    NotFound,
    Forbidden,
    Store,
    Answers,
    SlugTaken,
}

#[derive(Debug, Default)]
pub struct TestBackend {
    pub calls: Mutex<Vec<(&'static str, KnowledgeRequestCaller)>>,
    pub fail: Mutex<Option<Fail>>,
}

impl TestBackend {
    pub fn shared() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn failing(fail: Fail) -> Arc<Self> {
        let backend = Self::default();
        *backend.fail.lock().unwrap() = Some(fail);
        Arc::new(backend)
    }

    pub fn called(&self) -> Vec<&'static str> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .map(|(name, _)| *name)
            .collect()
    }

    fn enter(&self, name: &'static str, caller: &KnowledgeRequestCaller) -> KnowledgeResult<()> {
        self.calls.lock().unwrap().push((name, caller.clone()));
        let fail = *self.fail.lock().unwrap();
        match fail {
            None => Ok(()),
            Some(Fail::NotFound) => Err(KnowledgeFailure::NotFound),
            Some(Fail::Forbidden) => Err(KnowledgeFailure::Forbidden),
            Some(Fail::Store) => Err(KnowledgeFailure::Unavailable("pool closed".into())),
            Some(Fail::Answers) => Err(KnowledgeFailure::AnswerUnavailable("no model".into())),
            Some(Fail::SlugTaken) => Err(KnowledgeFailure::SlugTaken {
                slug: "handbook".to_owned(),
            }),
        }
    }
}

pub fn space() -> KnowledgeSpace {
    let at = Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap();
    KnowledgeSpace {
        id: KnowledgeSpaceId::new(SPACE),
        slug: "handbook".into(),
        name: "Handbook".into(),
        default_lang: "en".into(),
        langs: vec!["en".into(), "nl".into()],
        properties: PropertySchema::default(),
        created_by: Some(UserId::new("owner")),
        created_at: at,
        updated_at: at,
    }
}

pub fn document() -> KnowledgeDocument {
    let at = Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap();
    KnowledgeDocument {
        id: KnowledgeDocumentId::new(DOCUMENT),
        space: KnowledgeSpaceId::new(SPACE),
        parent: None,
        position: 0,
        slug: "backups".into(),
        icon: None,
        rag_mode: RagMode::Default,
        inherit_access: true,
        created_by: Some(UserId::new("owner")),
        created_at: at,
        updated_at: at,
        trashed_at: None,
    }
}

pub fn variant(revision: i32) -> KnowledgeVariant {
    let at = Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap();
    KnowledgeVariant {
        document: KnowledgeDocumentId::new(DOCUMENT),
        lang: "en".into(),
        title: "Backups".into(),
        description: String::new(),
        body: "Backups are kept for thirty days.".into(),
        front_matter: serde_json::Map::new(),
        properties: std::collections::BTreeMap::new(),
        content_hash: ContentHash::try_new("ab".repeat(32)).unwrap(),
        revision,
        updated_by: Some(UserId::new("owner")),
        created_at: at,
        updated_at: at,
    }
}

fn read() -> KnowledgeDocumentRead {
    KnowledgeDocumentRead {
        document: document(),
        variant: variant(CURRENT_REVISION),
        variants: Vec::new(),
        level: KnowledgeLevel::Write,
    }
}

fn panel(target: &KnowledgeTarget) -> KnowledgeAccessPanel {
    KnowledgeAccessPanel {
        space: KnowledgeSpaceId::new(SPACE),
        document: match target {
            KnowledgeTarget::Document(id) => Some(id.clone()),
            KnowledgeTarget::Space(_) => None,
        },
        inherit_access: true,
        own: Vec::new(),
        inherited: Vec::new(),
        effective: Vec::new(),
        caller_level: Some(KnowledgeLevel::Manage),
    }
}

pub fn asset(inline: bool, mimetype: &str) -> KnowledgeAssetView {
    KnowledgeAssetView {
        id: KnowledgeAssetId::new(ASSET),
        document: KnowledgeDocumentId::new(DOCUMENT),
        name: "diagram.png".into(),
        mimetype: mimetype.into(),
        size_bytes: 3,
        sha256: "abc".into(),
        inline,
        created_by: UserId::new("owner"),
        created_at: Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap(),
    }
}

#[async_trait]
impl KnowledgeBackend for TestBackend {
    async fn tree(
        &self,
        caller: &KnowledgeRequestCaller,
        lang: Option<&str>,
    ) -> KnowledgeResult<KnowledgeTree> {
        self.enter("tree", caller)?;
        Ok(KnowledgeTree {
            spaces: vec![KnowledgeTreeSpace {
                space: space(),
                level: Some(KnowledgeLevel::Read),
                documents: vec![KnowledgeTreeEntry {
                    document: document(),
                    title: "Backups".into(),
                    lang: lang.unwrap_or("en").into(),
                    langs: vec!["en".into()],
                    level: KnowledgeLevel::Read,
                }],
            }],
        })
    }

    async fn create_space(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &NewKnowledgeSpace,
    ) -> KnowledgeResult<KnowledgeSpace> {
        self.enter("create_space", caller)?;
        Ok(space())
    }

    async fn edit_space(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeSpaceId,
        _: &KnowledgeSpaceEdit,
    ) -> KnowledgeResult<KnowledgeSpace> {
        self.enter("edit_space", caller)?;
        Ok(space())
    }

    async fn create_document(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeCreate,
    ) -> KnowledgeResult<KnowledgeDocumentRead> {
        self.enter("create_document", caller)?;
        Ok(read())
    }

    async fn read_document(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeDocumentId,
        _: Option<&str>,
    ) -> KnowledgeResult<KnowledgeDocumentRead> {
        self.enter("read_document", caller)?;
        Ok(read())
    }

    async fn list_variants(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeDocumentId,
    ) -> KnowledgeResult<Vec<KnowledgeVariantSummary>> {
        self.enter("list_variants", caller)?;
        Ok(Vec::new())
    }

    async fn save_variant(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeDocumentId,
        _: &str,
        save: &KnowledgeSave,
    ) -> KnowledgeResult<KnowledgeVariant> {
        self.enter("save_variant", caller)?;
        match save.expected_revision {
            Some(expected) if expected != CURRENT_REVISION => Err(
                KnowledgeFailure::RevisionConflict(KnowledgeRevisionConflict {
                    expected,
                    current: CURRENT_REVISION,
                }),
            ),
            _ => Ok(variant(CURRENT_REVISION + 1)),
        }
    }

    async fn list_revisions(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeDocumentId,
        _: &str,
    ) -> KnowledgeResult<Vec<KnowledgeRevision>> {
        self.enter("list_revisions", caller)?;
        Ok(Vec::new())
    }

    async fn move_document(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeDocumentId,
        _: &KnowledgeDocumentMove,
    ) -> KnowledgeResult<KnowledgeDocument> {
        self.enter("move_document", caller)?;
        Ok(document())
    }

    async fn trash_document(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeDocumentId,
    ) -> KnowledgeResult<KnowledgeDocument> {
        self.enter("trash_document", caller)?;
        Ok(KnowledgeDocument {
            trashed_at: Some(Utc::now()),
            ..document()
        })
    }

    async fn restore_document(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeDocumentId,
    ) -> KnowledgeResult<KnowledgeDocument> {
        self.enter("restore_document", caller)?;
        Ok(document())
    }

    async fn access(
        &self,
        caller: &KnowledgeRequestCaller,
        target: &KnowledgeTarget,
    ) -> KnowledgeResult<KnowledgeAccessPanel> {
        self.enter("access", caller)?;
        Ok(panel(target))
    }

    async fn set_grants(
        &self,
        caller: &KnowledgeRequestCaller,
        target: &KnowledgeTarget,
        _: &[KnowledgeGrantChange],
    ) -> KnowledgeResult<KnowledgeAccessPanel> {
        self.enter("set_grants", caller)?;
        Ok(panel(target))
    }

    async fn set_inherit(
        &self,
        caller: &KnowledgeRequestCaller,
        document: &KnowledgeDocumentId,
        change: KnowledgeInheritChange,
    ) -> KnowledgeResult<KnowledgeAccessPanel> {
        self.enter("set_inherit", caller)?;
        let mut panel = panel(&KnowledgeTarget::Document(document.clone()));
        panel.inherit_access = change.inherit;
        Ok(panel)
    }

    async fn people(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &str,
        _: Option<u32>,
    ) -> KnowledgeResult<Vec<KnowledgePerson>> {
        self.enter("people", caller)?;
        Ok(Vec::new())
    }

    async fn search(
        &self,
        caller: &KnowledgeRequestCaller,
        query: &KnowledgeSearchQuery,
    ) -> KnowledgeResult<KnowledgeSearchResults> {
        self.enter("search", caller)?;
        if query.query.trim().is_empty() {
            return Err(KnowledgeFailure::EmptyQuery);
        }
        Ok(KnowledgeSearchResults {
            hits: Vec::new(),
            mode: KnowledgeSearchMode::Hybrid,
        })
    }

    async fn answer(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeQuestion,
    ) -> KnowledgeResult<KnowledgeAnswer> {
        self.enter("answer", caller)?;
        Ok(KnowledgeAnswer::NotFound {
            searched: Vec::new(),
        })
    }

    async fn list_assets(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeDocumentId,
    ) -> KnowledgeResult<KnowledgeAssetList> {
        self.enter("list_assets", caller)?;
        Ok(KnowledgeAssetList {
            assets: vec![asset(true, "image/png")],
        })
    }

    async fn upload_asset(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeDocumentId,
        upload: KnowledgeUpload,
    ) -> KnowledgeResult<KnowledgeAssetUploaded> {
        self.enter("upload_asset", caller)?;
        let mut view = asset(false, "application/pdf");
        view.name = upload.name;
        view.size_bytes = i64::try_from(upload.bytes.len()).unwrap();
        Ok(KnowledgeAssetUploaded {
            asset: view,
            deduplicated: false,
        })
    }

    async fn open_asset(
        &self,
        caller: &KnowledgeRequestCaller,
        _: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetBytes> {
        self.enter("open_asset", caller)?;
        Ok(KnowledgeAssetBytes {
            asset: asset(false, "text/html"),
            bytes: b"<p>".to_vec(),
        })
    }

    async fn open_linked_asset(
        &self,
        wanted: &KnowledgeAssetId,
    ) -> KnowledgeResult<KnowledgeAssetStream> {
        if wanted.as_str() != ASSET {
            return Err(KnowledgeFailure::NotFound);
        }
        Ok(KnowledgeAssetStream::whole(KnowledgeAssetBytes {
            asset: asset(false, "text/html"),
            bytes: b"<p>".to_vec(),
        }))
    }

    async fn console(&self, caller: &KnowledgeRequestCaller) -> KnowledgeResult<KnowledgeConsole> {
        self.enter("console", caller)?;
        Ok(KnowledgeConsole {
            spaces: 1,
            documents: 1,
            variants: 1,
            chunks: 4,
            assets: 1,
            pending_index: 0,
            failed_index: 0,
            vectors: KnowledgeVectorState::ExtensionMissing,
            last_indexed_at: None,
        })
    }

    async fn reindex(
        &self,
        caller: &KnowledgeRequestCaller,
    ) -> KnowledgeResult<KnowledgeReindexQueued> {
        self.enter("reindex", caller)?;
        Ok(KnowledgeReindexQueued { queued: 1 })
    }
}
