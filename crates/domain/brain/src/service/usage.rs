//! The usage stats over a window of days. An admin reads every principal's
//! recalls; anyone else reads only their own, whatever the grouping, so the
//! principal and agent rows across other people are an admin's alone. Kind
//! and topic rows count the facts the recalls injected (a fact under two
//! topics counts in both) and carry no held-back count, which a receipt
//! records only per reason; a topic row is labelled with the declared topic
//! name. A second dimension (`then`, a kind or topic under a principal or
//! agent grouping) adds one cell per pair, with the topic's declared name.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{Duration, Utc};
use systemprompt_models::brain::WithheldReason;
use systemprompt_models::brain::usage_views::share;
use systemprompt_models::brain::views::{BrainStats, StatsBy, WithheldCount};

use super::{BrainCaller, BrainService};
use crate::error::BrainResult;
use crate::repository::STATS_ALL;

#[must_use]
pub fn withheld_counts(raw: Vec<(String, i64)>) -> Vec<WithheldCount> {
    raw.into_iter()
        .filter_map(|(reason, count)| {
            let reason: WithheldReason =
                serde_json::from_value(serde_json::Value::String(reason)).ok()?;
            Some(WithheldCount {
                reason,
                count: u32::try_from(count.max(0)).unwrap_or(u32::MAX),
            })
        })
        .collect()
}

impl BrainService {
    pub async fn stats(
        &self,
        caller: &BrainCaller,
        by: StatsBy,
        then: Option<StatsBy>,
        days: u32,
    ) -> BrainResult<BrainStats> {
        let since = Utc::now() - Duration::days(i64::from(days));
        let principal = (!caller.is_admin()).then_some(&caller.user_id);
        let recalls = &self.repos.recalls;
        let totals = recalls
            .list_receipt_stats(STATS_ALL, principal, since)
            .await?
            .into_iter()
            .next()
            .unwrap_or_default();
        let mut rows = if by.groups_facts() {
            recalls.list_fact_stats(by, principal, since).await?
        } else {
            recalls
                .list_receipt_stats(by.as_str(), principal, since)
                .await?
        };
        let mut cells = match then {
            Some(then) => recalls.list_cell_stats(by, then, principal, since).await?,
            None => Vec::new(),
        };
        if then == Some(StatsBy::Topic) {
            let declared = self.declared.load().await?;
            for cell in &mut cells {
                if let Some(topic) = declared
                    .topics
                    .iter()
                    .find(|topic| topic.id.as_str() == cell.then_key)
                {
                    cell.then_label.clone_from(&topic.name);
                }
            }
        }
        if by == StatsBy::Topic {
            let declared = self.declared.load().await?;
            for row in &mut rows {
                if let Some(topic) = declared
                    .topics
                    .iter()
                    .find(|topic| topic.id.as_str() == row.key)
                {
                    row.label.clone_from(&topic.name);
                }
            }
        }
        let withheld = withheld_counts(recalls.list_withheld_since(principal, since).await?);
        Ok(BrainStats {
            given: totals.given,
            held: totals.held,
            cited_rate: share(totals.cited, totals.given),
            corrected_rate: share(totals.corrected, totals.given),
            rows,
            withheld,
            cells,
        })
    }
}
