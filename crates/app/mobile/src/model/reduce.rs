//! [`PairedModel::apply`]: one desktop event into the model.
//!
//! Tolerant as the `DynWork` reducer was: an upsert replaces in place and
//! keeps order, so replaying events the model holds changes nothing; a part
//! for a message that has not arrived waits for it; a reply before its
//! request is remembered; an event for an unknown session is ignored.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::session::{
    Message, MessageId, MessageWithParts, Part, PartBody, PartId, Session, SessionId,
};

use super::state::{
    Mark, MarkKind, PairedAsk, PairedEvent, PairedModel, PairedPermission, PermissionRecord,
    QuestionRecord, Retry, SessionRecord,
};

const ORPHAN_PARTS: usize = 256;

impl PairedModel {
    pub fn apply(&mut self, event: PairedEvent) {
        match event {
            PairedEvent::Reset => *self = Self::named(std::mem::take(&mut self.desktop)),
            PairedEvent::DesktopNamed { name } => self.desktop = name,
            PairedEvent::SessionUpdated { session } => self.upsert_session(*session),
            PairedEvent::SessionRemoved { session_id } => {
                self.sessions
                    .retain(|record| record.session.id != session_id);
            },
            PairedEvent::MessageUpdated { message } => self.upsert_message(message),
            PairedEvent::MessageRemoved {
                session_id,
                message_id,
            } => {
                if let Some(record) = self.record_mut(&session_id) {
                    record
                        .messages
                        .retain(|held| held.message.id() != &message_id);
                }
            },
            PairedEvent::PartUpdated { part } => self.upsert_part(*part),
            PairedEvent::PartDelta {
                session_id,
                message_id,
                part_id,
                delta,
            } => {
                self.append(&session_id, &message_id, &part_id, &delta);
            },
            PairedEvent::Status {
                session_id,
                running,
                outcome,
            } => {
                if let Some(record) = self.record_mut(&session_id) {
                    record.running = running;
                    record.outcome = outcome.or(if running { None } else { record.outcome });
                }
            },
            other => self.apply_side(other),
        }
    }

    fn apply_side(&mut self, event: PairedEvent) {
        match event {
            PairedEvent::TurnEnded {
                session_id,
                after,
                at,
                outcome,
                error,
            } => {
                self.mark(
                    &session_id,
                    Mark {
                        after,
                        at,
                        kind: MarkKind::End { outcome, error },
                    },
                );
            },
            PairedEvent::Reported {
                session_id,
                after,
                at,
                source,
                state,
                text,
                description,
            } => {
                let kind = MarkKind::Report {
                    source,
                    state,
                    text,
                    description,
                };
                self.mark(&session_id, Mark { after, at, kind });
            },
            PairedEvent::Retrying {
                session_id,
                message_id,
                attempt,
                at,
                message,
            } => {
                if let Some(record) = self.record_mut(&session_id) {
                    record
                        .retries
                        .retain(|retry| retry.message_id != message_id);
                    record.retries.push(Retry {
                        message_id,
                        attempt,
                        at,
                        message,
                    });
                }
            },
            PairedEvent::PermissionAsked { permission } => self.ask_permission(permission),
            PairedEvent::PermissionReplied { id, reply } => {
                match self.permissions.iter_mut().find(|held| held.ask.id == id) {
                    Some(held) => held.reply = Some(reply),
                    None => self.early_replies.push((id, reply)),
                }
            },
            PairedEvent::QuestionAsked { question } => self.ask_question(question),
            PairedEvent::QuestionSettled { id, state } => {
                match self.questions.iter_mut().find(|held| held.ask.id == id) {
                    Some(held) => held.settled = Some(state),
                    None => self.early_settles.push((id, state)),
                }
            },
            _ => {},
        }
    }

    fn upsert_session(&mut self, session: Session) {
        if let Some(record) = self.record_mut(&session.id) {
            record.session = session;
            return;
        }
        self.sessions.push(SessionRecord {
            session,
            messages: Vec::new(),
            orphans: Vec::new(),
            marks: Vec::new(),
            retries: Vec::new(),
            running: false,
            outcome: None,
        });
    }

    fn upsert_message(&mut self, message: Message) {
        let Some(record) = self.record_mut(message.session_id()) else {
            return;
        };
        if let Some(held) = record
            .messages
            .iter_mut()
            .find(|held| held.message.id() == message.id())
        {
            // Why: a step that finished is no longer waiting to retry.
            if message
                .as_assistant()
                .is_some_and(|reply| reply.completed_at.is_some())
            {
                let id = message.id().clone();
                record.retries.retain(|retry| retry.message_id != id);
            }
            held.message = message;
            return;
        }
        let id = message.id().clone();
        let (parts, waiting): (Vec<Part>, Vec<Part>) = std::mem::take(&mut record.orphans)
            .into_iter()
            .partition(|part| part.message_id == id);
        record.orphans = waiting;
        record.messages.push(MessageWithParts { message, parts });
    }

    fn upsert_part(&mut self, part: Part) {
        let Some(record) = self.record_mut(&part.session_id) else {
            return;
        };
        let Some(held) = record
            .messages
            .iter_mut()
            .find(|held| held.message.id() == &part.message_id)
        else {
            record.orphans.retain(|orphan| orphan.id != part.id);
            if record.orphans.len() < ORPHAN_PARTS {
                record.orphans.push(part);
            }
            return;
        };
        match held
            .parts
            .iter_mut()
            .find(|existing| existing.id == part.id)
        {
            Some(existing) => *existing = part,
            None => held.parts.push(part),
        }
    }

    fn append(&mut self, session: &SessionId, message: &MessageId, part: &PartId, delta: &str) {
        let Some(record) = self.record_mut(session) else {
            return;
        };
        let found = record
            .messages
            .iter_mut()
            .filter(|held| held.message.id() == message)
            .flat_map(|held| held.parts.iter_mut())
            .find(|existing| &existing.id == part);
        if let Some(existing) = found
            && let PartBody::Text { text, .. } | PartBody::Reasoning { text, .. } =
                &mut existing.body
        {
            text.push_str(delta);
        }
    }

    fn mark(&mut self, session: &SessionId, mark: Mark) {
        if let Some(record) = self.record_mut(session)
            && !record.marks.contains(&mark)
        {
            record.marks.push(mark);
        }
    }

    fn ask_permission(&mut self, ask: PairedPermission) {
        let early = take_early(&mut self.early_replies, &ask.id);
        match self
            .permissions
            .iter_mut()
            .find(|held| held.ask.id == ask.id)
        {
            Some(held) => {
                held.ask = ask;
                held.reply = held.reply.or(early);
            },
            None => self
                .permissions
                .push(PermissionRecord { ask, reply: early }),
        }
    }

    fn ask_question(&mut self, ask: PairedAsk) {
        let early = take_early(&mut self.early_settles, &ask.id);
        match self.questions.iter_mut().find(|held| held.ask.id == ask.id) {
            Some(held) => {
                held.ask = ask;
                held.settled = held.settled.or(early);
            },
            None => self.questions.push(QuestionRecord {
                ask,
                settled: early,
            }),
        }
    }
}

fn take_early<K: PartialEq, V: Copy>(early: &mut Vec<(K, V)>, id: &K) -> Option<V> {
    let found = early
        .iter()
        .find(|(key, _)| key == id)
        .map(|(_, value)| *value);
    early.retain(|(key, _)| key != id);
    found
}
