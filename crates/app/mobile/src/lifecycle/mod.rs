//! Foreground, background and shut down: the app's lifecycle as the core
//! sees it.
//!
//! The app calls `App::foreground`, `App::background` and `App::shutdown`
//! from its own lifecycle callbacks. Each state machine subscribes to the
//! watch channel here and opens its streams in the foreground, closes them
//! in the background, and stops for good once the app has shut down. A shut
//! down lifecycle never moves again.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use tokio::sync::watch;

/// Where the app is in its lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AppState {
    Foreground,
    Background,
    ShutDown,
}

/// The lifecycle state every state machine subscribes to. It starts in the
/// background: an app is constructed before its first screen is shown.
#[derive(Debug)]
pub struct Lifecycle {
    state: watch::Sender<AppState>,
}

impl Default for Lifecycle {
    fn default() -> Self {
        Self::new()
    }
}

impl Lifecycle {
    #[must_use]
    pub fn new() -> Self {
        let (state, _initial) = watch::channel(AppState::Background);
        Self { state }
    }

    /// A receiver that sees every later change.
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<AppState> {
        self.state.subscribe()
    }

    #[must_use]
    pub fn current(&self) -> AppState {
        *self.state.borrow()
    }

    /// Moves to `next`. True when the state changed: a repeat of the current
    /// state, or any move after shut down, changes nothing.
    pub fn enter(&self, next: AppState) -> bool {
        self.state.send_if_modified(|state| {
            if *state == AppState::ShutDown || *state == next {
                return false;
            }
            *state = next;
            true
        })
    }
}
