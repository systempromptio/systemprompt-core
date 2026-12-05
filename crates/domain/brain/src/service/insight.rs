//! The overview and the declarations. An admin reads the store-wide kind
//! health and recall totals; anyone else reads kind health counted over the
//! facts they can see (status counts, review due and open disputes, read in
//! visible pages up to `VISIBLE_SCAN` facts, with no store-wide recall usage
//! per kind). Each count is the one `v_brain_kind_health` takes over the
//! visible set: review due is a confirmed fact past its review date, and
//! every open dispute on a visible fact counts whatever the fact's status,
//! read for a page at once, their own recall totals and no proposal count. The
//! declared kinds and topics are readable by every caller.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Duration, Utc};
use systemprompt_identifiers::BrainFactId;
use systemprompt_models::brain::views::{
    BrainOverview, KindFieldView, KindHealth, KindView, OverviewScope, StatusCounts, TopicView,
};
use systemprompt_models::brain::{BrainFact, FactStatus};

use super::{BrainCaller, BrainService};
use crate::error::BrainResult;
use crate::models::FactFilter;
use crate::repository::{DisputeRepository, KindHealthRow};

const RECENT_DAYS: i64 = 30;
const VISIBLE_SCAN: usize = 10_000;

impl BrainService {
    pub async fn overview(&self, caller: &BrainCaller) -> BrainResult<BrainOverview> {
        let declared = self.declared.load().await?;
        let since = Utc::now() - Duration::days(RECENT_DAYS);
        let personal_facts = self.repos.facts.count_personal(&caller.user_id).await?;
        let admin = caller.is_admin();
        let rows = if admin {
            self.repos.facts.list_kind_health().await?
        } else {
            self.visible_health(caller).await?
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

    async fn visible_health(&self, caller: &BrainCaller) -> BrainResult<Vec<KindHealthRow>> {
        let now = Utc::now();
        let mut rows: Vec<KindHealthRow> = Vec::new();
        let mut filter = FactFilter::new();
        let mut read = 0;
        loop {
            let page = self.search(caller, &filter).await?;
            read += page.facts.len();
            let ids: Vec<BrainFactId> = page.facts.iter().map(|fact| fact.id.clone()).collect();
            let disputes = DisputeRepository::open_counts_for(self.repos.read_pool(), &ids).await?;
            for fact in &page.facts {
                let open_disputes = disputes.get(&fact.id).copied().unwrap_or(0);
                count_fact(&mut rows, fact, now, open_disputes);
            }
            match page.next {
                Some(next) if read < VISIBLE_SCAN => filter.after = Some(next),
                _ => break,
            }
        }
        rows.sort_by(|a, b| a.kind.as_str().cmp(b.kind.as_str()));
        Ok(rows)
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

fn count_fact(
    rows: &mut Vec<KindHealthRow>,
    fact: &BrainFact,
    now: DateTime<Utc>,
    open_disputes: i64,
) {
    let found = rows.iter().position(|row| row.kind == fact.kind);
    let index = found.unwrap_or_else(|| {
        rows.push(KindHealthRow {
            kind: fact.kind.clone(),
            counts: StatusCounts::default(),
            review_due: 0,
            injected: 0,
            cited: 0,
            corrected: 0,
            cited_rate: None,
            corrected_rate: None,
            open_disputes: 0,
        });
        rows.len() - 1
    });
    let row = &mut rows[index];
    row.counts.add(fact.status, 1);
    if fact.status == FactStatus::Confirmed && fact.is_review_due(now) {
        row.review_due += 1;
    }
    row.open_disputes += open_disputes;
}
