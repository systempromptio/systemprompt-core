//! The event types a host serves and the toolset that owns each.
//!
//! Built once at start. Two toolsets declaring one event name, or a type whose
//! input schema annotates a property with `x-mcp-header`, fail the start: the
//! host validates no `Mcp-Param-*` headers, so such a type could not be
//! subscribed to correctly.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use systemprompt_extension::mcp::McpToolset;
use systemprompt_identifiers::McpServerId;
use systemprompt_models::mcp::ToolsetEventType;

use super::super::catalog::ToolsetHostError;

/// One served event type and the index of the toolset that owns it.
#[derive(Debug, Clone)]
pub struct HostedEventType {
    pub event: ToolsetEventType,
    pub toolset: usize,
}

#[derive(Debug, Clone, Default)]
pub struct HostedEvents {
    types: BTreeMap<String, HostedEventType>,
}

impl HostedEvents {
    pub fn build(
        server: &McpServerId,
        toolsets: &[Box<dyn McpToolset>],
    ) -> Result<Self, ToolsetHostError> {
        let mut types: BTreeMap<String, HostedEventType> = BTreeMap::new();
        for (index, toolset) in toolsets.iter().enumerate() {
            for event in toolset.event_types() {
                if event.annotates_headers() {
                    return Err(ToolsetHostError::HeaderAnnotatedEvent {
                        server: server.clone(),
                        event: event.name,
                    });
                }
                if let Some(existing) = types.get(&event.name) {
                    return Err(ToolsetHostError::DuplicateEvent {
                        server: server.clone(),
                        event: event.name,
                        first: toolsets[existing.toolset].id().to_owned(),
                        second: toolset.id().to_owned(),
                    });
                }
                types.insert(
                    event.name.clone(),
                    HostedEventType {
                        event,
                        toolset: index,
                    },
                );
            }
        }
        Ok(Self { types })
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&HostedEventType> {
        self.types.get(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = &HostedEventType> {
        self.types.values()
    }
}
