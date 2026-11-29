//! The outbox: in-order drain on reconnect, a refusal mid-queue, duplicate
//! answers, the bound, and queue ages from the injected clock.

use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};
use systemprompt_harness::client::core::{Fault, ManualClock};
use systemprompt_harness::client::optimistic::{
    ActionEffect, ActionId, ActionKind, ActionPhase, Outbox, OutboxEffect, OutboxEvent,
    OutboxRefusal, RollbackReason, Target,
};

fn start() -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000, 0).unwrap_or_default()
}

fn outbox(capacity: usize, online: bool) -> (Arc<ManualClock>, Outbox) {
    let clock = Arc::new(ManualClock::at(start()));
    let outbox = Outbox::new(clock.clone(), capacity, online);
    (clock, outbox)
}

fn submit(outbox: &mut Outbox, kind: ActionKind, target: &str) -> Vec<OutboxEffect> {
    outbox
        .step(OutboxEvent::Submitted {
            kind,
            target: Target(target.to_owned()),
        })
        .unwrap_or_default()
}

fn sent(effects: &[OutboxEffect]) -> Vec<ActionId> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            OutboxEffect::Action {
                id,
                effect: ActionEffect::Send,
            } => Some(*id),
            _ => None,
        })
        .collect()
}

fn step(outbox: &mut Outbox, event: OutboxEvent) -> Vec<OutboxEffect> {
    outbox.step(event).unwrap_or_default()
}

#[test]
fn online_submission_sends_at_once() {
    let (_, mut outbox) = outbox(4, true);
    let effects = submit(&mut outbox, ActionKind::Steer, "s1");
    assert_eq!(
        effects,
        vec![
            OutboxEffect::Action {
                id: ActionId(1),
                effect: ActionEffect::ApplyLocal
            },
            OutboxEffect::Action {
                id: ActionId(1),
                effect: ActionEffect::Send
            },
        ]
    );
    assert_eq!(outbox.queue().count, 0);
}

#[test]
fn offline_actions_queue_visibly_with_ages() {
    let (clock, mut outbox) = outbox(4, false);
    let first = submit(&mut outbox, ActionKind::Approve, "a1");
    assert!(sent(&first).is_empty());
    assert!(first.contains(&OutboxEffect::Action {
        id: ActionId(1),
        effect: ActionEffect::ShowInFlight
    }));
    clock.advance(TimeDelta::seconds(30));
    submit(&mut outbox, ActionKind::Cancel, "s1");
    clock.advance(TimeDelta::seconds(10));
    assert_eq!(
        step(&mut outbox, OutboxEvent::Tick),
        vec![OutboxEffect::QueueChanged]
    );
    let view = outbox.queue();
    assert_eq!(view.count, 2);
    let summary: Vec<_> = view
        .items
        .iter()
        .map(|item| (item.id, item.kind, item.age))
        .collect();
    assert_eq!(
        summary,
        vec![
            (ActionId(1), ActionKind::Approve, TimeDelta::seconds(40)),
            (ActionId(2), ActionKind::Cancel, TimeDelta::seconds(10)),
        ]
    );
}

#[test]
fn the_queue_drains_strictly_in_order() {
    let (_, mut outbox) = outbox(8, false);
    for target in ["s1", "s2", "s3"] {
        submit(&mut outbox, ActionKind::Send, target);
    }
    let mut order = sent(&step(&mut outbox, OutboxEvent::CameOnline));
    assert_eq!(order, vec![ActionId(1)]);
    for id in 1..=3 {
        order.extend(sent(&step(
            &mut outbox,
            OutboxEvent::ServerConfirmed(ActionId(id)),
        )));
    }
    assert_eq!(order, vec![ActionId(1), ActionId(2), ActionId(3)]);
    assert_eq!(outbox.queue().count, 0);
    assert!(outbox.action(ActionId(3)).is_none());
}

#[test]
fn a_submission_while_draining_joins_the_tail() {
    let (_, mut outbox) = outbox(8, false);
    submit(&mut outbox, ActionKind::Send, "s1");
    submit(&mut outbox, ActionKind::Send, "s1");
    step(&mut outbox, OutboxEvent::CameOnline);
    let effects = submit(&mut outbox, ActionKind::Send, "s2");
    assert!(sent(&effects).is_empty());
    assert_eq!(
        sent(&step(
            &mut outbox,
            OutboxEvent::ServerConfirmed(ActionId(1))
        )),
        vec![ActionId(2)]
    );
    assert_eq!(
        sent(&step(
            &mut outbox,
            OutboxEvent::ServerConfirmed(ActionId(2))
        )),
        vec![ActionId(3)]
    );
}

