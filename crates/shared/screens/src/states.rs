//! [`ScreenState`]: the states a screen can be drawn in (rule E1), and
//! [`ScreenStates`], which a screen model implements so a tour can list the
//! cells a screen owes and fail on a missing one.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// A state a screen is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ScreenState {
    Loading,
    Empty,
    Partial,
    Error,
    Offline,
    Streaming,
    Denied,
    Stale,
    Ready,
}

impl ScreenState {
    pub const ALL: [Self; 9] = [
        Self::Loading,
        Self::Empty,
        Self::Partial,
        Self::Error,
        Self::Offline,
        Self::Streaming,
        Self::Denied,
        Self::Stale,
        Self::Ready,
    ];
}

/// A screen model's E1 states: `STATES` lists every state the model can be
/// in, `screen_state` the one it is in now (always one of `STATES`).
pub trait ScreenStates {
    const STATES: &'static [ScreenState];

    fn screen_state(&self) -> ScreenState;

    #[must_use]
    fn missing_cells(covered: &[ScreenState]) -> Vec<ScreenState> {
        Self::STATES
            .iter()
            .copied()
            .filter(|state| !covered.contains(state))
            .collect()
    }
}
