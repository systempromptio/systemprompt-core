//! Foreground and background: the app reports which, and every machine that
//! holds a stream closes it in the background and resumes it in the
//! foreground.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use tokio::sync::watch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Foreground,
    Background,
}

/// The app's presence, shared by every machine of one signed-in session.
#[derive(Debug, Clone)]
pub struct Lifecycle {
    sender: Arc<watch::Sender<Presence>>,
}

impl Default for Lifecycle {
    fn default() -> Self {
        Self::new(Presence::Foreground)
    }
}

impl Lifecycle {
    #[must_use]
    pub fn new(initial: Presence) -> Self {
        let (sender, _receiver) = watch::channel(initial);
        Self {
            sender: Arc::new(sender),
        }
    }

    pub fn foreground(&self) {
        self.sender.send_replace(Presence::Foreground);
    }

    pub fn background(&self) {
        self.sender.send_replace(Presence::Background);
    }

    #[must_use]
    pub fn presence(&self) -> Presence {
        *self.sender.borrow()
    }

    #[must_use]
    pub fn watch(&self) -> watch::Receiver<Presence> {
        self.sender.subscribe()
    }
}
