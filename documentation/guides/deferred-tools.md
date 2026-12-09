# Deferred tools: a small eager set, the rest loaded on demand

An agent of the native engine is sent every tool it may use with every model request: each tool's name, description and input schema. An agent with many MCP tools spends most of a request on those definitions. An `eager` filter keeps the request small: the agent is sent only the tools the filter names, and every other tool it may use is deferred. The model finds and loads deferred tools with the `tool_search` tool.

Implementation: the agent model is `crates/domain/engine/src/config/agent/`, the split and the `tool_search` tool are `crates/domain/engine/src/run/tools/deferred/`, the texts the model reads are `crates/domain/engine/src/prompt/deferred.rs`, and the per-session list of loaded tools is kept in the session's metadata (`crates/domain/engine/src/run/session/meta.rs`).

## What an eager filter changes

- **Unset** (the default), every permitted tool is sent, as before.
- **Set**, a permitted tool whose name the filter permits is sent. A permitted tool it does not permit is deferred: it is not sent, and the system prompt lists it under **Tool groups**. When an agent defers at least one tool, `tool_search` is sent after the eager tools.
- A deferred tool passes every check a sent tool passes. The filter grants nothing: `tools`, `mcpServers` and the permission rules decide what may be used, and `eager` only decides what is sent up front.

The request carries the eager tools in their usual order, then `tool_search`, then the tools the session has loaded, in the order it loaded them. The loaded list only grows and is stored with the session, so it survives a resume and a compaction, and the start of every request (tools and system prompt) stays the same from step to step for the provider's prompt cache. The **Tool groups** block lists every deferrable group, loaded or not, and does not change as tools are loaded; it is capped at 1500 characters.

## Declaring the filter

In an agent file's front matter or an `agent.<name>` settings object, `eager` takes the same forms as `tools`: a list or comma-separated string of wildcard patterns (an allow list), an object of tool to boolean (`false` denies), or an object with `allow` and `deny` lists.

```yaml
---
name: assistant
eager:
  allow:
    - read
    - grep
    - systemprompt_messages_*
  deny:
    - systemprompt_messages_delete
---
```

In the services tree, an agent's `metadata` takes `tools` and `eager` as `include` / `exclude` pattern lists (`include` is exclusive when not empty; `exclude` always wins). Both are carried on the agent's signed manifest entry, left out when empty, and projected into the agent file as the `allow` / `deny` form above.

```yaml
agents:
  assistant:
    metadata:
      mcpServers:
        source: explicit
        include: [systemprompt]
      eager:
        include: ["systemprompt_messages_*", "systemprompt_notifications_*"]
```

## Groups

Every tool has a group, which `tool_search` takes as `group` and the system prompt indexes by:

- an MCP tool: the toolset its server names under `toolset` in the tool's `_meta` (the generic toolset host names the toolset that serves each tool), else the first `_`-separated segment of the tool's own name, else the server's name;
- an engine extension's tool: the group it declares with `ExtensionTool::in_group`, else the first `_`-separated segment of its name;
- the built-in tools, `task`, `skill`, `todo` and `question`: `core`.

## Loading deferred tools

- **`tool_search`** takes `names` (exact names), `group`, `query` (keywords scored against names, groups and descriptions) and `limit` (default 8, at most 20). It loads what it finds and answers with one line per tool; the tools are callable from the next step. With no match it answers with the group index.
- **A call to a deferred tool** does not run. The tool is loaded and the call is answered with its input schema, so the model calls it again on the next step.
- **`activate`** on a prompt (`PromptInput::activate`, the `activate` field of `POST /api/v1/sessions/remote`, or `--activate` on the headless `run` and `remote` commands, repeatable) names tools, as wildcard patterns, that the session loads before its next step, such as the tools of the view a chat was opened from. Patterns are kept with the session; a later prompt need not repeat them.
