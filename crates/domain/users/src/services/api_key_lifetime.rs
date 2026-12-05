//! The lifetime ceiling of an API key.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};

use crate::error::{Result, UserError};

/// The lifetime ceiling applied to every issued key.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ApiKeyLifetime {
    max_days: Option<u32>,
}

impl ApiKeyLifetime {
    pub const fn unbounded() -> Self {
        Self { max_days: None }
    }

    pub const fn from_max_days(max_days: Option<u32>) -> Self {
        Self { max_days }
    }

    pub const fn max_days(self) -> Option<u32> {
        self.max_days
    }

    pub fn bound(
        self,
        requested: Option<DateTime<Utc>>,
        now: DateTime<Utc>,
    ) -> Result<Option<DateTime<Utc>>> {
        let Some(max_days) = self.max_days else {
            return Ok(requested);
        };
        let ceiling = now + chrono::TimeDelta::days(i64::from(max_days));
        match requested {
            None => Ok(Some(ceiling)),
            Some(at) if at > ceiling => Err(UserError::ApiKeyLifetimeExceeded {
                requested: at,
                max_days,
            }),
            Some(at) => Ok(Some(at)),
        }
    }

    pub fn issued_after(self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        self.max_days
            .map(|max_days| now - chrono::TimeDelta::days(i64::from(max_days)))
    }

    pub fn admits(self, created_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
        let Some(max_days) = self.max_days else {
            return true;
        };
        created_at.is_some_and(|at| now < at + chrono::TimeDelta::days(i64::from(max_days)))
    }
}
