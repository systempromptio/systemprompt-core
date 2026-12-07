//! Reading [`SessionListQuery`] and the calling surface from a query string.
//!
//! The filters are lists: `states` and `modes` may repeat
//! (`?states=running&states=idle`) or carry comma-separated values;
//! `archived=true` lists the archived sessions and `schedule=<id>` the
//! sessions one schedule started, `origin=conversation|schedule` only the
//! conversations or only the scheduled runs. A key
//! the query does not name is refused, as the type's `deny_unknown_fields`
//! refuses it in a body. The mode report takes one `surface`, the web console
//! when none is named.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Deserialize;
use serde::de::IntoDeserializer;
use systemprompt_agent_runs::SessionsError;
use systemprompt_models::sessions::{ClientSurface, SessionListQuery};

fn value<'de, T: Deserialize<'de>>(key: &str, raw: &'de str) -> Result<T, SessionsError> {
    let text: serde::de::value::StrDeserializer<'_, serde::de::value::Error> =
        raw.into_deserializer();
    T::deserialize(text).map_err(|source| SessionsError::FilterValue {
        key: key.to_owned(),
        source,
    })
}

fn flag(key: &str, raw: &str) -> Result<bool, SessionsError> {
    match raw {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(SessionsError::FilterValue {
            key: key.to_owned(),
            source: serde::de::Error::custom("expected true or false"),
        }),
    }
}

pub(super) fn surface_query(pairs: &[(String, String)]) -> Result<ClientSurface, SessionsError> {
    let mut surface = ClientSurface::Web;
    for (key, raw) in pairs {
        match key.as_str() {
            "surface" => surface = value(key, raw)?,
            other => {
                return Err(SessionsError::UnknownFilter {
                    field: other.to_owned(),
                });
            },
        }
    }
    Ok(surface)
}

pub(super) fn list_query(pairs: &[(String, String)]) -> Result<SessionListQuery, SessionsError> {
    let mut query = SessionListQuery::default();
    for (key, raw) in pairs {
        match key.as_str() {
            "states" => {
                for item in raw.split(',').filter(|s| !s.is_empty()) {
                    query.states.push(value(key, item)?);
                }
            },
            "modes" => {
                for item in raw.split(',').filter(|s| !s.is_empty()) {
                    query.modes.push(value(key, item)?);
                }
            },
            "archived" => query.archived = flag(key, raw)?,
            "schedule" => query.schedule = Some(value(key, raw)?),
            "origin" => query.origin = Some(value(key, raw)?),
            "cursor" => query.cursor = Some(raw.clone()),
            "limit" => {
                query.limit = Some(
                    raw.parse()
                        .map_err(|_not_a_count| SessionsError::FilterLimit { raw: raw.clone() })?,
                );
            },
            other => {
                return Err(SessionsError::UnknownFilter {
                    field: other.to_owned(),
                });
            },
        }
    }
    Ok(query)
}
