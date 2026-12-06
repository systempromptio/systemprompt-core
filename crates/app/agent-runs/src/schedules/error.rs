//! [`ScheduleError`]: every failure of the schedule store and of firing a
//! schedule.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use croner::errors::CronError;
use systemprompt_identifiers::{AgentName, ScheduledJobId};
use systemprompt_models::api::KeysetCursorError;
use systemprompt_traits::{BoxedSource, RegistryError, RepositoryError};
use thiserror::Error;

use crate::remote::{ChoiceRefused, RemoteStartError};

pub const MAX_SCHEDULE_NAME_LEN: usize = 200;

/// Every failure of the schedule store and of firing a schedule.
///
/// A schedule another user owns is reported as `NotFound`, as an unknown one
/// is, so its existence is not disclosed.
#[derive(Debug, Error)]
pub enum ScheduleError {
    #[error("schedule {0} not found")]
    NotFound(ScheduledJobId),

    #[error("a schedule's name is 1 to {MAX_SCHEDULE_NAME_LEN} characters")]
    InvalidName,

    #[error("a schedule's prompt must not be empty")]
    EmptyPrompt,

    #[error("agent {0} is not an enabled agent of this instance")]
    UnknownAgent(AgentName),

    #[error("the schedule's owner may not run agent {0}")]
    AgentNotPermitted(AgentName),

    #[error("the agent registry could not be read: {0}")]
    AgentRegistry(#[source] RegistryError),

    #[error("the schedule's owner could not be read")]
    OwnerLookup(#[source] BoxedSource),

    #[error("cadence {cron:?} is not a cron expression that fires: {source}")]
    InvalidCadence {
        cron: String,
        #[source]
        source: CronError,
    },

    #[error("time zone {zone:?} is not an IANA time zone name")]
    InvalidTimeZone {
        zone: String,
        #[source]
        source: chrono_tz::ParseError,
    },

    #[error("the schedule's model was refused: {0}")]
    Choice(#[from] ChoiceRefused),

    #[error("schedule list cursor is malformed: {0}")]
    MalformedCursor(#[source] KeysetCursorError),

    #[error("the schedule's Remote session did not start: {0}")]
    Remote(#[from] RemoteStartError),

    #[error("stored schedule value is invalid: {column} = {value:?}")]
    Corrupt { column: &'static str, value: String },

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("repository error: {0}")]
    Repository(#[from] RepositoryError),
}

impl From<sqlx::Error> for ScheduleError {
    fn from(error: sqlx::Error) -> Self {
        Self::Repository(RepositoryError::from(error))
    }
}

pub type ScheduleResult<T> = Result<T, ScheduleError>;
