//! The scheduled-task tools: their names, what the agent reads about each, and
//! the kind of request each makes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::model::ChatRequestKind;

const AKA: &str = "scheduled task, also called a routine, recurring task, automation or cron job (ES tarea programada, \
    rutina; FR tâche planifiée; NL geplande taak)";

const RULES: &str = "A task runs on this computer (where 'local') or on Cloud, formerly the Agent Farm (where 'farm'). \
    Anything recurring is a scheduled task: never a shell crontab, a launchd job or this conversation's to-do list. A \
    one-off follow-up (remind me, check again in 10 minutes) is create_scheduled_task with `once`. Scheduled tasks are \
    managed only with the *_scheduled_task(s) tools. Before creating a task, call list_scheduled_tasks; if one already \
    does the same thing, propose update_scheduled_task instead. Credentials belong to the user: a Cloud task names \
    them, never holds a value; never ask for a token, password or key in the chat. Reply in the user's language.";

/// One scheduled-task tool: its name, title, description and request kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolSpec {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub kind: ChatRequestKind,
    pub waits: bool,
}

pub const TOOL_SPECS: [ToolSpec; 10] = [
    ToolSpec {
        name: "list_scheduled_tasks",
        title: "List scheduled tasks",
        description: "When the user asks about a scheduled task: which they have, or before creating, changing or removing one. Lists the user's scheduled tasks, one line each: id, name, where it runs, schedule, state, permissions, connectors, next run, last run and the start of its instructions.",
        kind: ChatRequestKind::List,
        waits: false,
    },
    ToolSpec {
        name: "list_running_tasks",
        title: "List running tasks",
        description: "When the user asks what is running now or whether a run waits for them. Lists every run of a task going right now, on this computer and on Cloud: the task, where, when it started, its state and its conversation id.",
        kind: ChatRequestKind::Running,
        waits: false,
    },
    ToolSpec {
        name: "list_task_events",
        title: "List task events",
        description: "When the user wants a task to run when something happens in a connector. Lists the MCP events tasks on this computer can follow, then the `event` value to pass to create_scheduled_task. Call it before proposing an `event` task and use only what it lists.",
        kind: ChatRequestKind::Events,
        waits: false,
    },
    ToolSpec {
        name: "get_scheduled_task",
        title: "Read a scheduled task",
        description: "When the user asks about one scheduled task: what it does, when it runs next, how its last runs went. Reads one task in full, in create_scheduled_task's terms, with its state, next run and last runs.",
        kind: ChatRequestKind::Get,
        waits: false,
    },
    ToolSpec {
        name: "create_scheduled_task",
        title: "Propose a scheduled task",
        description: "When the user wants something done on a schedule or again and again (every morning, every Monday, daily at 8), it is a scheduled task. Proposes a new one, on this computer or on Cloud. Ask first what it should do, how often and when, where it runs, and Ask me or Don't ask whenever it runs commands. The user sees the proposal on a card and creates it with Schedule, or cancels; this tool waits for that answer and never creates a task by itself.",
        kind: ChatRequestKind::Propose,
        waits: true,
    },
    ToolSpec {
        name: "update_scheduled_task",
        title: "Propose a change to a scheduled task",
        description: "When the user wants to change, rename or reschedule a scheduled task; never create a new task to change one. Its id plus only the fields to change, in create_scheduled_task's terms. Giving once, event or a repeat makes it the task's one trigger. The user sees each change as before and after on a card and saves it, or cancels; this tool waits for that answer. Where a task runs cannot change.",
        kind: ChatRequestKind::Update,
        waits: true,
    },
    ToolSpec {
        name: "delete_scheduled_task",
        title: "Propose deleting a scheduled task",
        description: "When the user wants to delete a scheduled task. The user confirms it on a card; this tool waits for that answer and deletes nothing by itself. Prefer pause_scheduled_task when the user may want it back.",
        kind: ChatRequestKind::Delete,
        waits: true,
    },
    ToolSpec {
        name: "pause_scheduled_task",
        title: "Pause a scheduled task",
        description: "When the user wants to pause or turn off a scheduled task. Pauses it at once: it does not run on its schedule until it is resumed.",
        kind: ChatRequestKind::Pause,
        waits: false,
    },
    ToolSpec {
        name: "resume_scheduled_task",
        title: "Resume a scheduled task",
        description: "When the user wants to resume a paused scheduled task. Resumes it at once: it runs on its schedule again.",
        kind: ChatRequestKind::Resume,
        waits: false,
    },
    ToolSpec {
        name: "run_scheduled_task",
        title: "Run a scheduled task now",
        description: "When the user wants to run a scheduled task now, outside its schedule. A Don't ask task starts only after the user confirms it on a card; an Ask me one starts at once. The run's result shows in Tasks, not here.",
        kind: ChatRequestKind::Run,
        waits: true,
    },
];

pub fn description_of(spec: &ToolSpec) -> String {
    format!("{} Also known as a {AKA}. {RULES}", spec.description)
}
