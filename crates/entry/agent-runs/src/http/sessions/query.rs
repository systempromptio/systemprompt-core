//! Reading [`SessionListQuery`] from a query string.
//!
//! The filters are lists: `states` and `modes` may repeat
//! (`?states=running&states=idle`) or carry comma-separated values. A key
//! the query does not name is refused, as the type's `deny_unknown_fields`
//! refuses it in a body.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Deserialize;
use serde::de::IntoDeserializer;
use systemprompt_agent_runs::SessionsError;
use systemprompt_models::sessions::SessionListQuery;

fn value<'de, T: Deserialize<'de>>(key: &str, raw: &'de str) -> Result<T, SessionsError> {
    let text: serde::de::value::StrDeserializer<'_, serde::de::value::Error> =
        raw.into_deserializer();
    T::deserialize(text).map_err(|source| SessionsError::FilterValue {
        key: key.to_owned(),
        source,
    })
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
