//! The `where` argument: typed property values a document must carry.
//!
//! A map, never a query: each key must be a property some space declares, or
//! the call is refused naming the declared ones. An unset value asks for "not
//! set", as dynbrain's filter does; any other value must be carried as written.
//! The search applies it inside its SQL and a list applies the same rule with
//! [`PropertyFilter::admits`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{BTreeMap, BTreeSet};

use systemprompt_models::knowledge::{PropertyValue, PropertyValues};

/// A property a filter named that no space declares.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the property {name} is not declared; declared: {declared}")]
pub struct UndeclaredProperty {
    pub name: String,
    pub declared: String,
}

/// The property values a document must carry, and the ones it must not set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PropertyFilter {
    pub carried: BTreeMap<String, PropertyValue>,
    pub unset: Vec<String>,
}

impl PropertyFilter {
    pub fn parse(
        filter: &PropertyValues,
        declared: &BTreeSet<String>,
    ) -> Result<Self, UndeclaredProperty> {
        let mut parsed = Self::default();
        for (key, value) in filter {
            if !declared.contains(key) {
                let known: Vec<&str> = declared.iter().map(String::as_str).collect();
                return Err(UndeclaredProperty {
                    name: key.clone(),
                    declared: if known.is_empty() {
                        "none".to_owned()
                    } else {
                        known.join(", ")
                    },
                });
            }
            if is_blank(value) {
                parsed.unset.push(key.clone());
            } else {
                parsed.carried.insert(key.clone(), value.clone());
            }
        }
        Ok(parsed)
    }

    pub fn is_empty(&self) -> bool {
        self.carried.is_empty() && self.unset.is_empty()
    }

    pub fn admits(&self, properties: &PropertyValues) -> bool {
        let carries = self
            .carried
            .iter()
            .all(|(key, value)| properties.get(key) == Some(value));
        let sets_one = self
            .unset
            .iter()
            .any(|key| properties.get(key).is_some_and(|value| !is_blank(value)));
        carries && !sets_one
    }
}

pub const fn is_blank(value: &PropertyValue) -> bool {
    match value {
        PropertyValue::Null | PropertyValue::Bool(false) => true,
        PropertyValue::Text(text) => text.is_empty(),
        PropertyValue::List(items) => items.is_empty(),
        _ => false,
    }
}
