//! Documents and their language variants: create, read, save, move, trash.
//!
//! Creating needs write access where the document goes: on its parent, or on
//! the space for a top-level one. The first variant is checked against the
//! space before the document is created, so a refused variant leaves nothing
//! behind. A read returns the variant asked for, else the one in the space's
//! default language, else the first. A save that names the revision it read
//! is refused with the revision the variant is really at when it moved on.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::KnowledgeDocumentId;
use systemprompt_knowledge::access::KnowledgeCaller;
use systemprompt_knowledge::properties::check_variant;
use systemprompt_knowledge::repository::VariantSave;
use systemprompt_models::knowledge::exchange::{
    KnowledgeCreate, KnowledgeDocumentRead, KnowledgeRevisionConflict, KnowledgeSave,
    KnowledgeVariantSummary,
};
use systemprompt_models::knowledge::{
    KnowledgeDocument, KnowledgeDocumentMove, KnowledgeLevel, KnowledgeRevision, KnowledgeVariant,
};

use super::KnowledgeStoreBackend;
use crate::backend::{KnowledgeFailure, KnowledgeResult};

impl KnowledgeStoreBackend {
    pub(super) async fn add_document(
        &self,
        caller: &KnowledgeCaller,
        create: &KnowledgeCreate,
    ) -> KnowledgeResult<KnowledgeDocumentRead> {
        let target = &create.document;
        let space = self
            .repo
            .find_space(&target.space)
            .await?
            .ok_or(KnowledgeFailure::NotFound)?;
        match &target.parent {
            Some(parent) => {
                self.document_level(caller, parent, KnowledgeLevel::Write)
                    .await
            },
            None => {
                self.space_level(caller, &space.id, KnowledgeLevel::Write)
                    .await
            },
        }?;
        check_variant(&space, &create.lang, &create.variant)?;
        let document = self.repo.insert_document(target, &caller.user).await?;
        self.repo
            .write_variant(&document.id, &create.lang, &create.variant, &caller.user)
            .await?;
        self.open_document(caller, &document.id, Some(&create.lang))
            .await
    }

    pub(super) async fn open_document(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
        lang: Option<&str>,
    ) -> KnowledgeResult<KnowledgeDocumentRead> {
        let level = self
            .document_level(caller, document, KnowledgeLevel::Read)
            .await?;
        let node = self
            .repo
            .find_document(document)
            .await?
            .ok_or(KnowledgeFailure::NotFound)?;
        let space = self
            .repo
            .find_space(&node.space)
            .await?
            .ok_or(KnowledgeFailure::NotFound)?;
        let variants = self.repo.list_variants(document).await?;
        let chosen = lang
            .and_then(|lang| variants.iter().find(|v| v.lang == lang))
            .or_else(|| variants.iter().find(|v| v.lang == space.default_lang))
            .or_else(|| variants.first())
            .cloned()
            .ok_or(KnowledgeFailure::NotFound)?;
        Ok(KnowledgeDocumentRead {
            document: node,
            variants: variants.iter().map(summary).collect(),
            variant: chosen,
            level,
        })
    }

    pub(super) async fn variant_summaries(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
    ) -> KnowledgeResult<Vec<KnowledgeVariantSummary>> {
        self.document_level(caller, document, KnowledgeLevel::Read)
            .await?;
        let variants = self.repo.list_variants(document).await?;
        Ok(variants.iter().map(summary).collect())
    }

    pub(super) async fn write_variant(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
        lang: &str,
        save: &KnowledgeSave,
    ) -> KnowledgeResult<KnowledgeVariant> {
        self.document_level(caller, document, KnowledgeLevel::Write)
            .await?;
        match self
            .repo
            .save_variant(document, lang, save, &caller.user)
            .await?
        {
            VariantSave::Saved(variant) => Ok(*variant),
            VariantSave::Conflict { expected, current } => Err(KnowledgeFailure::RevisionConflict(
                KnowledgeRevisionConflict { expected, current },
            )),
        }
    }

    pub(super) async fn revisions(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
        lang: &str,
    ) -> KnowledgeResult<Vec<KnowledgeRevision>> {
        self.document_level(caller, document, KnowledgeLevel::Read)
            .await?;
        Ok(self.repo.list_revisions(document, lang).await?)
    }

    pub(super) async fn relocate(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
        to: &KnowledgeDocumentMove,
    ) -> KnowledgeResult<KnowledgeDocument> {
        self.document_level(caller, document, KnowledgeLevel::Write)
            .await?;
        if let Some(parent) = &to.parent {
            self.document_level(caller, parent, KnowledgeLevel::Write)
                .await?;
        } else {
            let node = self
                .repo
                .find_document(document)
                .await?
                .ok_or(KnowledgeFailure::NotFound)?;
            self.space_level(caller, &node.space, KnowledgeLevel::Write)
                .await?;
        }
        Ok(self.repo.move_document(document, to).await?)
    }

    pub(super) async fn set_trashed(
        &self,
        caller: &KnowledgeCaller,
        document: &KnowledgeDocumentId,
        trash: bool,
    ) -> KnowledgeResult<KnowledgeDocument> {
        self.document_level(caller, document, KnowledgeLevel::Write)
            .await?;
        Ok(if trash {
            self.repo.trash_document(document).await?
        } else {
            self.repo.restore_document(document).await?
        })
    }
}

fn summary(variant: &KnowledgeVariant) -> KnowledgeVariantSummary {
    KnowledgeVariantSummary {
        lang: variant.lang.clone(),
        title: variant.title.clone(),
        revision: variant.revision,
        updated_by: variant.updated_by.clone(),
        updated_at: variant.updated_at,
    }
}
