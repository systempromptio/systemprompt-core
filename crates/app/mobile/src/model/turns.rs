//! A session's messages into turns: one per prompt, its blocks grouped by
//! the rules in `rules`, and the waiting permissions as blocking cards.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::session::{
    AssistantMessage, Message, MessageError, MessageErrorKind, MessageWithParts, Part, PartBody,
};

use super::blocks::{self, Call};
use super::cards;
use super::reports::{Reports, count};
use super::rules::{self, PairedRoute};
use super::state::{MarkKind, PairedModel, PairedOutcome, SessionRecord};
use super::view::{PairedPrompt, PairedTurn, PairedTurnStatus};
use super::view_cards::PairedBlock;

pub(crate) enum Raw<'a> {
    Block(PairedBlock),
    Call(PairedRoute, Call<'a>),
}

#[derive(Clone, Copy)]
enum Last {
    Nothing,
    Message,
    End(PairedOutcome),
}

struct Building<'a> {
    view: PairedTurn,
    raw: Vec<Raw<'a>>,
    last: Last,
}

fn open(id: &str, at: i64, user: Option<PairedPrompt>) -> Building<'static> {
    Building {
        view: PairedTurn {
            id: id.to_owned(),
            user,
            blocks: Vec::new(),
            status: PairedTurnStatus::Done,
            started_at: at,
            ended_at: None,
        },
        raw: Vec::new(),
        last: Last::Nothing,
    }
}

fn current<'a, 'b>(built: &'b mut Vec<Building<'a>>, id: &str, at: i64) -> &'b mut Building<'a> {
    if built.is_empty() {
        built.push(open(id, at, None));
    }
    let last = built.len() - 1;
    &mut built[last]
}

pub(crate) fn build(
    model: &PairedModel,
    record: &SessionRecord,
    reports: &Reports,
) -> Vec<PairedTurn> {
    let mut built: Vec<Building<'_>> = Vec::new();
    for mark in record.marks.iter().filter(|mark| mark.after.is_none()) {
        end_or_report(&mut built, mark.at, &mark.kind);
    }
    for held in &record.messages {
        message(&mut built, record, held);
        for mark in record
            .marks
            .iter()
            .filter(|mark| mark.after.as_ref() == Some(held.message.id()))
        {
            end_or_report(&mut built, mark.at, &mark.kind);
        }
    }
    let raw = built.into_iter().map(|turn| {
        let status = status_of(turn.last);
        (turn.view, turn.raw, status)
    });
    blocks::finish(model, record, reports, raw.collect())
}

const fn status_of(last: Last) -> Option<PairedTurnStatus> {
    match last {
        Last::End(PairedOutcome::Succeeded) => Some(PairedTurnStatus::Done),
        Last::End(PairedOutcome::Failed) => Some(PairedTurnStatus::Error),
        Last::End(PairedOutcome::Interrupted) => Some(PairedTurnStatus::Interrupted),
        Last::Nothing | Last::Message => None,
    }
}

fn error_block(error: &MessageError) -> PairedBlock {
    PairedBlock::Error {
        message: error.message.clone(),
        code: error_code(error.kind).to_owned(),
    }
}

const fn error_code(kind: MessageErrorKind) -> &'static str {
    match kind {
        MessageErrorKind::Aborted => "aborted",
        MessageErrorKind::Auth => "auth",
        MessageErrorKind::OutputLength => "output_length",
        MessageErrorKind::ContextOverflow => "context_overflow",
        MessageErrorKind::ContentFilter => "content_filter",
        MessageErrorKind::Governance => "governance",
        MessageErrorKind::Api => "api",
        MessageErrorKind::Unknown => "unknown",
    }
}

