//! The tools one step offers: built-ins, the admitted extensions' tools, the
//! engine's own tools and MCP tools, filtered by the agent's tool filter and by
//! rules that deny a tool outright. The agent's skill scope narrows the skills
//! offered (and so the system prompt's skill list); its MCP server scope
//! narrows MCP tools by the server that serves them. The `question` tool is
//! never offered to a subagent's session, and `plan_present` only to the plan
//! agent outside one. The file writers share the `edit`
//! permission; every other tool is governed by its own name. The built-in file
//! tools and the engine's own tools ask the gate themselves; any other tool is
//! asked about by the engine before it runs. `web_search` is offered only
//! when the step's model speaks the Messages protocol, whose provider runs
//! the search. An agent with an `eager`
//! filter is sent only the tools it names, then `tool_search`, then the
//! tools the session has loaded; every other permitted tool is deferred
//! ([`super::deferred`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use crate::config::permission;
use crate::llm::{MessagesCodec, ToolDef};
use crate::prompt::{agents, tool_names};
use crate::tools::{Tool, names};
use systemprompt_models::session::rules::Action;

use super::deferred::{self, Offered, Split, ToolSearchTool};
use super::mcp::McpToolAdapter;
use super::search::WebSearchTool;
use super::skill::SkillTool;
use super::task::TaskTool;
use crate::prompt::deferred::ToolGroup;
use crate::run::extension::ExtensionTool;
use crate::run::session::meta;
use crate::run::session::run::StepContext;
use crate::run::session::scope::ParentScope;
use crate::run::session::subtask::can_write;

pub(crate) struct ToolBox {
    tools: Vec<Arc<dyn Tool>>,
    extension_tools: Vec<ExtensionTool>,
    skills: Vec<String>,
    deferred: Vec<Offered>,
    groups: Vec<ToolGroup>,
}

impl ToolBox {
    fn of(sent: Vec<Offered>, skills: Vec<String>) -> Self {
        let extension_tools = sent
            .iter()
            .filter_map(|tool| tool.extension.clone())
            .collect();
        Self {
            tools: sent.into_iter().map(|tool| tool.tool).collect(),
            extension_tools,
            skills,
            deferred: Vec::new(),
            groups: Vec::new(),
        }
    }

    pub(crate) fn deferred(&self, name: &str) -> Option<&Arc<dyn Tool>> {
        self.deferred
            .iter()
            .find(|tool| tool.name() == name)
            .map(|tool| &tool.tool)
    }

    pub(crate) fn tool_groups(&self) -> &[ToolGroup] {
        &self.groups
    }

