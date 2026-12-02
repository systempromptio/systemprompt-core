//! The JSON Schema of each scheduled-task tool's input.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

// JSON: a tool's input schema is JSON Schema, handed to the model as it is.
use serde_json::{Value, json};

use crate::model::ChatRequestKind;

const TASK_ID: &str = "The task's id, as list_scheduled_tasks gives it, such as 'local:3f2a'.";

// JSON: a tool's input schema is JSON Schema.
pub(crate) fn schema_of(kind: ChatRequestKind) -> Value {
    match kind {
        ChatRequestKind::Propose => {
            let mut schema = fields();
            schema["required"] = json!(["name", "repeat"]);
            schema["properties"]["where"] = json!({ "type": "string", "enum": ["local", "farm"],
                "description": "Where it runs: local (this computer, the default) or farm (Cloud, which keeps going with the laptop closed)." });
            schema
        },
        ChatRequestKind::Update => {
            let mut schema = fields();
            schema["required"] = json!(["id"]);
            schema["properties"]["id"] = json!({ "type": "string", "description": TASK_ID });
            schema
        },
        ChatRequestKind::Get
        | ChatRequestKind::Delete
        | ChatRequestKind::Pause
        | ChatRequestKind::Resume
        | ChatRequestKind::Run => json!({ "type": "object", "required": ["id"], "properties": {
            "id": { "type": "string", "description": TASK_ID }
        }}),
        ChatRequestKind::List
        | ChatRequestKind::Running
        | ChatRequestKind::Events
        | ChatRequestKind::Settings => json!({ "type": "object", "properties": {} }),
    }
}

// JSON: a string property of a schema.
fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

// JSON: the properties a proposal and a change share.
fn fields() -> Value {
    json!({ "type": "object", "properties": {
        "name": text("A short name for the task, such as 'Daily cluster check'."),
        "instructions": text("The prompt the task runs each time, written for an agent that has none of this conversation: what to do, where, and what the result should be. Required unless the task is a command."),
        "repeat": { "type": "string", "enum": ["manual", "daily", "weekdays", "weekly", "monthly", "cron"],
            "description": "How often it runs; a task that runs once or on an event is manual here." },
        "time": text("The time it runs, 24-hour HH:MM, for daily, weekdays, weekly and monthly."),
        "days": { "type": "array", "items": { "type": "integer", "minimum": 0, "maximum": 6 },
            "description": "For weekly: the weekdays it runs, 0 (Sunday) to 6 (Saturday)." },
        "day": { "type": "integer", "minimum": 1, "maximum": 31, "description": "For monthly: the day of the month." },
        "cron": text("For repeat cron: five fields, minute first, such as '0 8 * * 1'."),
        "timezone": text("The IANA zone the time is read in. Default Europe/Madrid, unless the user says otherwise."),
        "once": text("Runs one time: an ISO time with its offset, 'YYYY-MM-DD HH:MM' in timezone, or a span such as 'in 10 minutes'. In a change, '' makes it manual. Only for a task on this computer."),
        "event": { "type": "object", "required": ["server", "event"], "properties": {
            "server": text("The MCP connector's name, as list_task_events gives it."),
            "event": text("The event type's name, as list_task_events gives it."),
            "args": { "type": "object", "description": "Arguments the subscription takes; leave it out unless the event asks for them." }
        }, "description": "Runs each time an MCP connector pushes this event. Only for a task on this computer." },
        "command": text("Instead of instructions: a shell command run with no model, as the user. Never a secret. Only for a task on this computer."),
        "check": text("A condition command run before each run not started by hand; exit 0 lets it start. In a change, '' takes it away."),
        "retry": { "type": "object", "required": ["attempts", "minutes"], "properties": {
            "attempts": { "type": "integer", "minimum": 0, "maximum": 5 },
            "minutes": { "type": "integer", "minimum": 1 }
        }, "description": "What happens when a run fails. Only for a task on this computer." },
        "permissions": { "type": "string", "enum": ["ask", "bypass"],
            "description": "ask (the default) or bypass (Don't ask: runs everything unattended). Choose bypass only when the user asks for it." },
        "folder": text("The absolute path of the project folder it works in. Only for a task on this computer."),
        "connectors": { "type": "array", "items": { "type": "string" },
            "description": "The connectors it may use; left out for all of them, [] for none." },
        "repository": text("Only for a Cloud task that works on code: the Git repository it clones, an https URL. In a change, '' takes it away."),
        "branch": text("With repository: the branch or tag it clones. Default main."),
        "repositoryCredential": text("With a private repository: the name of the user's Git token credential. A name, never a token."),
        "cloudConnectors": { "type": "array", "items": { "type": "object", "required": ["credential"], "properties": {
            "credential": text("The name of the user's credential for this MCP server."),
            "url": text("The server's public https address when the credential is an MCP token."),
            "name": text("The server's short name; default the credential's.")
        }}, "description": "Only for a Cloud task: the MCP servers it uses besides Cloud's own." },
        "secrets": { "type": "array", "items": { "type": "object", "required": ["variable", "credential"], "properties": {
            "variable": text("The environment variable: capital letters, digits and _."),
            "credential": text("The name of the user's credential whose value it gets.")
        }}, "description": "Only for a Cloud task: credentials it gets as environment variables, by name." },
        "notify": { "type": "string", "enum": ["failures", "every", "never"],
            "description": "When to tell the user: failures (the default), every run, or never." }
    }})
}
