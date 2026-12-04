//! How much of a session's history the transcript holds: the messages shown
//! and how many earlier ones are still on the instance.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// The transcript's window over the history. `earlier` counts the messages
/// before the first one shown; `loading_earlier` while a page of them is read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HistoryWindow {
    pub shown: usize,
    pub earlier: usize,
    pub loading_earlier: bool,
}

impl HistoryWindow {
    #[must_use]
    pub const fn has_earlier(&self) -> bool {
        self.earlier > 0
    }
}
