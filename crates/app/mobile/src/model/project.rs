//! The model into views: the session list and one session whole.
//!
//! Pure and cheap enough to call on every change; it reads only the model.
//! The turns and their blocks are built in `turns`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;

use systemprompt_models::session::{Message, MessageWithParts, PartBody, SessionId, Usage};

use super::reports::{background, count, reports};
use super::state::{PairedModel, PairedOutcome, SessionRecord};
use super::turns;
use super::view::{
    PairedCache, PairedContext, PairedCounts, PairedRow, PairedSession, PairedStatus, PairedTokens,
    PairedUsage,
};
use super::view_cards::{PairedBlock, PairedQuestionStatus};

const MICRODOLLARS: f64 = 1_000_000.0;

impl PairedModel {
    #[must_use]
    pub fn sessions(&self) -> Vec<PairedRow> {
        let mut rows: Vec<PairedRow> = self
            .sessions
            .iter()
            .filter(|record| {
                record.session.parent_id.is_none() && record.session.archived_at.is_none()
            })
            .map(|record| self.row(record))
            .collect();
        rows.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| b.id.cmp(&a.id)));
        rows
    }

    #[must_use]
    pub fn session(&self, id: &SessionId) -> Option<PairedSession> {
        let record = self.record(id)?;
        let reports = reports(record);
        let turns = turns::build(self, record, &reports);
        let needs = turns
            .iter()
            .flat_map(|turn| turn.blocks.iter())
            .filter(|block| blocking(block))
            .cloned()
            .collect();
        let mut children: Vec<PairedRow> = self
            .sessions
            .iter()
            .filter(|child| child.session.parent_id.as_ref() == Some(id))
            .map(|child| self.row(child))
            .collect();
        children.sort_by_key(|child| child.updated);
        Some(PairedSession {
            row: self.row(record),
            turns,
            background: background(record, &reports),
            needs,
            children,
            info: self.usage(record),
        })
    }

    pub(crate) fn row(&self, record: &SessionRecord) -> PairedRow {
        let family = self.descendants(&record.session.id);
        let waiting = self
            .permissions
            .iter()
            .any(|held| family.contains(&held.ask.session_id) && held.reply.is_none())
            || self
                .questions
                .iter()
                .any(|held| family.contains(&held.ask.session_id) && held.settled.is_none());
        let directory = record.session.directory.to_string_lossy().into_owned();
        let status = if waiting {
            PairedStatus::NeedsYou
        } else if record.running {
            PairedStatus::Working
        } else if record.outcome == Some(PairedOutcome::Failed) {
            PairedStatus::Error
        } else {
            PairedStatus::Done
        };
        PairedRow {
            id: record.session.id.to_string(),
            parent_id: record.session.parent_id.as_ref().map(ToString::to_string),
            title: record.session.title.clone(),
            project: directory
                .split('/')
                .rfind(|part| !part.is_empty())
                .unwrap_or_default()
                .to_owned(),
            directory,
            desktop: self.desktop.clone(),
            status,
            updated: record.session.updated_at,
            background: count(background(record, &reports(record)).items.len()),
        }
    }

    fn descendants(&self, id: &SessionId) -> HashSet<SessionId> {
        let mut family = HashSet::from([id.clone()]);
        loop {
            let found: Vec<SessionId> = self
                .sessions
                .iter()
                .filter(|record| {
                    record
                        .session
                        .parent_id
                        .as_ref()
                        .is_some_and(|parent| family.contains(parent))
                        && !family.contains(&record.session.id)
                })
                .map(|record| record.session.id.clone())
                .collect();
            if found.is_empty() {
                return family;
            }
            family.extend(found);
        }
    }

    fn usage(&self, record: &SessionRecord) -> PairedUsage {
        let cost = session_cost(record);
        let family_cost = if record.session.parent_id.is_none() {
            self.descendants(&record.session.id)
                .iter()
                .filter_map(|id| self.record(id))
                .map(session_cost)
                .sum()
        } else {
            cost
        };
        let replies = || {
            record
                .messages
                .iter()
                .filter_map(|held| held.message.as_assistant())
        };
        let mut total = Usage::default();
        replies().for_each(|reply| total += reply.usage);
        let counted = |user: bool| {
            record
                .messages
                .iter()
                .filter(|held| {
                    !held.message.is_system() && matches!(held.message, Message::User(_)) == user
                })
                .count()
        };
        PairedUsage {
            agent: record.session.agent.clone(),
            model: record.session.model.clone(),
            cost,
            family_cost,
            tokens: tokens(&total),
            context: context(record),
            messages: PairedCounts {
                user: count(counted(true)),
                assistant: count(counted(false)),
            },
            compactions: count(
                record
                    .messages
                    .iter()
                    .filter(|held| compacted(record, held))
                    .count(),
            ),
            created: record.session.created_at,
            updated: record.session.updated_at,
        }
    }
}

const fn blocking(block: &PairedBlock) -> bool {
    matches!(block, PairedBlock::Permission { .. })
        || matches!(
            block,
            PairedBlock::Question {
                status: PairedQuestionStatus::Pending,
                ..
            }
        )
}

fn session_cost(record: &SessionRecord) -> f64 {
    record
        .messages
        .iter()
        .filter_map(|held| held.message.as_assistant())
        .filter_map(|reply| reply.usage.cost_microdollars)
        .map(microdollars)
        .sum()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a cost in microdollars is far below 2^52"
)]
fn microdollars(value: i64) -> f64 {
    value as f64 / MICRODOLLARS
}

const fn tokens(usage: &Usage) -> PairedTokens {
    PairedTokens {
        input: usage.input,
        output: usage.output,
        reasoning: usage.reasoning,
        cache: PairedCache {
            read: usage.cache_read,
            write: usage.cache_write,
        },
    }
}

pub(crate) fn compacted(record: &SessionRecord, held: &MessageWithParts) -> bool {
    held.message.is_system()
        && held
            .parts
            .iter()
            .any(|part| matches!(part.body, PartBody::Compaction { .. }))
        && record
            .messages
            .iter()
            .filter_map(|other| other.message.as_assistant())
            .any(|reply| {
                reply.system
                    && &reply.parent_id == held.message.id()
                    && reply.completed_at.is_some()
                    && reply.error.is_none()
            })
}

fn context(record: &SessionRecord) -> Option<PairedContext> {
    let since = record
        .messages
        .iter()
        .rposition(|held| compacted(record, held))
        .map_or(0, |index| index + 1);
    let last = record.messages[since..]
        .iter()
        .rev()
        .filter_map(|held| held.message.as_assistant())
        .find(|reply| !reply.system && reply.usage != Usage::default())?;
    let model = Some(last.model.clone())
        .filter(|model| !model.is_empty())
        .or_else(|| record.session.model.clone());
    Some(PairedContext {
        tokens: tokens(&last.usage),
        total: last.usage.total(),
        model,
        cost: last.usage.cost_microdollars.map(microdollars),
        at: last.completed_at.unwrap_or(last.created_at),
    })
}
