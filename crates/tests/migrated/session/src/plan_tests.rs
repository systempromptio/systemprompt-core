//! A plan from its presentation to its decision: accepted it is carried out in
//! the same run by the agent the session had before, changed it comes back to
//! the planner with the user's words, and set aside it stops the run with the
//! session still planning.

use serde_json::{Value, json};
use systemprompt_engine::run::{EngineEvent, PromptInput};
use systemprompt_engine::store::SessionId;
use systemprompt_models::session::ToolState;
use systemprompt_models::session::run::{Delivery, PlanDecision, QuestionAsk};
use systemprompt_scripted_instance::Turn;
use tokio::sync::broadcast::Receiver;

use crate::support::{Scripted, Setup, settle, text_turn, tool_states, tool_turn, until};

const PLAN: &str = "plan_present";

fn plan_turn(id: &str, text: &str) -> Turn {
    tool_turn(id, PLAN, json!({"title": "Tidy the notes", "plan": text}))
}

fn offered(body: &Value) -> Vec<&str> {
    body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["name"].as_str())
        .collect()
}

async fn asked(events: &mut Receiver<EngineEvent>) -> QuestionAsk {
    let event = until(events, |event| {
        matches!(event, EngineEvent::QuestionAsked(_))
    })
    .await;
    let EngineEvent::QuestionAsked(ask) = event else {
        unreachable!()
    };
    ask
}

async fn planning(scripted: &Scripted, id: &SessionId, resume: Option<&str>) {
    let input = PromptInput {
        agent: Some("plan".to_owned()),
        resume_agent: resume.map(str::to_owned),
        ..scripted.prompt(id, "Tidy my notes", Delivery::Steer)
    };
    scripted.engine.prompt(input).await.unwrap();
}

fn answer(scripted: &Scripted, ask: &QuestionAsk, decision: &PlanDecision) {
    assert!(
        scripted
            .engine
            .answer_question(&ask.id, Some(decision.answers()))
    );
}

async fn agent_of(scripted: &Scripted, id: &SessionId) -> Option<String> {
    scripted.engine.get(id).await.unwrap().unwrap().agent
}

