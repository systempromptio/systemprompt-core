//! One read the views wait on: not asked yet, in flight, answered or failed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::brain::BrainFact;
use systemprompt_models::brain::client::FactWhy;

use super::failure::BrainFailure;
use crate::states::{ScreenState, ScreenStates};

/// The state of one read.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Load<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Failed(BrainFailure),
}

impl<T> Load<T> {
    #[must_use]
    pub fn settle(result: Result<T, BrainFailure>) -> Self {
        match result {
            Ok(value) => Self::Ready(value),
            Err(failure) => Self::Failed(failure),
        }
    }

    #[must_use]
    pub const fn ready(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    #[must_use]
    pub const fn failure(&self) -> Option<BrainFailure> {
        match self {
            Self::Failed(failure) => Some(*failure),
            _ => None,
        }
    }
}

/// Whether an answered read holds nothing to show, so a view draws its empty
/// state: a list with no item. A single record is never empty.
pub trait Contents {
    fn is_empty(&self) -> bool;
}

impl<T> Contents for Vec<T> {
    fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }
}

impl Contents for BrainFact {
    fn is_empty(&self) -> bool {
        false
    }
}

impl Contents for FactWhy {
    fn is_empty(&self) -> bool {
        false
    }
}

impl<T: Contents> ScreenStates for Load<T> {
    const STATES: &'static [ScreenState] = &[
        ScreenState::Loading,
        ScreenState::Empty,
        ScreenState::Error,
        ScreenState::Offline,
        ScreenState::Denied,
        ScreenState::Ready,
    ];

    fn screen_state(&self) -> ScreenState {
        match self {
            Self::Idle | Self::Loading => ScreenState::Loading,
            Self::Ready(value) if value.is_empty() => ScreenState::Empty,
            Self::Ready(_) => ScreenState::Ready,
            Self::Failed(BrainFailure::Forbidden) => ScreenState::Denied,
            Self::Failed(BrainFailure::Unreachable) => ScreenState::Offline,
            Self::Failed(_) => ScreenState::Error,
        }
    }
}
