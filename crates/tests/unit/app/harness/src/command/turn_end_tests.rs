use systemprompt_harness::command::TurnEnd;

const SETTLED: TurnEnd = TurnEnd {
    idle: true,
    asks_open: false,
    desk_open: false,
    queued: false,
};

#[test]
fn an_idle_turn_with_nothing_waiting_ends_with_its_turn() {
    assert!(SETTLED.releases());
}

#[test]
fn a_turn_with_a_permission_or_question_open_does_not_end() {
    let open = TurnEnd {
        asks_open: true,
        ..SETTLED
    };
    assert!(!open.releases());
}

#[test]
fn a_turn_with_a_desk_request_open_does_not_end() {
    let open = TurnEnd {
        desk_open: true,
        ..SETTLED
    };
    assert!(!open.releases());
}

#[test]
fn a_turn_with_a_command_queued_does_not_end() {
    let queued = TurnEnd {
        queued: true,
        ..SETTLED
    };
    assert!(!queued.releases());
}

#[test]
fn a_running_turn_does_not_end() {
    let running = TurnEnd {
        idle: false,
        ..SETTLED
    };
    assert!(!running.releases());
}