#[test]
fn a_refusal_mid_queue_rolls_back_and_the_rest_drain() {
    let (_, mut outbox) = outbox(8, false);
    submit(&mut outbox, ActionKind::Send, "s1");
    submit(&mut outbox, ActionKind::ModeSwitch, "s2");
    submit(&mut outbox, ActionKind::Steer, "s2");
    submit(&mut outbox, ActionKind::Deny, "a1");
    step(&mut outbox, OutboxEvent::CameOnline);
    step(&mut outbox, OutboxEvent::ServerConfirmed(ActionId(1)));
    let effects = step(
        &mut outbox,
        OutboxEvent::ServerRefused(ActionId(2), Fault::PolicyDenied),
    );
    assert!(effects.contains(&OutboxEffect::Action {
        id: ActionId(2),
        effect: ActionEffect::RevertLocal {
            reason: RollbackReason::Refused(Fault::PolicyDenied)
        }
    }));
    assert!(effects.contains(&OutboxEffect::Action {
        id: ActionId(3),
        effect: ActionEffect::RevertLocal {
            reason: RollbackReason::PriorRefused
        }
    }));
    assert_eq!(sent(&effects), vec![ActionId(4)]);
    assert!(matches!(
        outbox
            .action(ActionId(4))
            .map(|action| action.phase().clone()),
        Some(ActionPhase::InFlight { .. })
    ));
    let last = step(&mut outbox, OutboxEvent::ServerConfirmed(ActionId(4)));
    assert!(last.contains(&OutboxEffect::Action {
        id: ActionId(4),
        effect: ActionEffect::ShowResolved
    }));
}

#[test]
fn duplicate_answers_are_idempotent() {
    let (_, mut outbox) = outbox(4, true);
    submit(&mut outbox, ActionKind::Approve, "a1");
    let first = step(&mut outbox, OutboxEvent::ServerConfirmed(ActionId(1)));
    assert_eq!(
        first,
        vec![OutboxEffect::Action {
            id: ActionId(1),
            effect: ActionEffect::ShowResolved
        }]
    );
    assert!(step(&mut outbox, OutboxEvent::ServerConfirmed(ActionId(1))).is_empty());
    assert!(
        step(
            &mut outbox,
            OutboxEvent::ServerRefused(ActionId(1), Fault::PolicyDenied)
        )
        .is_empty()
    );
    assert!(step(&mut outbox, OutboxEvent::ServerConfirmed(ActionId(9))).is_empty());
}

#[test]
fn an_unsent_action_ignores_answers() {
    let (_, mut outbox) = outbox(4, false);
    submit(&mut outbox, ActionKind::Cancel, "s1");
    assert!(step(&mut outbox, OutboxEvent::ServerConfirmed(ActionId(1))).is_empty());
    assert_eq!(outbox.queue().count, 1);
}

#[test]
fn a_full_outbox_refuses() {
    let (_, mut outbox) = outbox(2, false);
    submit(&mut outbox, ActionKind::Send, "s1");
    submit(&mut outbox, ActionKind::Send, "s1");
    let refused = outbox.step(OutboxEvent::Submitted {
        kind: ActionKind::Send,
        target: Target("s1".to_owned()),
    });
    assert_eq!(refused, Err(OutboxRefusal::Full { capacity: 2 }));
    assert_eq!(outbox.queue().count, 2);
}

#[test]
fn going_offline_holds_the_queue_until_reconnect() {
    let (_, mut outbox) = outbox(4, true);
    step(&mut outbox, OutboxEvent::WentOffline);
    assert!(!outbox.is_online());
    submit(&mut outbox, ActionKind::MarkRead, "i1");
    assert!(step(&mut outbox, OutboxEvent::Tick).contains(&OutboxEffect::QueueChanged));
    assert_eq!(
        sent(&step(&mut outbox, OutboxEvent::CameOnline)),
        vec![ActionId(1)]
    );
    assert!(step(&mut outbox, OutboxEvent::Tick).is_empty());
}
