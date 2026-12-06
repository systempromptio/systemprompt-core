//! Reading documents: revisions, bytes, projections, previews and search.
//!
//! A projection is returned id-addressed: every node carries its stable id,
//! with the codec path in its `path` attribute. A projection of the head
//! (no revision named) of a document whose live session this replica holds
//! is the live session's content, named by the ids its blocks carry there,
//! and answered with the session's base revision.
//!
//! Search reads visibility-filtered pages and drops hits the authorization
//! hook hides, reading further pages (at most `SEARCH_PAGES`) until `limit`
//! visible results are found or the matches run out.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{DocumentId, DocumentRevisionId, TraceId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{DocumentAction, Projection};
use systemprompt_traits::StoredFileRead;

use super::held_writes::Decision;
use super::support::blocking;
use super::{DocumentService, HistoryPage, SearchResult, StreamRequest};
use crate::documents::error::DocumentsError;
use crate::documents::models::{Document, DocumentRevision};
use crate::documents::repository::{SearchPage, SearchQuery};

const SEARCH_PAGES: usize = 8;

impl DocumentService {
    pub(super) async fn authorized_document(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        action: DocumentAction,
        trace: &TraceId,
    ) -> Result<Document, DocumentsError> {
        self.decide_document(who, document, (action, Decision::Audited), trace)
            .await
    }

    pub(super) async fn load_document(
        &self,
        document: &DocumentId,
    ) -> Result<Document, DocumentsError> {
        self.repos
            .documents
            .find_including_trashed(document)
            .await?
            .filter(|d| d.trashed_at.is_none())
            .ok_or_else(|| DocumentsError::not_found("document", document))
    }

    pub(super) async fn resolve_revision(
        &self,
        document: &Document,
        revision: Option<&DocumentRevisionId>,
    ) -> Result<DocumentRevision, DocumentsError> {
        if let Some(id) = revision {
            return self
                .repos
                .revisions
                .find(id)
                .await?
                .filter(|r| r.document_id == document.id && r.landed_at.is_some())
                .ok_or_else(|| DocumentsError::not_found("revision", id));
        }
        self.repos
            .revisions
            .head(&document.id)
            .await?
            .ok_or_else(|| DocumentsError::not_found("head revision of document", &document.id))
    }

    pub(super) async fn proposed_revision(
        &self,
        document: &Document,
        id: &DocumentRevisionId,
    ) -> Result<DocumentRevision, DocumentsError> {
        self.repos
            .revisions
            .find(id)
            .await?
            .filter(|r| r.document_id == document.id)
            .ok_or_else(|| DocumentsError::not_found("revision", id))
    }

    pub async fn history(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        page: HistoryPage,
        trace: &TraceId,
    ) -> Result<Vec<DocumentRevision>, DocumentsError> {
        self.authorized_document(who, document, DocumentAction::View, trace)
            .await?;
        Ok(self
            .repos
            .revisions
            .list(document, page.limit, page.before)
            .await?)
    }

    pub async fn revision(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        revision: &DocumentRevisionId,
        trace: &TraceId,
    ) -> Result<DocumentRevision, DocumentsError> {
        let document = self
            .authorized_document(who, document, DocumentAction::View, trace)
            .await?;
        self.resolve_revision(&document, Some(revision)).await
    }

    pub async fn read_bytes(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        revision: Option<&DocumentRevisionId>,
        trace: &TraceId,
    ) -> Result<(DocumentRevision, Vec<u8>), DocumentsError> {
        let (_, revision, bytes) = self.read(who, document, revision, trace).await?;
        Ok((revision, bytes))
    }

    pub(super) async fn read(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        revision: Option<&DocumentRevisionId>,
        trace: &TraceId,
    ) -> Result<(Document, DocumentRevision, Vec<u8>), DocumentsError> {
        let document = self
            .authorized_document(who, document, DocumentAction::View, trace)
            .await?;
        let revision = self.resolve_revision(&document, revision).await?;
        let bytes = self.revision_bytes(&revision).await?;
        Ok((document, revision, bytes))
    }

    pub async fn open_stream(
        &self,
        who: &AuthenticatedUser,
        request: StreamRequest<'_>,
        trace: &TraceId,
    ) -> Result<(DocumentRevision, StoredFileRead), DocumentsError> {
        let document = self
            .authorized_document(who, request.document, DocumentAction::View, trace)
            .await?;
        let revision = self.resolve_revision(&document, request.revision).await?;
        let read = self
            .blobs
            .open(&revision.content_sha256, request.range)
            .await?;
        Ok((revision, read))
    }

    pub async fn project(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        revision: Option<&DocumentRevisionId>,
        trace: &TraceId,
    ) -> Result<(DocumentRevision, Projection), DocumentsError> {
        let document = self
            .authorized_document(who, document, DocumentAction::View, trace)
            .await?;
        #[cfg(feature = "collab")]
        if revision.is_none()
            && let Some(live) = self.live_projection(&document).await?
        {
            return Ok(live);
        }
        let revision = self.resolve_revision(&document, revision).await?;
        let projected = self.projected(&document, &revision).await?;
        Ok((revision, projected.ids))
    }

    pub async fn revision_size(
        &self,
        revision: &DocumentRevision,
    ) -> Result<Option<i64>, DocumentsError> {
        Ok(self
            .repos
            .blobs
            .find(&revision.content_sha256)
            .await?
            .map(|blob| blob.size_bytes))
    }

    pub async fn preview_html(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        revision: Option<&DocumentRevisionId>,
        trace: &TraceId,
    ) -> Result<(DocumentRevision, String), DocumentsError> {
        let (document, revision, bytes) = self.read(who, document, revision, trace).await?;
        let codec = self.codec(document.format)?;
        let html = blocking(move || Ok(codec.preview_html(&bytes)?)).await?;
        Ok((revision, html))
    }

    pub async fn plain_text(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        revision: Option<&DocumentRevisionId>,
        trace: &TraceId,
    ) -> Result<(DocumentRevision, String), DocumentsError> {
        let (document, revision, bytes) = self.read(who, document, revision, trace).await?;
        let text = self.plain_text_of(document.format, bytes).await?;
        Ok((revision, text))
    }

    pub async fn search(
        &self,
        who: &AuthenticatedUser,
        query: &str,
        limit: i64,
        trace: &TraceId,
    ) -> Result<Vec<SearchResult>, DocumentsError> {
        let pairs = self.access.subject_pairs(who).await?;
        let wanted = usize::try_from(limit.max(1)).unwrap_or(usize::MAX);
        let mut page = SearchPage {
            limit: limit.max(1),
            offset: 0,
        };
        let mut found = Vec::new();
        for _ in 0..SEARCH_PAGES {
            let hits = self
                .repos
                .text_index
                .search(
                    SearchQuery {
                        text: query,
                        text_config: &self.config.search.text_config,
                    },
                    &pairs,
                    &who.id,
                    page,
                )
                .await
                .map_err(DocumentsError::from_search)?;
            let fetched = hits.len();
            let (documents, hits): (Vec<_>, Vec<_>) = hits.into_iter().unzip();
            let visible = self.hook_visible(who, documents, trace).await;
            found.extend(hits.into_iter().filter_map(|hit| {
                visible
                    .iter()
                    .find(|d| d.id == hit.document_id)
                    .map(|document| SearchResult {
                        document: document.clone(),
                        hit,
                    })
            }));
            if found.len() >= wanted || i64::try_from(fetched).unwrap_or(i64::MAX) < page.limit {
                break;
            }
            page.offset += page.limit;
        }
        found.truncate(wanted);
        Ok(found)
    }
}