fn end_or_report(built: &mut Vec<Building<'_>>, at: i64, kind: &MarkKind) {
    let turn = current(built, "", at);
    match kind {
        MarkKind::End { outcome, error } => {
            turn.view.ended_at = Some(at);
            // Why: one error line per failure; the step that failed already told it.
            let told = turn
                .raw
                .iter()
                .any(|raw| matches!(raw, Raw::Block(PairedBlock::Error { .. })));
            if let Some(error) = error
                .as_ref()
                .filter(|error| !told && error.kind != MessageErrorKind::Aborted)
            {
                turn.raw.push(Raw::Block(error_block(error)));
            }
            turn.last = Last::End(*outcome);
        },
        MarkKind::Report {
            source,
            description,
            ..
        } => {
            turn.last = Last::Message;
            if source.is_none() {
                let label = description.clone().unwrap_or_else(|| "note".to_owned());
                turn.raw.push(Raw::Block(PairedBlock::Unknown { label }));
            }
        },
    }
}

fn message<'a>(
    built: &mut Vec<Building<'a>>,
    record: &'a SessionRecord,
    held: &'a MessageWithParts,
) {
    let id = held.message.id().as_str();
    let at = held.message.created_at();
    match &held.message {
        Message::User(user) if !user.system => {
            let text: Vec<&str> = held
                .parts
                .iter()
                .filter_map(|part| match &part.body {
                    PartBody::Text {
                        text,
                        synthetic: false,
                    } => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            let files = held
                .parts
                .iter()
                .filter(|part| matches!(part.body, PartBody::File { .. }))
                .count();
            built.push(open(
                id,
                at,
                Some(PairedPrompt {
                    id: id.to_owned(),
                    text: text.join("\n"),
                    files: count(files),
                }),
            ));
        },
        Message::User(_) => {
            if let Some(block) = cards::compaction(record, held) {
                let turn = current(built, id, at);
                turn.last = Last::Message;
                turn.raw.push(Raw::Block(block));
            }
        },
        Message::Assistant(reply) if reply.system => {},
        Message::Assistant(reply) => {
            let turn = current(built, id, at);
            turn.last = Last::Message;
            assistant(turn, record, reply, held);
        },
    }
}

fn assistant<'a>(
    turn: &mut Building<'a>,
    record: &'a SessionRecord,
    reply: &AssistantMessage,
    held: &'a MessageWithParts,
) {
    let shown: Vec<&Part> = held.parts.iter().filter(|part| shows(&part.body)).collect();
    let finished = reply.completed_at.is_some();
    for (index, part) in shown.iter().enumerate() {
        let last = index + 1 == shown.len();
        let raw = match &part.body {
            PartBody::Text { text, .. } => Raw::Block(PairedBlock::Text {
                text: text.clone(),
                streaming: !finished && last && record.running,
            }),
            PartBody::Reasoning { text, .. } => {
                let done = finished || !last;
                Raw::Block(PairedBlock::Reasoning {
                    text: text.clone(),
                    running: !done && record.running,
                    duration_ms: done.then(|| part.updated_at.saturating_sub(part.created_at)),
                })
            },
            PartBody::Tool {
                call_id,
                tool,
                state,
            } => Raw::Call(
                rules::paired_route(tool),
                Call {
                    id: call_id.as_str(),
                    name: tool.as_str(),
                    state: state.as_ref(),
                },
            ),
            PartBody::Subtask {
                agent,
                description,
                child_session,
                ..
            } => Raw::Block(cards::subtask(
                part.id.as_str(),
                agent,
                description,
                child_session.as_ref(),
            )),
            other => Raw::Block(PairedBlock::Unknown {
                label: other.kind().to_owned(),
            }),
        };
        turn.raw.push(raw);
    }
    if let Some(retry) = record
        .retries
        .iter()
        .find(|retry| &retry.message_id == held.message.id())
    {
        turn.raw.push(Raw::Block(PairedBlock::Retry {
            attempt: retry.attempt,
            at: retry.at,
            message: retry.message.clone(),
        }));
    }
    if let Some(error) = reply
        .error
        .as_ref()
        .filter(|error| error.kind != MessageErrorKind::Aborted)
    {
        turn.raw.push(Raw::Block(error_block(error)));
    }
}

const fn shows(body: &PartBody) -> bool {
    !matches!(
        body,
        PartBody::StepStart { .. }
            | PartBody::StepFinish { .. }
            | PartBody::Patch { .. }
            | PartBody::Compaction { .. }
    )
}
