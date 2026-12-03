//! The tree: every space the caller reaches, each with the documents they read.
//!
//! A space is listed when the caller holds a level on it or reads one of its
//! documents. Its live documents the caller reads are listed parents first,
//! siblings by position; a document whose parent the caller cannot read
//! starts a branch of its own. Each is titled in the language asked for when
//! it has that variant, else in the space's default language, else in its
//! first language.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{BTreeMap, HashMap, HashSet};

use systemprompt_identifiers::KnowledgeDocumentId;
use systemprompt_knowledge::access::KnowledgeCaller;
use systemprompt_knowledge::repository::{ReadableDocument, VariantTitle};
use systemprompt_models::knowledge::exchange::{
    KnowledgeTree, KnowledgeTreeEntry, KnowledgeTreeSpace,
};
use systemprompt_models::knowledge::{KnowledgeDocument, KnowledgeLevel, KnowledgeSpace};

use super::KnowledgeStoreBackend;
use crate::backend::KnowledgeResult;

impl KnowledgeStoreBackend {
    pub(super) async fn read_tree(
        &self,
        caller: &KnowledgeCaller,
        lang: Option<&str>,
    ) -> KnowledgeResult<KnowledgeTree> {
        let readable = self.repo.list_readable(caller).await?;
        let mut spaces = Vec::new();
        for space in self.repo.list_spaces().await? {
            let level = self.repo.find_space_level(&space.id, caller).await?;
            let levels: HashMap<&KnowledgeDocumentId, KnowledgeLevel> = readable
                .iter()
                .filter(|found| found.space == space.id)
                .map(
                    |ReadableDocument {
                         document, level, ..
                     }| (document, *level),
                )
                .collect();
            if level.is_none() && levels.is_empty() {
                continue;
            }
            let documents = self.repo.list_documents(&space.id).await?;
            let titles = self.repo.list_variant_titles(&space.id).await?;
            let entries = entries(&space, &documents, &titles, &levels, lang);
            spaces.push(KnowledgeTreeSpace {
                space,
                level,
                documents: entries,
            });
        }
        Ok(KnowledgeTree { spaces })
    }
}

fn entries(
    space: &KnowledgeSpace,
    documents: &[KnowledgeDocument],
    titles: &[VariantTitle],
    levels: &HashMap<&KnowledgeDocumentId, KnowledgeLevel>,
    lang: Option<&str>,
) -> Vec<KnowledgeTreeEntry> {
    let shown: Vec<&KnowledgeDocument> = documents
        .iter()
        .filter(|document| document.trashed_at.is_none() && levels.contains_key(&document.id))
        .collect();
    let mut by_document: BTreeMap<&KnowledgeDocumentId, Vec<&VariantTitle>> = BTreeMap::new();
    for title in titles {
        by_document.entry(&title.document).or_default().push(title);
    }
    parents_first(&shown)
        .into_iter()
        .filter_map(|document| {
            let level = *levels.get(&document.id)?;
            let variants = by_document.get(&document.id).map_or(&[][..], Vec::as_slice);
            let chosen = pick(variants, lang, &space.default_lang);
            Some(KnowledgeTreeEntry {
                title: chosen.map_or_else(|| document.slug.clone(), |v| v.title.clone()),
                lang: chosen.map_or_else(|| space.default_lang.clone(), |v| v.lang.clone()),
                langs: variants.iter().map(|v| v.lang.clone()).collect(),
                document: document.clone(),
                level,
            })
        })
        .collect()
}

fn pick<'a>(
    variants: &[&'a VariantTitle],
    lang: Option<&str>,
    default_lang: &str,
) -> Option<&'a VariantTitle> {
    lang.and_then(|lang| variants.iter().find(|v| v.lang == lang))
        .or_else(|| variants.iter().find(|v| v.lang == default_lang))
        .or_else(|| variants.first())
        .copied()
}

fn parents_first<'a>(shown: &[&'a KnowledgeDocument]) -> Vec<&'a KnowledgeDocument> {
    let present: HashSet<&KnowledgeDocumentId> =
        shown.iter().map(|document| &document.id).collect();
    let mut children: HashMap<Option<&KnowledgeDocumentId>, Vec<&'a KnowledgeDocument>> =
        HashMap::new();
    for document in shown {
        let parent = document
            .parent
            .as_ref()
            .filter(|parent| present.contains(parent));
        children.entry(parent).or_default().push(document);
    }
    for siblings in children.values_mut() {
        siblings.sort_by(|a, b| (a.position, &a.id).cmp(&(b.position, &b.id)));
    }
    let mut ordered = Vec::with_capacity(shown.len());
    let mut stack: Vec<&KnowledgeDocument> = children
        .get(&None)
        .map(|roots| roots.iter().rev().copied().collect())
        .unwrap_or_default();
    while let Some(document) = stack.pop() {
        ordered.push(document);
        if let Some(below) = children.get(&Some(&document.id)) {
            stack.extend(below.iter().rev().copied());
        }
    }
    ordered
}
