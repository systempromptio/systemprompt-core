//! Deferred tools: an agent with an `eager` filter is sent only the tools it
//! names, followed by the tools the session has loaded, in the order it loaded
//! them; every other permitted tool is held back and listed by group. The
//! `tool_search` tool loads held-back tools by exact name, by group or by
//! keyword, and a call to a held-back tool loads it instead of running it.
//! Loading never widens what the agent may use: only permitted tools are held
//! back. The `skill` tool is never held back, since the skills listing in the
//! system prompt names it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod search;

use std::sync::Arc;

use systemprompt_models::session::rules::wildcard;

use crate::config::ToolFilter;
use crate::prompt::deferred::{CORE_GROUP, ToolGroup};
use crate::prompt::tool_names::SKILL;
use crate::run::extension::ExtensionTool;
use crate::tools::Tool;

pub(crate) use search::ToolSearchTool;

#[derive(Clone)]
pub(crate) struct Offered {
    pub(crate) tool: Arc<dyn Tool>,
    pub(crate) group: String,
    pub(crate) extension: Option<ExtensionTool>,
}

impl Offered {
    pub(crate) fn core(tool: Arc<dyn Tool>) -> Self {
        Self {
            tool,
            group: CORE_GROUP.to_owned(),
            extension: None,
        }
    }

    pub(crate) fn extension(offered: &ExtensionTool) -> Self {
        let group = offered
            .group
            .map_or_else(|| name_group(offered.tool.name()), str::to_owned);
        Self {
            tool: Arc::clone(&offered.tool),
            group,
            extension: Some(offered.clone()),
        }
    }

    pub(crate) const fn grouped(tool: Arc<dyn Tool>, group: String) -> Self {
        Self {
            tool,
            group,
            extension: None,
        }
    }

    pub(crate) fn name(&self) -> &str {
        self.tool.name()
    }
}

fn name_group(name: &str) -> String {
    name.split_once('_')
        .map_or(name, |(head, _)| head)
        .to_lowercase()
}

pub(crate) struct Split {
    pub(crate) eager: Vec<Offered>,
    pub(crate) active: Vec<Offered>,
    pub(crate) deferred: Vec<Offered>,
    pub(crate) groups: Vec<ToolGroup>,
}

pub(crate) fn split(offered: Vec<Offered>, eager: &ToolFilter, loaded: &[String]) -> Split {
    let (eager, mut held): (Vec<Offered>, Vec<Offered>) = offered
        .into_iter()
        .partition(|tool| tool.name() == SKILL || eager.permits(tool.name()));
    let groups = group(&held);
    let mut active = Vec::new();
    for pattern in loaded {
        let pattern = pattern.to_lowercase();
        let mut index = 0;
        while index < held.len() {
            if wildcard(&pattern, &held[index].name().to_lowercase()) {
                active.push(held.remove(index));
            } else {
                index += 1;
            }
        }
    }
    Split {
        eager,
        active,
        deferred: held,
        groups,
    }
}

fn group(tools: &[Offered]) -> Vec<ToolGroup> {
    let mut groups: Vec<ToolGroup> = Vec::new();
    for tool in tools {
        let name = tool.name().to_owned();
        if let Some(group) = groups.iter_mut().find(|group| group.name == tool.group) {
            group.tools.push(name);
            continue;
        }
        groups.push(ToolGroup {
            name: tool.group.clone(),
            tools: vec![name],
        });
    }
    groups
}
