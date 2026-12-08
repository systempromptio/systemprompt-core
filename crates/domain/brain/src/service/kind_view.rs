//! One declared kind as `GET /api/v1/brain/kinds` answers it: its fields and
//! topics, the base importance weight `importance.yaml` declares for it and the
//! per-reply cap `retrieval.yaml` declares for it, each `None` when the kind is
//! not named there.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::brain::views::{KindFieldView, KindView};
use systemprompt_models::brain::{ImportanceConfig, KindDecl, RetrievalDoc};

#[must_use]
pub fn kind_view(
    kind: &KindDecl,
    importance: &ImportanceConfig,
    retrieval: &RetrievalDoc,
) -> KindView {
    KindView {
        kind: kind.kind.clone(),
        subject: kind.subject.clone(),
        description: kind.description.clone(),
        fields: kind
            .fields
            .iter()
            .map(|(name, field)| KindFieldView {
                name: name.clone(),
                field_type: field.field_type,
                required: field.required,
            })
            .collect(),
        topics: kind.topics.clone(),
        review_after_days: kind.review_after_days,
        weight: importance.base.kind_weight.get(&kind.kind).copied(),
        quota: retrieval.quotas.get(&kind.kind).copied(),
    }
}
