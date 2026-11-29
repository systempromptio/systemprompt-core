//! [`Outbox`]: every unsettled action, and the queue of those taken offline.
//!
//! Online, an action is sent as it is submitted. Offline, it is queued in
//! order (its local effect or in-flight state shown at once all the same),
//! and on reconnect the queue drains strictly in order: one queued action
//! is sent at a time, the next only once the server answered the one before.
//! A submission made while queued actions remain joins the tail; with none
//! queued, it is sent at once beside any still awaiting an answer.
//!
//! A refused action is rolled back visibly and does not block the rest,
//! except that every later queued action on the same [`Target`] is rolled
//! back with it (`PriorRefused`): a steer queued after a refused mode switch
//! of the same session was taken on a premise the server rejected. Actions on
//! other targets drain on. A confirmation or refusal for an action no longer
//! unsettled changes nothing, so a duplicate answer is idempotent. The outbox
//! holds at most its capacity of unsettled actions and refuses a submission
//! past it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::VecDeque;
use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};

use crate::client::core::{Clock, Fault};
use crate::client::optimistic::action::{Action, ActionEffect, ActionEvent, RollbackReason};
use crate::client::optimistic::kind::ActionKind;

/// An action's id, issued by the outbox in submission order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionId(pub u64);

/// What an action acts on (a session, an approval): the unit of order
/// dependence in the queue.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Target(pub String);

/// What befalls the outbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutboxEvent {
    Submitted { kind: ActionKind, target: Target },
    ServerConfirmed(ActionId),
    ServerRefused(ActionId, Fault),
    WentOffline,
    CameOnline,
    Tick,
}

/// An effect for one action, or a note that the queue view changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutboxEffect {
    Action { id: ActionId, effect: ActionEffect },
    QueueChanged,
}

/// Why a submission was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutboxRefusal {
    Full { capacity: usize },
}

/// One action waiting in the offline queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedItem {
    pub id: ActionId,
    pub kind: ActionKind,
    pub target: Target,
    pub age: TimeDelta,
}

/// The offline queue as data: the actions not yet sent, oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueView {
    pub count: usize,
    pub items: Vec<QueuedItem>,
}

#[derive(Debug, Clone)]
struct Entry {
    id: ActionId,
    target: Target,
    action: Action,
    queued_at: DateTime<Utc>,
    sent: bool,
}

/// The unsettled actions, oldest first, and whether the server is reachable.
#[derive(Debug)]
pub struct Outbox {
    clock: Arc<dyn Clock>,
    capacity: usize,
    online: bool,
    next: u64,
    entries: VecDeque<Entry>,
}

impl Outbox {
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, capacity: usize, online: bool) -> Self {
        Self {
            clock,
            capacity,
            online,
            next: 0,
            entries: VecDeque::new(),
        }
    }

    #[must_use]
    pub const fn is_online(&self) -> bool {
        self.online
    }

    #[must_use]
    pub fn action(&self, id: ActionId) -> Option<&Action> {
        self.entries
            .iter()
            .find(|entry| entry.id == id)
            .map(|entry| &entry.action)
    }

    #[must_use]
    pub fn queue(&self) -> QueueView {
        let now = self.clock.now();
        let items: Vec<QueuedItem> = self
            .entries
            .iter()
            .filter(|entry| !entry.sent)
            .map(|entry| QueuedItem {
                id: entry.id,
                kind: entry.action.kind(),
                target: entry.target.clone(),
                age: now.signed_duration_since(entry.queued_at),
            })
            .collect();
        QueueView {
            count: items.len(),
            items,
        }
    }

    pub fn step(&mut self, event: OutboxEvent) -> Result<Vec<OutboxEffect>, OutboxRefusal> {
        let mut effects = Vec::new();
        match event {
            OutboxEvent::Submitted { kind, target } => {
                self.submit(kind, target, &mut effects)?;
            },
            OutboxEvent::ServerConfirmed(id) => self.confirm(id, &mut effects),
            OutboxEvent::ServerRefused(id, fault) => self.refuse(id, fault, &mut effects),
            OutboxEvent::WentOffline => self.online = false,
            OutboxEvent::CameOnline => {
                self.online = true;
                self.pump(&mut effects);
            },
            OutboxEvent::Tick => {
                if self.entries.iter().any(|entry| !entry.sent) {
                    effects.push(OutboxEffect::QueueChanged);
                }
            },
        }
        Ok(effects)
    }

    fn submit(
        &mut self,
        kind: ActionKind,
        target: Target,
        effects: &mut Vec<OutboxEffect>,
    ) -> Result<(), OutboxRefusal> {
        if self.entries.len() >= self.capacity {
            return Err(OutboxRefusal::Full {
                capacity: self.capacity,
            });
        }
        self.next += 1;
        let id = ActionId(self.next);
        let mut action = Action::new(kind);
        let send = self.online && self.entries.iter().all(|entry| entry.sent);
        push(effects, id, action.submit(send));
        self.entries.push_back(Entry {
            id,
            target,
            action,
            queued_at: self.clock.now(),
            sent: send,
        });
        if !send {
            effects.push(OutboxEffect::QueueChanged);
        }
        Ok(())
    }

    fn confirm(&mut self, id: ActionId, effects: &mut Vec<OutboxEffect>) {
        let Some(index) = self.sent_index(id) else {
            return;
        };
        if let Some(mut entry) = self.entries.remove(index) {
            push(effects, id, entry.action.step(ActionEvent::ServerConfirmed));
        }
        self.pump(effects);
    }

    fn refuse(&mut self, id: ActionId, fault: Fault, effects: &mut Vec<OutboxEffect>) {
        let Some(index) = self.sent_index(id) else {
            return;
        };
        let Some(mut entry) = self.entries.remove(index) else {
            return;
        };
        push(
            effects,
            id,
            entry.action.roll_back(RollbackReason::Refused(fault)),
        );
        let mut dependent = false;
        let mut kept = VecDeque::with_capacity(self.entries.len());
        for mut later in self.entries.drain(..) {
            if !later.sent && later.target == entry.target {
                dependent = true;
                push(
                    effects,
                    later.id,
                    later.action.roll_back(RollbackReason::PriorRefused),
                );
            } else {
                kept.push_back(later);
            }
        }
        self.entries = kept;
        if dependent {
            effects.push(OutboxEffect::QueueChanged);
        }
        self.pump(effects);
    }

    fn sent_index(&self, id: ActionId) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.id == id && entry.sent)
    }

    fn pump(&mut self, effects: &mut Vec<OutboxEffect>) {
        if !self.online || self.entries.iter().any(|entry| entry.sent) {
            return;
        }
        if let Some(entry) = self.entries.front_mut() {
            entry.sent = true;
            effects.push(OutboxEffect::Action {
                id: entry.id,
                effect: ActionEffect::Send,
            });
            effects.push(OutboxEffect::QueueChanged);
        }
    }
}

fn push(effects: &mut Vec<OutboxEffect>, id: ActionId, more: Vec<ActionEffect>) {
    effects.extend(
        more.into_iter()
            .map(|effect| OutboxEffect::Action { id, effect }),
    );
}
