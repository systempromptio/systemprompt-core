//! The update prompt's states, the events that move them and what the host
//! does on each move.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::clock::{DeferralPolicy, UpdateInstant, tonight};

/// How the person put a ready update off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deferral {
    Later,
    Tonight,
    OnQuit,
}

/// Where the update prompt stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "prompt", rename_all = "snake_case")]
pub enum PromptState {
    #[default]
    Idle,
    Offered {
        version: String,
    },
    Deferred {
        version: String,
        deferral: Deferral,
        until: Option<UpdateInstant>,
    },
    Countdown {
        version: String,
        restart_at: UpdateInstant,
    },
    Restarting {
        version: String,
    },
}

impl PromptState {
    #[must_use]
    pub fn version(&self) -> Option<&str> {
        match self {
            Self::Idle => None,
            Self::Offered { version }
            | Self::Deferred { version, .. }
            | Self::Countdown { version, .. }
            | Self::Restarting { version } => Some(version),
        }
    }
}

/// What happened that the update prompt answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptEvent {
    Ready {
        version: String,
        required: bool,
        now: UpdateInstant,
    },
    Defer {
        deferral: Deferral,
        now: UpdateInstant,
        utc_offset_secs: i32,
    },
    RestartNow,
    RestartFailed,
    Tick {
        now: UpdateInstant,
    },
    QuitRequested,
    Cleared,
}

/// What the host does after a move.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum PromptCommand {
    ShowPill { version: String, required: bool },
    HidePill,
    Announce { version: String },
    ArmTimer { at: UpdateInstant },
    Restart { version: String },
    InstallOnQuit { version: String },
    Quit,
}

/// The update prompt: its policy, its state and the version last announced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdatePrompt {
    pub policy: DeferralPolicy,
    pub state: PromptState,
    pub announced: Option<String>,
}

impl UpdatePrompt {
    #[must_use]
    pub const fn new(policy: DeferralPolicy, announced: Option<String>) -> Self {
        Self {
            policy,
            state: PromptState::Idle,
            announced,
        }
    }

    #[must_use]
    pub const fn seconds_left(&self, now: UpdateInstant) -> Option<u64> {
        match &self.state {
            PromptState::Countdown { restart_at, .. } => Some(now.until(*restart_at)),
            _ => None,
        }
    }

    #[must_use]
    pub const fn can_defer(&self) -> bool {
        matches!(
            self.state,
            PromptState::Offered { .. } | PromptState::Deferred { .. }
        )
    }

    pub fn handle(&mut self, event: PromptEvent) -> Vec<PromptCommand> {
        match event {
            PromptEvent::Ready {
                version,
                required,
                now,
            } => self.ready(version, required, now),
            PromptEvent::Defer {
                deferral,
                now,
                utc_offset_secs,
            } => self.defer(deferral, now, utc_offset_secs),
            PromptEvent::RestartNow => self.restart(),
            PromptEvent::RestartFailed => self.restart_failed(),
            PromptEvent::Tick { now } => self.tick(now),
            PromptEvent::QuitRequested => self.quit(),
            PromptEvent::Cleared => {
                self.state = PromptState::Idle;
                vec![PromptCommand::HidePill]
            },
        }
    }

    fn ready(&mut self, version: String, required: bool, now: UpdateInstant) -> Vec<PromptCommand> {
        if matches!(self.state, PromptState::Restarting { .. }) {
            return Vec::new();
        }
        let same = self.state.version() == Some(version.as_str());
        if same && !required && !matches!(self.state, PromptState::Idle) {
            return Vec::new();
        }
        if same && matches!(self.state, PromptState::Countdown { .. }) {
            return Vec::new();
        }
        let mut commands = vec![PromptCommand::ShowPill {
            version: version.clone(),
            required,
        }];
        if self.announced.as_deref() != Some(version.as_str()) {
            self.announced = Some(version.clone());
            commands.push(PromptCommand::Announce {
                version: version.clone(),
            });
        }
        self.state = if required {
            let restart_at = now.after(self.policy.required_countdown_secs);
            commands.push(PromptCommand::ArmTimer { at: restart_at });
            PromptState::Countdown {
                version,
                restart_at,
            }
        } else {
            PromptState::Offered { version }
        };
        commands
    }

    fn defer(&mut self, deferral: Deferral, now: UpdateInstant, offset: i32) -> Vec<PromptCommand> {
        if !self.can_defer() {
            return Vec::new();
        }
        let Some(version) = self.state.version().map(str::to_owned) else {
            return Vec::new();
        };
        let until = match deferral {
            Deferral::Later => Some(now.after(self.policy.later_secs)),
            Deferral::Tonight => Some(tonight(now, offset, self.policy.tonight_hour)),
            Deferral::OnQuit => None,
        };
        self.state = PromptState::Deferred {
            version,
            deferral,
            until,
        };
        until
            .map(|at| PromptCommand::ArmTimer { at })
            .into_iter()
            .collect()
    }

    fn restart(&mut self) -> Vec<PromptCommand> {
        match &self.state {
            PromptState::Idle | PromptState::Restarting { .. } => Vec::new(),
            other => {
                let version = other.version().unwrap_or_default().to_owned();
                self.state = PromptState::Restarting {
                    version: version.clone(),
                };
                vec![PromptCommand::Restart { version }]
            },
        }
    }

    fn restart_failed(&mut self) -> Vec<PromptCommand> {
        let PromptState::Restarting { version } = &self.state else {
            return Vec::new();
        };
        let version = version.clone();
        self.state = PromptState::Offered {
            version: version.clone(),
        };
        vec![PromptCommand::ShowPill {
            version,
            required: false,
        }]
    }

    fn tick(&mut self, now: UpdateInstant) -> Vec<PromptCommand> {
        match &self.state {
            PromptState::Countdown { restart_at, .. } if *restart_at <= now => self.restart(),
            PromptState::Deferred {
                deferral: Deferral::Tonight,
                until: Some(at),
                ..
            } if *at <= now => self.restart(),
            PromptState::Deferred {
                version,
                deferral: Deferral::Later,
                until: Some(at),
            } if *at <= now => {
                let version = version.clone();
                self.state = PromptState::Offered {
                    version: version.clone(),
                };
                vec![PromptCommand::Announce { version }]
            },
            _ => Vec::new(),
        }
    }

    fn quit(&mut self) -> Vec<PromptCommand> {
        let installs = match &self.state {
            PromptState::Idle | PromptState::Restarting { .. } => false,
            PromptState::Deferred {
                deferral: Deferral::OnQuit,
                ..
            }
            | PromptState::Countdown { .. } => true,
            PromptState::Offered { .. } | PromptState::Deferred { .. } => {
                self.policy.install_on_quit
            },
        };
        match self.state.version().filter(|_| installs).map(str::to_owned) {
            Some(version) => {
                self.state = PromptState::Restarting {
                    version: version.clone(),
                };
                vec![PromptCommand::InstallOnQuit { version }]
            },
            None => vec![PromptCommand::Quit],
        }
    }
}
