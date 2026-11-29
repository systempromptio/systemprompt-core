//! The brain's own types reduced to the brain screen's models. The client
//! layer may not name the members layer, so the reductions live here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_engine::run::extension::EnabledExtensions;

use crate::client::screen::brain::{Availability, BrainFailure, FactFilter, PAGE_SIZE};
use crate::members::brain::client::FactQuery;
use crate::members::brain::error::BrainError;
use crate::members::brain::extension::BRAIN_EXTENSION;
use crate::members::brain::service::BrainStatus;

impl From<(Option<&EnabledExtensions>, BrainStatus)> for Availability {
    fn from((enabled, status): (Option<&EnabledExtensions>, BrainStatus)) -> Self {
        if !enabled.is_some_and(|enabled| enabled.contains(&BRAIN_EXTENSION)) {
            return Self::Withheld;
        }
        match status {
            BrainStatus::Detached => Self::Detached,
            BrainStatus::Checking => Self::Checking,
            BrainStatus::Disabled => Self::Disabled,
            BrainStatus::Enabled => Self::Ready,
        }
    }
}

impl From<&BrainError> for BrainFailure {
    fn from(error: &BrainError) -> Self {
        match error {
            BrainError::NoInstance => Self::NoInstance,
            BrainError::Unconfirmed => Self::Unconfirmed,
            BrainError::Disabled => Self::Disabled,
            BrainError::NotFound { .. } => Self::NotFound,
            BrainError::Forbidden { .. } => Self::Forbidden,
            BrainError::Tombstoned { .. } => Self::Tombstoned,
            BrainError::Conflict { .. } => Self::Conflict,
            BrainError::Invalid { .. } | BrainError::InvalidInput { .. } => Self::Invalid,
            BrainError::Client(error) => Self::of_client(error),
        }
    }
}

impl From<(&FactFilter, Option<String>)> for FactQuery {
    fn from((filter, after): (&FactFilter, Option<String>)) -> Self {
        Self {
            kind: filter.kind.clone(),
            subject: filter.subject.clone(),
            statuses: filter.statuses.clone(),
            limit: Some(PAGE_SIZE),
            after,
            ..Self::default()
        }
    }
}
