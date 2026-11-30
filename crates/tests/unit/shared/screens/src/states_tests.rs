//! `ScreenStates` on a fixture model: the states it declares, the one it is
//! in, and the cells a tour is missing.

use systemprompt_harness::client::screen::states::{ScreenState, ScreenStates};

enum Fixture {
    Loading,
    Empty,
    Failed,
    Rows(usize),
}

impl ScreenStates for Fixture {
    const STATES: &'static [ScreenState] = &[
        ScreenState::Loading,
        ScreenState::Empty,
        ScreenState::Error,
        ScreenState::Ready,
    ];

    fn screen_state(&self) -> ScreenState {
        match self {
            Self::Loading => ScreenState::Loading,
            Self::Empty | Self::Rows(0) => ScreenState::Empty,
            Self::Failed => ScreenState::Error,
            Self::Rows(_) => ScreenState::Ready,
        }
    }
}

#[test]
fn the_current_state_is_a_declared_one() {
    for model in [
        Fixture::Loading,
        Fixture::Empty,
        Fixture::Failed,
        Fixture::Rows(0),
        Fixture::Rows(3),
    ] {
        assert!(Fixture::STATES.contains(&model.screen_state()));
    }
}

#[test]
fn a_tour_missing_a_cell_is_told_which() {
    assert_eq!(
        Fixture::missing_cells(&[ScreenState::Loading, ScreenState::Ready]),
        vec![ScreenState::Empty, ScreenState::Error]
    );
    assert!(Fixture::missing_cells(&ScreenState::ALL).is_empty());
}

#[test]
fn every_state_is_named_once() {
    let mut all = ScreenState::ALL.to_vec();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 9);
}
