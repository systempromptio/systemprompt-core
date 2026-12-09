//! The `tool_search` tool: loads held-back tools by exact name, by group or
//! by keyword (each term scores a name hit above a group hit above a
//! description hit), up to its limit, into the session's loaded list.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::cmp::Reverse;
use std::sync::Arc;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};

use super::Split;
use crate::prompt::deferred::{
    TOOL_SEARCH_DEFAULT_LIMIT, TOOL_SEARCH_DESCRIPTION, TOOL_SEARCH_MAX_LIMIT, ToolGroup,
    no_tools_matched, tool_search_schema, tools_loaded,
};
use crate::prompt::tool_names::TOOL_SEARCH;
use crate::run::inner::Inner;
use crate::run::session::meta;
use crate::tools::{Tool, ToolContext, ToolError, ToolOutput};

#[derive(Debug, Clone)]
struct Candidate {
    name: String,
    description: String,
    group: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    limit: Option<usize>,
}

pub(crate) struct ToolSearchTool {
    inner: Arc<Inner>,
    candidates: Vec<Candidate>,
    loaded: Vec<String>,
    groups: Vec<ToolGroup>,
}

impl ToolSearchTool {
    pub(crate) fn new(inner: Arc<Inner>, split: &Split) -> Self {
        let candidates = split
            .deferred
            .iter()
            .map(|tool| Candidate {
                name: tool.name().to_owned(),
                description: tool.tool.description(),
                group: tool.group.clone(),
            })
            .collect();
        let loaded = split
            .active
            .iter()
            .map(|tool| tool.name().to_owned())
            .collect();
        Self {
            inner,
            candidates,
            loaded,
            groups: split.groups.clone(),
        }
    }

    fn found(&self, input: &Input) -> Vec<&Candidate> {
        let limit = input
            .limit
            .unwrap_or(TOOL_SEARCH_DEFAULT_LIMIT)
            .clamp(1, TOOL_SEARCH_MAX_LIMIT);
        let group = input
            .group
            .as_deref()
            .map(str::trim)
            .filter(|group| !group.is_empty());
        let in_group = |candidate: &&Candidate| {
            group.is_none_or(|group| candidate.group.eq_ignore_ascii_case(group))
        };
        let mut found: Vec<&Candidate> = Vec::new();
        for name in &input.names {
            let hit = self
                .candidates
                .iter()
                .find(|candidate| candidate.name.eq_ignore_ascii_case(name.trim()));
            if let Some(candidate) = hit
                && !found.iter().any(|known| known.name == candidate.name)
            {
                found.push(candidate);
            }
        }
        let query = input.query.as_deref().map(terms).unwrap_or_default();
        let mut scored: Vec<(usize, &Candidate)> = self
            .candidates
            .iter()
            .filter(in_group)
            .map(|candidate| (score(candidate, &query), candidate))
            .filter(|(points, _)| query.is_empty() || *points > 0)
            .collect();
        if query.is_empty() && group.is_none() {
            scored.clear();
        }
        scored.sort_by_key(|(points, _)| Reverse(*points));
        for (_, candidate) in scored {
            if !found.iter().any(|known| known.name == candidate.name) {
                found.push(candidate);
            }
        }
        found.truncate(limit);
        found
    }
}

fn terms(query: &str) -> Vec<String> {
    query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn score(candidate: &Candidate, terms: &[String]) -> usize {
    let name = candidate.name.to_lowercase();
    let description = candidate.description.to_lowercase();
    let group = candidate.group.to_lowercase();
    terms
        .iter()
        .map(|term| {
            let mut points = 0;
            if name.contains(term.as_str()) {
                points += 3;
            }
            if group == *term {
                points += 2;
            }
            if description.contains(term.as_str()) {
                points += 1;
            }
            points
        })
        .sum()
}

#[async_trait]
impl Tool for ToolSearchTool {
    fn name(&self) -> &str {
        TOOL_SEARCH
    }

    fn description(&self) -> String {
        TOOL_SEARCH_DESCRIPTION.to_owned()
    }

    // JSON: the tool's input schema is JSON Schema, sent to the model as it is.
    fn schema(&self) -> Value {
        let groups: Vec<&str> = self
            .groups
            .iter()
            .map(|group| group.name.as_str())
            .collect();
        tool_search_schema(&groups)
    }

    // JSON: the object the model wrote, read into this tool's input.
    async fn run(&self, input: Value, ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        let input: Input =
            serde_json::from_value(input).map_err(|error| ToolError::malformed("", error))?;
        let already: Vec<&str> = input
            .names
            .iter()
            .filter_map(|name| {
                self.loaded
                    .iter()
                    .find(|loaded| loaded.eq_ignore_ascii_case(name.trim()))
            })
            .map(String::as_str)
            .collect();
        let found = self.found(&input);
        if found.is_empty() {
            let text = if already.is_empty() {
                no_tools_matched(&self.groups)
            } else {
                tools_loaded(&[], &already)
            };
            return Ok(ToolOutput::new("No tools loaded", text));
        }
        let names: Vec<String> = found.iter().map(|tool| tool.name.clone()).collect();
        if let Err(error) =
            meta::activate_tools(&self.inner.db, &ctx.session_id, names.clone()).await
        {
            tracing::warn!(session = %ctx.session_id, error = %error.describe(), "deferred tools were not loaded");
            return Err(ToolError::failed("the tools could not be loaded"));
        }
        let listed: Vec<(&str, &str)> = found
            .iter()
            .map(|tool| (tool.name.as_str(), tool.description.as_str()))
            .collect();
        let title = format!("Loaded {} tools", names.len());
        let metadata = json!({ "loaded": names });
        Ok(ToolOutput::new(title, tools_loaded(&listed, &already)).with_metadata(metadata))
    }
}
