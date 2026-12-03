//! The mention marks a model holds, and the ones a new revision adds.
//!
//! A landing reports [`new_mentions`] so a notifier can tell each newly
//! named person or agent; a subject already named anywhere in the base
//! revision is not new, wherever it moved.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;

use systemprompt_models::documents::{DocumentMention, MentionSubject};

use super::rich_text::RichText;

#[must_use]
pub fn mentions(model: &RichText) -> Vec<DocumentMention> {
    let mut out = Vec::new();
    collect(model, &mut out);
    out
}

#[must_use]
pub fn new_mentions(base: &RichText, landed: &RichText) -> Vec<DocumentMention> {
    let held: BTreeSet<MentionSubject> = mentions(base).into_iter().map(|m| m.subject).collect();
    let mut seen = BTreeSet::new();
    mentions(landed)
        .into_iter()
        .filter(|mention| !held.contains(&mention.subject) && seen.insert(mention.subject.clone()))
        .collect()
}

fn collect(model: &RichText, into: &mut Vec<DocumentMention>) {
    for block in &model.blocks {
        for mark in &block.marks {
            let Some(Ok(subject)) = mark.kind.mention_subject() else {
                continue;
            };
            let text = block
                .text
                .chars()
                .skip(mark.start)
                .take(mark.end.saturating_sub(mark.start))
                .collect();
            into.push(DocumentMention {
                block_id: block.id.clone(),
                subject,
                text,
            });
        }
        for nested in block.kind.nested() {
            collect(nested, into);
        }
    }
    for part in model.running() {
        collect(part, into);
    }
}