#[tokio::test(flavor = "multi_thread")]
async fn an_accepted_plan_is_carried_out_in_the_same_run_without_another_message() {
    let scripted = Scripted::start(vec![plan_turn("p1", "1. Sort"), text_turn("Sorted.")]).await;
    let id = scripted.session().await;
    let mut events = scripted.engine.subscribe();
    planning(&scripted, &id, None).await;
    let ask = asked(&mut events).await;
    let plan = ask.questions[0].plan.clone().expect("the plan is carried");
    assert_eq!(plan.title, "Tidy the notes");
    assert_eq!(plan.markdown, "1. Sort");
    answer(&scripted, &ask, &PlanDecision::Accepted);
    settle(&mut events, &id).await;

    let bodies = scripted.model_bodies();
    assert_eq!(bodies.len(), 2, "the run went on by itself");
    let (before, after) = (offered(&bodies[0]), offered(&bodies[1]));
    assert!(before.contains(&PLAN) && !before.contains(&"write"));
    assert!(after.contains(&"write") && !after.contains(&PLAN));
    assert!(!bodies[1]["system"].to_string().contains("Plan mode is on"));
    assert_eq!(agent_of(&scripted, &id).await.as_deref(), Some("build"));
    let prompts = scripted.messages(&id).await;
    let typed = prompts
        .iter()
        .filter_map(|message| message.message.as_user())
        .filter(|user| !user.system);
    assert_eq!(typed.count(), 1);
    scripted.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_accepted_plan_is_kept_in_a_file_the_next_step_is_told_of() {
    let scripted = Scripted::start(vec![plan_turn("p1", "1. Sort"), text_turn("Sorted.")]).await;
    let id = scripted.session().await;
    let mut events = scripted.engine.subscribe();
    planning(&scripted, &id, None).await;
    let ask = asked(&mut events).await;
    answer(&scripted, &ask, &PlanDecision::Accepted);
    settle(&mut events, &id).await;
    let body = scripted.model_bodies()[1].to_string();
    assert!(body.contains(&format!("plans/{id}.md")), "{body}");
    scripted.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_starts_planning_goes_on_as_the_agent_it_named() {
    let scripted = Scripted::with(
        vec![plan_turn("p1", "1. Sort"), text_turn("Sorted.")],
        Setup {
            settings: Some(
                r#"{"agent": {"clerk": {"mode": "primary", "prompt": "You are the clerk."}}}"#
                    .to_owned(),
            ),
            ..Setup::default()
        },
    )
    .await;
    let id = scripted.session().await;
    let mut events = scripted.engine.subscribe();
    planning(&scripted, &id, Some("clerk")).await;
    let ask = asked(&mut events).await;
    answer(&scripted, &ask, &PlanDecision::Accepted);
    settle(&mut events, &id).await;
    let system = scripted.model_bodies()[1]["system"].to_string();
    assert!(system.contains("You are the clerk."), "{system}");
    assert_eq!(agent_of(&scripted, &id).await.as_deref(), Some("clerk"));
    scripted.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn changes_come_back_to_the_planner_who_presents_again() {
    let scripted = Scripted::start(vec![
        plan_turn("p1", "1. Sort"),
        plan_turn("p2", "1. Sort by date"),
        text_turn("Sorted."),
    ])
    .await;
    let id = scripted.session().await;
    let mut events = scripted.engine.subscribe();
    planning(&scripted, &id, None).await;
    let first = asked(&mut events).await;
    let changes = PlanDecision::Changes("Sort by date".to_owned());
    answer(&scripted, &first, &changes);
    let second = asked(&mut events).await;
    assert_eq!(agent_of(&scripted, &id).await.as_deref(), Some("plan"));
    let body = scripted.model_bodies()[1].clone();
    assert!(body.to_string().contains("Sort by date"));
    assert!(offered(&body).contains(&PLAN));
    answer(&scripted, &second, &PlanDecision::Accepted);
    settle(&mut events, &id).await;

    let decided: Vec<Option<PlanDecision>> = tool_states(&scripted.messages(&id).await)
        .iter()
        .map(|state| match state {
            ToolState::Completed { output, .. } => PlanDecision::from_output(output),
            _ => None,
        })
        .collect();
    assert_eq!(decided, [Some(changes), Some(PlanDecision::Accepted)]);
    scripted.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plan_set_aside_stops_the_run_and_the_session_stays_planning() {
    for answers in [None, Some(PlanDecision::Kept.answers())] {
        let scripted = Scripted::start(vec![plan_turn("p1", "1. Sort")]).await;
        let id = scripted.session().await;
        let mut events = scripted.engine.subscribe();
        planning(&scripted, &id, None).await;
        let ask = asked(&mut events).await;
        assert!(scripted.engine.answer_question(&ask.id, answers));
        let settled = settle(&mut events, &id).await;
        assert!(settled.failures.is_empty(), "{:?}", settled.failures);
        assert_eq!(scripted.model_bodies().len(), 1);
        assert_eq!(agent_of(&scripted, &id).await.as_deref(), Some("plan"));
        let states = tool_states(&scripted.messages(&id).await);
        assert!(matches!(states.as_slice(), [ToolState::Error { .. }]));
        scripted.finish().await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_aborted_while_its_plan_waits_leaves_the_session_planning() {
    let scripted = Scripted::start(vec![plan_turn("p1", "1. Sort")]).await;
    let id = scripted.session().await;
    let mut events = scripted.engine.subscribe();
    planning(&scripted, &id, None).await;
    let ask = asked(&mut events).await;
    assert!(scripted.engine.abort(&id));
    settle(&mut events, &id).await;
    let late = Some(PlanDecision::Accepted.answers());
    assert!(!scripted.engine.answer_question(&ask.id, late));
    assert_eq!(scripted.model_bodies().len(), 1);
    assert_eq!(agent_of(&scripted, &id).await.as_deref(), Some("plan"));
    scripted.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_plan_agent_is_offered_the_plan_tool() {
    let scripted = Scripted::start(vec![text_turn("hi")]).await;
    let id = scripted.session().await;
    let mut events = scripted.engine.subscribe();
    scripted
        .engine
        .prompt(scripted.prompt(&id, "hello", Delivery::Steer))
        .await
        .unwrap();
    settle(&mut events, &id).await;
    assert!(!offered(&scripted.model_bodies()[0]).contains(&PLAN));
    scripted.finish().await;
}
