//! Every contract fixture decodes and encodes back to the same JSON.

use serde::Serialize;
use serde::de::DeserializeOwned;
use systemprompt_routines::model::{
    ChatAnswer, ChatPending, ChatRequest, Routine, RoutineCapabilities, RoutineDefinition,
    RoutineFailure, RoutineInstructions, RoutineRun, RoutineRunPage, RoutineTranscript,
};
use systemprompt_routines::store::StoredRoutines;

use crate::fixtures::{CAPABILITIES, CHAT_REQUEST, DEFINITION, ROUTINE, RUN, TestResult};

fn round_trip<T: Serialize + DeserializeOwned>(json: &str) -> TestResult {
    let original: serde_json::Value = serde_json::from_str(json)?;
    let decoded: T = serde_json::from_value(original.clone())?;
    let encoded = serde_json::to_value(&decoded)?;
    assert_eq!(encoded, original);
    Ok(())
}

#[test]
fn a_definition_round_trips_with_unknown_keys() -> TestResult {
    round_trip::<RoutineDefinition>(DEFINITION)
}

#[test]
fn a_run_round_trips() -> TestResult {
    round_trip::<RoutineRun>(RUN)
}

#[test]
fn a_routine_round_trips() -> TestResult {
    round_trip::<Routine>(ROUTINE)
}

#[test]
fn capabilities_round_trip() -> TestResult {
    round_trip::<RoutineCapabilities>(CAPABILITIES)
}

#[test]
fn a_chat_request_keeps_absent_and_null_apart() -> TestResult {
    round_trip::<ChatRequest>(CHAT_REQUEST)?;
    let pending = format!(r#"{{"requests":[{CHAT_REQUEST}]}}"#);
    round_trip::<ChatPending>(&pending)?;
    round_trip::<ChatAnswer>(r#"{"id":"req_1","text":"Saved.","error":false}"#)
}

#[test]
fn failures_transcripts_and_pages_round_trip() -> TestResult {
    round_trip::<RoutineFailure>(
        r#"{"code":"not-found","message":"No such routine.","retryable":false,"fields":{"name":"Enter a name."}}"#,
    )?;
    round_trip::<RoutineTranscript>(
        r#"{"result":"Done.","log":"ok","usage":{"cost":{"amount":1.5,"currency":"EUR"},"turns":3,"duration":4000}}"#,
    )?;
    let page = format!(r#"{{"items":[{RUN}],"next":"cursor-2"}}"#);
    round_trip::<RoutineRunPage>(&page)
}

#[test]
fn every_instruction_kind_decodes() -> TestResult {
    let kinds = [
        r#"{"kind":"prompt","text":"a"}"#,
        r#"{"kind":"skill","skill":"s"}"#,
        r#"{"kind":"agent","agent":"x","input":"y"}"#,
        r#"{"kind":"command","command":"ls"}"#,
    ];
    for kind in kinds {
        round_trip::<RoutineInstructions>(kind)?;
    }
    assert!(
        serde_json::from_str::<RoutineInstructions>(r#"{"kind":"shell","command":"ls"}"#).is_err()
    );
    Ok(())
}

#[test]
fn an_empty_id_is_refused() {
    let json = RUN.replace("\"ses_123\" }", "\"\" }");
    assert!(serde_json::from_str::<RoutineRun>(&json).is_err());
}

#[test]
fn a_stored_state_round_trips_with_an_unclaimed_owner() -> TestResult {
    let json = format!(
        r#"{{"routines":[{{"id":"rtn_1","definition":{DEFINITION},"updated":1,"owner":null,"revision":2}},
        {{"id":"rtn_2","definition":{DEFINITION},"updated":1,"owner":{{"device":"aaaa","name":"Mac A"}},"retrying":{{"due":5,"attempt":1}}}}],
        "runs":[{{"id":"occ_1","routine":"rtn_1","trigger":"schedule","title":"t","state":"missed","reason":"closed","viewed":false,"due":4}}],
        "outbox":[{{"id":"op_1","kind":"delete","routine":"rtn_3","revision":4,"account":"acc"}}],
        "sync":{{"account":"acc","cursor":"c1"}},"events":{{"rtn_1":{{"key":"k","cursor":"e1"}}}}}}"#
    );
    round_trip::<StoredRoutines>(&json)
}