    pub(crate) fn get(&self, name: &str) -> Option<&Arc<dyn Tool>> {
        self.tools.iter().find(|tool| tool.name() == name)
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    pub(crate) fn permission<'a>(&'a self, name: &'a str) -> &'a str {
        self.extension_tool(name)
            .map_or_else(|| permission_for(name), |tool| tool.permission)
    }

    pub(crate) fn asks_itself(&self, name: &str) -> bool {
        self.extension_tool(name)
            .map_or_else(|| asks_itself(name), |tool| tool.asks_itself)
    }

    fn extension_tool(&self, name: &str) -> Option<&ExtensionTool> {
        self.extension_tools
            .iter()
            .find(|tool| tool.tool.name() == name)
    }

    pub(crate) fn offers_skill(&self, name: &str) -> bool {
        self.skills.iter().any(|skill| skill == name)
    }

    pub(crate) fn names(&self) -> Vec<&str> {
        self.tools.iter().map(|tool| tool.name()).collect()
    }

    pub(crate) fn defs(&self) -> Vec<ToolDef> {
        self.tools
            .iter()
            .map(|tool| ToolDef {
                name: tool.name().to_owned(),
                description: tool.description(),
                input_schema: tool.schema(),
            })
            .collect()
    }
}

pub(crate) fn permission_for(tool: &str) -> &str {
    match tool {
        names::WRITE | names::EDIT | names::PATCH => permission::EDIT,
        other => other,
    }
}

pub(crate) fn asks_itself(tool: &str) -> bool {
    matches!(
        tool,
        names::SHELL
            | names::READ
            | names::WRITE
            | names::EDIT
            | names::PATCH
            | names::GLOB
            | names::GREP
            | names::FETCH
            | tool_names::TASK
            | tool_names::SKILL
            | tool_names::TOOL_SEARCH
            | tool_names::WEB_SEARCH
    )
}

fn is_engine_tool(name: &str) -> bool {
    matches!(
        name,
        tool_names::TASK | tool_names::SKILL | tool_names::TOOL_SEARCH | tool_names::WEB_SEARCH
    )
}

pub(crate) fn assemble(ctx: &StepContext) -> ToolBox {
    let (offered, skills) = permitted(ctx);
    let Some(eager) = ctx.agent.eager.as_ref() else {
        return ToolBox::of(offered, skills);
    };
    let split = deferred::split(offered, eager, &meta::active_tools(&ctx.session));
    if split.groups.is_empty() {
        return ToolBox::of(split.eager, skills);
    }
    let search = ToolSearchTool::new(Arc::clone(&ctx.inner), &split);
    let Split {
        mut eager,
        active,
        deferred,
        groups,
    } = split;
    eager.push(Offered::core(Arc::new(search)));
    eager.extend(active);
    ToolBox {
        deferred,
        groups,
        ..ToolBox::of(eager, skills)
    }
}

fn asked_here(ctx: &StepContext, name: &str) -> bool {
    let subagent = ctx.session.parent_id.is_some();
    match name {
        tool_names::QUESTION => !subagent,
        tool_names::PLAN_PRESENT => !subagent && ctx.agent.name == agents::PLAN.name,
        _ => true,
    }
}

fn permitted(ctx: &StepContext) -> (Vec<Offered>, Vec<String>) {
    let rules = ctx.config.rules_for(&ctx.agent, &ctx.rules);
    let visible =
        |name: &str| ctx.agent.tools.permits(name) && !rules.denies_all(permission_for(name));
    let mut tools: Vec<Offered> = Vec::new();
    for tool in &ctx.dir.builtin {
        if visible(tool.name()) {
            tools.push(Offered::core(Arc::clone(tool)));
        }
    }
    let contributions = ctx.inner.governed.current();
    for contributed in &contributions.tools {
        let offered = &contributed.item;
        let name = offered.tool.name();
        if !asked_here(ctx, name) {
            continue;
        }
        if is_engine_tool(name) || tools.iter().any(|tool| tool.name() == name) {
            tracing::warn!(
                extension = %contributed.extension,
                tool = name,
                "an extension tool shares the name of a tool already offered; not offered"
            );
            continue;
        }
        if ctx.agent.tools.permits(name) && !rules.denies_all(offered.permission) {
            tools.push(Offered::extension(offered));
        }
    }
    let subagents: Vec<String> = ctx
        .config
        .subagents()
        .filter(|agent| agent.name != ctx.agent.name)
        .map(|agent| agent.name.clone())
        .collect();
    if !subagents.is_empty() && visible(tool_names::TASK) {
        let caller_writes = can_write(&ctx.config, &ctx.agent);
        let model = ctx.model.id.clone();
        let scope = ParentScope::of(&ctx.agent);
        let task = TaskTool::new(
            Arc::clone(&ctx.inner),
            subagents,
            model,
            caller_writes,
            scope,
        );
        tools.push(Offered::core(Arc::new(task)));
    }
    let skills: Vec<_> = if visible(tool_names::SKILL) {
        ctx.config
            .skills
            .keys()
            .filter(|name| ctx.agent.skills.permits(name))
            .filter(|name| rules.evaluate(permission::SKILL, name.as_str()) != Action::Deny)
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    if !skills.is_empty() {
        let tool = SkillTool::new(Arc::clone(&ctx.config), skills.clone());
        tools.push(Offered::core(Arc::new(tool)));
    }
    if ctx.model.protocol.as_str() == MessagesCodec::ID && visible(tool_names::WEB_SEARCH) {
        let search = WebSearchTool::new(Arc::clone(&ctx.inner), ctx.model.clone());
        tools.push(Offered::core(Arc::new(search)));
    }
    for tool in ctx.dir.mcp.tools() {
        if ctx.agent.mcp_servers.permits(&tool.server) && visible(&tool.qualified_name) {
            let group = tool.group.clone();
            let adapter = McpToolAdapter::new(ctx.dir.mcp.clone(), tool);
            tools.push(Offered::grouped(Arc::new(adapter), group));
        }
    }
    (tools, skills)
}
