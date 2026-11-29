//! One action per kind: the instant local effect (or the in-flight state for
//! a confirm-first decision), the server's confirmation, and the visible
//! rollback with its reason.

use systemprompt_harness::client::core::Fault;
use systemprompt_harness::client::optimistic::{
    Action, ActionEffect, ActionEvent, ActionKind, ActionPhase, LocalEffect, Policy, RollbackReason,
};

const TABLE: [(ActionKind, Policy); 8] = [
    (ActionKind::Approve, Policy::ConfirmFirst),
    (ActionKind::Deny, Policy::ConfirmFirst),
    (ActionKind::Widen, Policy::ConfirmFirst),
    (ActionKind::Steer, Policy::Optimistic),
    (ActionKind::Cancel, Policy::Optimistic),
    (ActionKind::Send, Policy::Optimistic),
    (ActionKind::MarkRead, Policy::Optimistic),
    (ActionKind::ModeSwitch, Policy::Optimistic),
];

#[test]
fn every_kind_has_its_policy() {
    assert_eq!(ActionKind::ALL.len(), TABLE.len());
    for (kind, policy) in TABLE {
        assert_eq!(kind.policy(), policy, "{kind:?}");
    }
}

#[test]
fn submit_answers_at_once_by_policy() {
    for (kind, policy) in TABLE {
        let mut action = Action::new(kind);
        let effects = action.step(ActionEvent::Submitted);
        match policy {
            Policy::Optimistic => {
                assert_eq!(effects, vec![ActionEffect::ApplyLocal, ActionEffect::Send]);
                assert_eq!(
                    action.phase(),
                    &ActionPhase::InFlight {
                        effect: LocalEffect::Applied
                    }
                );
                assert!(action.shows_resolved(), "{kind:?}");
            },
            Policy::ConfirmFirst => {
                assert_eq!(
                    effects,
                    vec![ActionEffect::ShowInFlight, ActionEffect::Send]
                );
                assert_eq!(
                    action.phase(),
                    &ActionPhase::InFlight {
                        effect: LocalEffect::Withheld
                    }
                );
                assert!(
                    !action.shows_resolved(),
                    "{kind:?} resolved before confirmation"
                );
                assert!(!effects.contains(&ActionEffect::ShowResolved));
            },
        }
        assert!(action.is_in_flight());
    }
}

#[test]
fn confirmation_settles_every_kind() {
    for (kind, policy) in TABLE {
        let mut action = Action::new(kind);
        action.step(ActionEvent::Submitted);
        let effects = action.step(ActionEvent::ServerConfirmed);
        let expected = match policy {
            Policy::Optimistic => vec![],
            Policy::ConfirmFirst => vec![ActionEffect::ShowResolved],
        };
        assert_eq!(effects, expected, "{kind:?}");
        assert_eq!(action.phase(), &ActionPhase::Confirmed);
        assert!(action.shows_resolved());
        assert!(action.step(ActionEvent::ServerConfirmed).is_empty());
    }
}

#[test]
fn refusal_rolls_back_visibly_with_its_reason() {
    for (kind, policy) in TABLE {
        let mut action = Action::new(kind);
        action.step(ActionEvent::Submitted);
        let effects = action.step(ActionEvent::ServerRefused(Fault::PolicyDenied));
        let reason = RollbackReason::Refused(Fault::PolicyDenied);
        let expected = match policy {
            Policy::Optimistic => ActionEffect::RevertLocal {
                reason: reason.clone(),
            },
            Policy::ConfirmFirst => ActionEffect::ReturnToPending {
                reason: reason.clone(),
            },
        };
        assert_eq!(effects, vec![expected], "{kind:?}");
        assert_eq!(action.phase(), &ActionPhase::RolledBack { reason });
        assert!(!action.shows_resolved());
    }
}

#[test]
fn answers_outside_flight_change_nothing() {
    let mut action = Action::new(ActionKind::Approve);
    assert!(action.step(ActionEvent::ServerConfirmed).is_empty());
    assert!(
        action
            .step(ActionEvent::ServerRefused(Fault::PolicyDenied))
            .is_empty()
    );
    assert_eq!(action.phase(), &ActionPhase::Idle);
    action.step(ActionEvent::Submitted);
    assert!(action.step(ActionEvent::Submitted).is_empty());
}

#[test]
fn a_rolled_back_action_can_be_retried() {
    let mut action = Action::new(ActionKind::Deny);
    action.step(ActionEvent::Submitted);
    action.step(ActionEvent::ServerRefused(Fault::CredentialRefused));
    let effects = action.step(ActionEvent::Submitted);
    assert_eq!(
        effects,
        vec![ActionEffect::ShowInFlight, ActionEffect::Send]
    );
}
