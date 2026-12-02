//! The task settings a person keeps on this device, as the settings tools read
//! and propose them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use crate::model::ChatSettings;

pub const UNAVAILABLE: &str = "This setting is not available here.";
const MEANING: &str = "On, tasks on this computer keep running while the app is closed; off, they run only while the app is open.";

/// Whether this device's tasks keep running while the app is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TaskSettings {
    #[serde(default)]
    pub background: bool,
}

impl TaskSettings {
    pub fn describe(self) -> String {
        let state = if self.background { "on" } else { "off" };
        format!("Keep running tasks with the app closed: {state}. {MEANING}")
    }

    pub const fn propose(self, background: bool) -> ChatSettings {
        ChatSettings {
            background,
            before: self.background,
        }
    }

    pub const fn accepted(proposal: ChatSettings) -> Self {
        Self {
            background: proposal.background,
        }
    }
}
