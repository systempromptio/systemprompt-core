//! Where facts come from over a window of weeks: facts added per week by
//! origin (entered by a person; a document or comment; a feed, meaning an
//! external system or an aggregate; an agent, meaning a session or a run),
//! the facts waiting for a person, failed capture reads this week, and one
//! row per source. A capture source's switch is the profile's
//! `capture.sources` (session also needs `capture.session.enabled`); the
//! external and run sources are not capture pathways and are always on.
//! A source lands as confirmed when its auto-confirm rule is `always`
//! (`document` for documents and comments, `others` for the rest), and
//! as a proposal otherwise. An admin reads store-wide counts; anyone else
//! reads counts over the facts they may see and no capture results.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use systemprompt_manifest::profile::{AutoConfirm, BrainCaptureProfile, CaptureSource};
use systemprompt_models::brain::usage_views::share;
use systemprompt_models::brain::views::{BrainSources, SourceLanding, SourceView, SourceWeek};
use systemprompt_models::brain::{BrainEventKind, SourceClass};

use super::{BrainCaller, BrainService};
use crate::error::BrainResult;
use crate::repository::{EventKindRuns, SourceKindCounts};

struct SourceSpec {
    id: &'static str,
    name: &'static str,
    capture: Option<CaptureSource>,
    fact_kinds: &'static [&'static str],
    events: &'static [&'static str],
    document_rule: bool,
}

const SOURCES: [SourceSpec; 6] = [
    SourceSpec {
        id: "document",
        name: "Documents",
        capture: Some(CaptureSource::Document),
        fact_kinds: &["document"],
        events: &[BrainEventKind::REVISION_LANDED],
        document_rule: true,
    },
    SourceSpec {
        id: "comment",
        name: "Comments",
        capture: Some(CaptureSource::Comment),
        fact_kinds: &["comment"],
        events: &[
            BrainEventKind::COMMENT_RESOLVED,
            BrainEventKind::COMMENT_REOPENED,
        ],
        document_rule: true,
    },
    SourceSpec {
        id: "entered",
        name: "Entered by people",
        capture: Some(CaptureSource::Entered),
        fact_kinds: &["entered_by"],
        events: &[BrainEventKind::FACT_ENTERED],
        document_rule: false,
    },
    SourceSpec {
        id: "session",
        name: "Chat sessions",
        capture: Some(CaptureSource::Session),
        fact_kinds: &["session"],
        events: &[BrainEventKind::SESSION_TURN_CLOSED],
        document_rule: false,
    },
    SourceSpec {
        id: "external",
        name: "External feeds",
        capture: None,
        fact_kinds: &["external", "aggregate"],
        events: &[],
        document_rule: false,
    },
    SourceSpec {
        id: "run",
        name: "Agent runs",
        capture: None,
        fact_kinds: &["run"],
        events: &[],
        document_rule: false,
    },
];

/// The sources-view row a fact's origin counts under, and that row's name.
#[must_use]
pub fn source_of(class: SourceClass) -> (&'static str, &'static str) {
    let id = match class {
        SourceClass::Document => "document",
        SourceClass::Comment => "comment",
        SourceClass::EnteredBy => "entered",
        SourceClass::Session => "session",
        SourceClass::External | SourceClass::Aggregate => "external",
        SourceClass::Run => "run",
    };
    let name = SOURCES
        .iter()
        .find(|spec| spec.id == id)
        .map_or(id, |spec| spec.name);
    (id, name)
}

#[must_use]
pub fn week_start(now: DateTime<Utc>) -> DateTime<Utc> {
    let day = now.date_naive();
    let monday = day - Duration::days(i64::from(day.weekday().num_days_from_monday()));
    monday
        .and_hms_opt(0, 0, 0)
        .map_or(now, |start| start.and_utc())
}

#[must_use]
pub fn fill_weeks(first: NaiveDate, weeks: u32, rows: &[SourceWeek]) -> Vec<SourceWeek> {
    (0..weeks)
        .map(|index| {
            let start = first + Duration::weeks(i64::from(index));
            rows.iter()
                .find(|row| row.start == start)
                .copied()
                .unwrap_or(SourceWeek {
                    start,
                    entered: 0,
                    document: 0,
                    feed: 0,
                    agent: 0,
                })
        })
        .collect()
}

#[must_use]
pub const fn lands_as(rule: AutoConfirm) -> SourceLanding {
    match rule {
        AutoConfirm::Always => SourceLanding::Confirmed,
        AutoConfirm::Never | AutoConfirm::ProjectPolicy => SourceLanding::Proposal,
    }
}

fn enabled(capture: &BrainCaptureProfile, source: Option<CaptureSource>) -> bool {
    match source {
        None => true,
        Some(CaptureSource::Session) => capture.session_capture_on(),
        Some(source) => capture.sources.contains(&source),
    }
}

#[must_use]
pub fn source_views(
    capture: &BrainCaptureProfile,
    kinds: &[SourceKindCounts],
    runs: &[EventKindRuns],
) -> Vec<SourceView> {
    SOURCES
        .iter()
        .map(|spec| {
            let mine: Vec<&SourceKindCounts> = kinds
                .iter()
                .filter(|row| spec.fact_kinds.contains(&row.source_kind.as_str()))
                .collect();
            let ran: Vec<&EventKindRuns> = runs
                .iter()
                .filter(|row| spec.events.contains(&row.event_kind.as_str()))
                .collect();
            let added: i64 = mine.iter().map(|row| row.added).sum();
            let confirmed: i64 = mine.iter().map(|row| row.confirmed).sum();
            let last_run = mine
                .iter()
                .filter_map(|row| row.last_added)
                .chain(ran.iter().filter_map(|row| row.last_finished))
                .max();
            let rule = if spec.document_rule {
                capture.auto_confirm.document
            } else {
                capture.auto_confirm.others
            };
            SourceView {
                id: spec.id.to_owned(),
                name: spec.name.to_owned(),
                enabled: enabled(capture, spec.capture),
                lands_as: lands_as(rule),
                added: mine.iter().map(|row| row.added_week).sum(),
                confirmed_rate: share(confirmed, added),
                last_run,
                failed: ran.iter().map(|row| row.failed_week).sum(),
            }
        })
        .collect()
}

impl BrainService {
    pub async fn sources(&self, caller: &BrainCaller, weeks: u32) -> BrainResult<BrainSources> {
        let week = week_start(Utc::now());
        let since = week - Duration::weeks(i64::from(weeks.saturating_sub(1)));
        let facts = &self.repos.facts;
        let (by_week, kinds, runs, waiting) = if caller.is_admin() {
            (
                facts.list_added_by_week(since).await?,
                facts.list_source_kind_counts(since, week).await?,
                facts.list_event_kind_runs(since, week).await?,
                facts.count_waiting().await?,
            )
        } else {
            let seen = self.visible_source_counts(caller, since, week).await?;
            (seen.by_week, seen.kinds, Vec::new(), seen.waiting)
        };
        Ok(BrainSources {
            added_week: kinds.iter().map(|row| row.added_week).sum(),
            waiting,
            failed: runs.iter().map(|row| row.failed_week).sum(),
            weeks: fill_weeks(since.date_naive(), weeks, &by_week),
            sources: source_views(&self.profile.capture, &kinds, &runs),
        })
    }
}
