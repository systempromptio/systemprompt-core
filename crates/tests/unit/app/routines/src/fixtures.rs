//! JSON fixtures of the routines contract, as the desktop app's backends write
//! them.

use chrono::{TimeZone, Utc};
use systemprompt_routines::model::RoutineDefinition;

pub(crate) type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(crate) fn utc(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    Utc.with_ymd_and_hms(year, month, day, hour, minute, 0)
        .single()
        .map_or(0, |at| at.timestamp_millis())
}

pub(crate) fn definition(json: &str) -> Result<RoutineDefinition, serde_json::Error> {
    serde_json::from_str(json)
}

pub(crate) fn scheduled(cron: &str, zone: &str) -> Result<RoutineDefinition, serde_json::Error> {
    serde_json::from_value(serde_json::json!({
        "name": "Digest",
        "instructions": { "kind": "prompt", "text": "Summarise." },
        "schedule": { "cron": cron, "timezone": zone },
        "enabled": true,
        "options": { "permissions": "ask" }
    }))
}

pub(crate) const DEFINITION: &str = r#"{
  "name": "Daily cluster check",
  "instructions": { "kind": "skill", "skill": "triage", "text": "Look at the pods." },
  "agent": "ops",
  "model": "claude-opus",
  "schedule": { "cron": "0 8 * * 1-5", "timezone": "Europe/Madrid", "starts": 1795000000000, "ends": 1796000000000, "max": 10 },
  "enabled": true,
  "options": { "permissions": "ask", "catchUp": 6, "servers": [{ "name": "linear", "url": "https://mcp.linear.app", "credential": "linear-token" }] },
  "template": { "id": "tpl_digest", "revision": 3 },
  "check": { "command": "test -f /tmp/go" },
  "retry": { "attempts": 2, "minutes": 5 },
  "newerField": { "kept": true }
}"#;

pub(crate) const RUN: &str = r#"{
  "ref": { "backend": "local", "id": "ses_123" },
  "routine": { "backend": "local", "id": "rtn_1" },
  "state": "running",
  "reason": "question",
  "trigger": "catch-up",
  "due": 1795000000000,
  "event": { "id": "evt_9", "at": 1795000000001 },
  "attempt": 1,
  "started": 1795000000002,
  "title": "Daily cluster check",
  "summary": "Two pods restarted.",
  "cost": { "amount": 0.42, "currency": "USD" },
  "unread": true,
  "question": { "id": "q_1", "text": "Restart the pod?", "choices": ["Yes", "No"], "expires": 1795000600000 },
  "conversation": { "kind": "session", "server": "sidecar", "session": "ses_123", "anchor": "ses_anchor" }
}"#;

pub(crate) const ROUTINE: &str = r#"{
  "ref": { "backend": "farm", "id": "rtn_2" },
  "definition": { "name": "Ping", "instructions": { "kind": "command", "command": "echo hi" }, "once": { "at": 1795000000000 }, "enabled": false, "options": {} },
  "state": "paused",
  "reason": "folder",
  "next": 1795000000000,
  "left": 3,
  "unread": 2,
  "owner": { "label": "", "online": false, "here": false, "unclaimed": true },
  "conversation": { "kind": "external", "url": "https://farm.example/rtn_2" },
  "updated": 1794000000000,
  "conflict": 1794000000005
}"#;

pub(crate) const CAPABILITIES: &str = r#"{
  "backend": "farm", "kind": "remote", "label": "Agent Farm", "status": "signed-out", "detail": "Sign in.",
  "synced": false, "instructions": ["prompt", "agent"], "triggers": ["schedule"], "check": false,
  "retry": { "attempts": 2, "minutes": 5 }, "background": { "enabled": true }, "agent": "required", "model": "agent",
  "schedule": { "window": true, "minimum": 60 }, "actions": { "edit": "replace", "reply": "resume", "cancel": true },
  "managed": ["github"], "quota": { "max": 5, "used": 2, "shared": true },
  "fields": [{ "key": "access", "section": "workspace", "label": "Repository access", "kind": "select",
    "lookup": "credentials:git_token", "display": "segmented", "required": true, "min": 1, "max": 60.5,
    "pattern": "^a", "default": "main", "when": { "key": "capped", "equals": true },
    "choices": [{ "value": "ask", "label": "Ask me", "warning": "Waits.", "unavailable": "No." }] }]
}"#;

pub(crate) const CHAT_REQUEST: &str = r#"{
  "id": "req_1", "session": "ses_1", "kind": "propose",
  "proposal": { "name": "Daily cluster check", "repeat": "weekly", "instructions": "Check.", "time": "08:00",
    "days": [1, 3, "Infinity"], "day": null, "cron": null, "timezone": "Europe/Madrid", "once": "in 10 minutes",
    "event": { "server": "github", "event": "push", "args": null }, "command": null, "check": "true",
    "retry": { "attempts": 2, "minutes": "NaN" }, "where": "farm", "permissions": "bypass", "folder": null,
    "connectors": [], "repository": "https://gitlab.com/team/app.git", "branch": "main",
    "repositoryCredential": "git-token", "cloudConnectors": [{ "credential": "linear", "url": null }],
    "secrets": [{ "variable": "API_KEY", "credential": "api" }], "notify": "every" },
  "routine": null,
  "changes": { "name": null, "check": "", "secrets": [] },
  "settings": { "background": true, "before": false }
}"#;
