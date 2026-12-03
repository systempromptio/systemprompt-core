//! When a staged update asks the person to restart, and when it stops asking.
//!
//! A pure state machine the update pill and its flow render: a ready update
//! is offered once per version; the person may put it off until later (a
//! reminder after [`DeferralPolicy::later_secs`]), until tonight (the restart
//! runs at [`DeferralPolicy::tonight_hour`] local time) or until the app
//! quits; a quit installs a ready update when the person chose so or the
//! install-on-quit preference is on. An update the instance's floor requires
//! cannot be put off: it counts down for
//! [`DeferralPolicy::required_countdown_secs`] and restarts. The host owns
//! the clock, the timers and the restart; this module only says what to do.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod clock;
mod machine;

pub use clock::{DeferralPolicy, UpdateInstant, tonight};
pub use machine::{Deferral, PromptCommand, PromptEvent, PromptState, UpdatePrompt};
