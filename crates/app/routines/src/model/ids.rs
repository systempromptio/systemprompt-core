//! Typed identifiers of routines, runs and the sync protocol.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize};

use crate::RoutinesError;

macro_rules! routine_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn try_new(value: impl Into<String>) -> Result<Self, RoutinesError> {
                let value = value.into();
                if value.is_empty() {
                    return Err(RoutinesError::EmptyId { kind: stringify!($name) });
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let value = String::deserialize(deserializer)?;
                Self::try_new(value).map_err(serde::de::Error::custom)
            }
        }
    };
}

routine_id!(
    /// The name a routines backend registered under, such as `local` or `farm`.
    BackendId
);
routine_id!(
    /// A routine, by its backend's own id.
    RoutineId
);
routine_id!(
    /// A run, by its backend's own id.
    RunId
);
routine_id!(
    /// A question a running run asks; an answer names it.
    QuestionId
);
routine_id!(
    /// A device that runs local routines: its relay peer id.
    DeviceId
);
routine_id!(
    /// One change waiting in the outbox.
    OutboxOpId
);
routine_id!(
    /// The Governance account a local routine belongs to.
    SyncAccountId
);
routine_id!(
    /// A pending request of the routines chat tools.
    ChatRequestId
);
routine_id!(
    /// The chat session a routines chat request came from.
    ChatSessionId
);

impl OutboxOpId {
    pub fn fresh() -> Self {
        Self(uuid::Uuid::new_v4().to_string())
    }
}
