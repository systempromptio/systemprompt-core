//! The overview and the declarations. An admin reads the store-wide kind
//! health and recall totals; anyone else reads the health of the kinds they
//! can see at least one fact of, their own recall totals and no proposal
//! count. The declared kinds and topics are readable by every caller.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{Duration, Utc};
use systemprompt_models::brain::views::{
    BrainOverview, KindFieldView, KindHealth, KindView, OverviewScope, StatusCounts, TopicView,
};

use super::{BrainCaller, BrainService};
use crate::error::BrainResult;
use crate::models::FactFilter;
use crate::repository::KindHealthRow;

const RECENT_DAYS: i64 = 30;

impl BrainService {
    pub async fn overview(&self, caller: &BrainCaller) -> BrainResult<BrainOverview> {
        let declared = self.declared.load().await?;
        let rows = self.repos.facts.list_kind_health().await?;
        let since = Utc::now() - Duration::days(RECENT_DAYS);
        let personal_facts = self.repos.facts.count_personal(&caller.user_id).await?;
        let admin = caller.is_admin();
        let rows = if admin {
            rows
        } else {
            self.kinds_seen(caller, rows).await?
        };
        let recalls = self
            .repos
            .recalls
            .get_totals_since((!admin).then_some(&caller.user_id), since)
            .await?;
        let open_proposals = if admin {
            Some(self.repos.proposals.count_open().await?)
        } else {
            None
        };
        let totals = rows
            .iter()
            .fold(StatusCounts::default(), |sum, row| sum.plus(row.counts));
        let open_disputes = rows.iter().map(|row| row.open_disputes).sum();
        let kinds = rows
            .into_iter()
            .map(|row| KindHealth {
                description: declared
                    .kind(&row.kind)
                    .and_then(|kind| kind.description.clone()),
                kind: row.kind,
                live: row.counts.live(),
                counts: row.counts,
                review_due: row.review_due,
                injected: row.injected,
                cited: row.cited,
                corrected: row.corrected,
                cited_rate: row.cited_rate,
                corrected_rate: row.corrected_rate,
                open_disputes: row.open_disputes,
            })
            .collect();
        Ok(BrainOverview {
            scope: if admin {
                OverviewScope::Global
            } else {
                OverviewScope::Caller
            },
            totals,
            kinds,
            personal_facts,
            open_proposals,
            is_admin: admin,
            open_disputes,
            recalls_30d: recalls.recalls,
            injected_30d: recalls.injected,
        })
    }

    async fn kinds_seen(
        &self,
        caller: &BrainCaller,
        rows: Vec<KindHealthRow>,
    ) -> BrainResult<Vec<KindHealthRow>> {
        let mut seen = Vec::with_capacity(rows.len());
        for row in rows {
            let filter = FactFilter::new().with_kind(row.kind.clone()).with_limit(1);
            if !self.search(caller, &filter).await?.facts.is_empty() {
                seen.push(row);
            }
        }
        Ok(seen)
    }

    pub async fn kinds(&self) -> BrainResult<Vec<KindView>> {
        let declared = self.declared.load().await?;
        Ok(declared
            .kinds
            .iter()
            .map(|kind| KindView {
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
            })
            .collect())
    }

    pub async fn topics(&self) -> BrainResult<Vec<TopicView>> {
        let declared = self.declared.load().await?;
        Ok(declared
            .topics
            .iter()
            .map(|topic| TopicView {
                id: topic.id.clone(),
                name: topic.name.clone(),
                description: topic.description.clone(),
                audience: topic.audience.iter().map(ToString::to_string).collect(),
            })
            .collect())
    }
}
