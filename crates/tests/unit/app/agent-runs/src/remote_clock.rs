//! A `Remote` role's wall clock stands still while a question to its owner
//! is unanswered or a call is held, and runs again, with what it had left,
//! once the owner answers.

use std::time::Duration;

use systemprompt_agent_runs::remote::RoleClock;
use systemprompt_identifiers::engine::{IdClock, QuestionId};
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload};
use systemprompt_models::sessions::{
    QuestionAnsweredPayload, QuestionAskedPayload, SessionCustomEvent,
};
use tokio::time::Instant;

const BUDGET: Duration = Duration::from_secs(1800);

fn event(custom: &SessionCustomEvent) -> AgUiEvent {
    let generic: GenericCustomPayload =
        serde_json::from_value(serde_json::to_value(custom).unwrap()).unwrap();
    AgUiEvent::Custom {
        timestamp: chrono::Utc::now(),
        payload: Box::new(CustomPayload::Generic(generic)),
    }
}

fn asked(id: &QuestionId) -> AgUiEvent {
    event(&SessionCustomEvent::QuestionAsked(QuestionAskedPayload {
        question_id: id.clone(),
        questions: serde_json::json!([]),
    }))
}

fn answered(id: &QuestionId) -> AgUiEvent {
    event(&SessionCustomEvent::QuestionAnswered(
        QuestionAnsweredPayload {
            question_id: id.clone(),
            answers: None,
        },
    ))
}

#[test]
fn a_working_role_has_its_whole_budget() {
    let now = Instant::now();
    let clock = RoleClock::start(BUDGET, now);
    assert!(!clock.waiting());
    assert_eq!(clock.deadline(), Some(now + BUDGET));
}

#[test]
fn an_unanswered_question_stops_the_clock() {
    let now = Instant::now();
    let mut clock = RoleClock::start(BUDGET, now);
    let id = QuestionId::mint(&IdClock::new());
    clock.observe(&asked(&id), now + Duration::from_secs(60));
    assert!(clock.waiting());
    assert_eq!(clock.deadline(), None);
}

#[test]
fn an_answer_resumes_the_clock_with_what_was_left() {
    let now = Instant::now();
    let mut clock = RoleClock::start(BUDGET, now);
    let id = QuestionId::mint(&IdClock::new());
    clock.observe(&asked(&id), now + Duration::from_secs(60));
    let later = now + Duration::from_secs(7200);
    clock.observe(&answered(&id), later);
    assert!(!clock.waiting());
    assert_eq!(
        clock.deadline(),
        Some(later + BUDGET - Duration::from_secs(60))
    );
}

#[test]
fn a_held_call_stops_the_clock_until_it_is_decided() {
    let now = Instant::now();
    let mut clock = RoleClock::start(BUDGET, now);
    clock.set_held(1, now + Duration::from_secs(10));
    assert_eq!(clock.deadline(), None);
    let later = now + Duration::from_secs(100);
    clock.set_held(0, later);
    assert_eq!(
        clock.deadline(),
        Some(later + BUDGET - Duration::from_secs(10))
    );
}

#[test]
fn other_events_leave_the_clock_running() {
    let now = Instant::now();
    let mut clock = RoleClock::start(BUDGET, now);
    let other = AgUiEvent::Custom {
        timestamp: chrono::Utc::now(),
        payload: Box::new(CustomPayload::Generic(GenericCustomPayload {
            name: "todos_updated".to_owned(),
            value: serde_json::json!({"todos": []}),
        })),
    };
    clock.observe(&other, now + Duration::from_secs(5));
    assert_eq!(clock.deadline(), Some(now + BUDGET));
}
