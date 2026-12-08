//! The sources counts over the facts a non-admin caller may see: facts
//! added per week by origin, per source kind, and the facts waiting for a
//! person, counted from the caller's visible facts with the scan the
//! overview uses, so no count reveals a fact in a scope the caller cannot
//! see. Capture results are not tied to a visible fact and are left out.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_models::brain::views::SourceWeek;
use systemprompt_models::brain::{BrainFact, FactStatus, SourceClass};

use super::sources::week_start;
use super::{BrainCaller, BrainService};
use crate::error::BrainResult;
use crate::models::FactFilter;
use crate::repository::SourceKindCounts;

const VISIBLE_SCAN: usize = 10_000;

/// Fact counts behind the sources view.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VisibleSourceCounts {
    pub by_week: Vec<SourceWeek>,
    pub kinds: Vec<SourceKindCounts>,
    pub waiting: i64,
}

fn add_week(weeks: &mut Vec<SourceWeek>, fact: &BrainFact) {
    let start = week_start(fact.created_at).date_naive();
    let index = weeks
        .iter()
        .position(|week| week.start == start)
        .unwrap_or_else(|| {
            weeks.push(SourceWeek {
                start,
                entered: 0,
                document: 0,
                feed: 0,
                agent: 0,
            });
            weeks.len() - 1
        });
    let week = &mut weeks[index];
    match fact.source.class() {
        SourceClass::EnteredBy => week.entered += 1,
        SourceClass::Document | SourceClass::Comment => week.document += 1,
        SourceClass::External | SourceClass::Aggregate => week.feed += 1,
        SourceClass::Session | SourceClass::Run => week.agent += 1,
    }
}

fn add_kind(kinds: &mut Vec<SourceKindCounts>, fact: &BrainFact, week: DateTime<Utc>) {
    let source_kind = fact.source.class().as_str();
    let index = kinds
        .iter()
        .position(|row| row.source_kind == source_kind)
        .unwrap_or_else(|| {
            kinds.push(SourceKindCounts {
                source_kind: source_kind.to_owned(),
                added: 0,
                added_week: 0,
                confirmed: 0,
                last_added: None,
            });
            kinds.len() - 1
        });
    let row = &mut kinds[index];
    row.added += 1;
    if fact.created_at >= week {
        row.added_week += 1;
    }
    if fact.status == FactStatus::Confirmed || fact.confirmed_at.is_some() {
        row.confirmed += 1;
    }
    row.last_added = row.last_added.max(Some(fact.created_at));
}

#[must_use]
pub fn count_visible_sources(
    facts: &[BrainFact],
    since: DateTime<Utc>,
    week: DateTime<Utc>,
) -> VisibleSourceCounts {
    let mut counts = VisibleSourceCounts::default();
    for fact in facts {
        if fact.status == FactStatus::Proposed {
            counts.waiting += 1;
        }
        if fact.created_at < since {
            continue;
        }
        add_week(&mut counts.by_week, fact);
        add_kind(&mut counts.kinds, fact, week);
    }
    counts.by_week.sort_by_key(|row| row.start);
    counts
        .kinds
        .sort_by(|a, b| a.source_kind.cmp(&b.source_kind));
    counts
}

impl BrainService {
    pub(super) async fn visible_source_counts(
        &self,
        caller: &BrainCaller,
        since: DateTime<Utc>,
        week: DateTime<Utc>,
    ) -> BrainResult<VisibleSourceCounts> {
        let mut facts = Vec::new();
        let mut filter = FactFilter::new();
        loop {
            let page = self.search(caller, &filter).await?;
            facts.extend(page.facts);
            match page.next {
                Some(next) if facts.len() < VISIBLE_SCAN => filter.after = Some(next),
                _ => break,
            }
        }
        Ok(count_visible_sources(&facts, since, week))
    }
}
