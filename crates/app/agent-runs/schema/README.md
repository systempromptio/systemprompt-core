# Agent Runs Schema

PostgreSQL schema for the `systemprompt-agent-runs` crate. Each table lives in its own `.sql` file and is embedded at compile time via `include_str!` in `extension.rs`; versioned migrations live under `schema/migrations/` and are discovered by `build.rs`.

## Tables

| File | Table | Purpose |
|------|-------|---------|
| `agent_runs.sql` | `agent_runs` | One row per agent run: origin, owner, host, status, the `RunRequest` JSONB, the claim lease, the run's credentials and its outcome. |
| `agent_run_events.sql` | `agent_run_events` | The run's decoded `RunEvent`s in arrival order, keyed `(run_id, seq)`. |
| `session_records.sql` | `session_records` | One row per session in every mode: owner, mode, provenance, isolation, workspace and state. |
| `session_events.sql` | `session_events` | The session log: every AG-UI event in order, keyed `(context_id, seq)`. |
| `session_transcript.sql` | `session_transcript` | The transcript parts rebuilt from the log, raw and redacted for clients. |
| `session_control_queue.sql` | `session_control_queue` | Control commands addressed to the one device of a local session. |
| `session_tool_grants.sql` | `session_tool_grants` | "Allow for this session" grants, one per (session, tool). |
| `session_schedules.sql` | `session_schedules` | A user's scheduled sessions: prompt, agent, workspace, cron cadence and next fire (migration 012). |

`agent_runs.workspace_path` and `agent_runs.after_hook_at` (migration 014) record the workspace a prepared run ran in and when its `after_run` hook settled.

`session_records.device_seen_at` (migration 011) records when a device-reported session's device was last heard from. `session_records.title` and `session_records.archived_at` (migration 013) hold the title an owner gave a session and when they archived it. `session_records.node_id`, `session_records.released_at` and `session_records.schedule_id` (migration 016) name the node holding a released `Remote` session's state, when its last turn was released, and the schedule that started a session; the migration adds the `released` state and the `schedule` provenance.

`session_records.parent_context_id` (migration 026) names the session whose sub-task started a child session's record; a child is left out of the session list and takes no control, and deleting its parent deletes it.

`session_transcript` holds an owner message's id once per session (migration 018), and `session_control_queue` a steer's message id once per session (migration 019), since a client retry sends a message again under its id. `session_control_queue.delivered_at` (migration 020) records the first device read that returned a command; a steer that expired unread is queued again by a retry under its id.

Each session table's file is its final state; migrations 005 to 009 created the same tables on databases installed before the files existed, so a fresh install and an upgraded one end identical.

The claim index `(status, not_before, created_at)` serves `FOR UPDATE SKIP LOCKED`; the partial lease index serves stale-run reclaim. `updated_at` is maintained by `update_timestamp_trigger()` from the database extension.

## Origins

`(origin_kind, origin_id)` names the product row that queued the run (`agent_farm_run`, `workflow_step`). Products own their rows and hold the foreign key to `agent_runs.id`; this schema references no product table.

## Lease columns

`claimed_by`, `lease_until`, `claimed_at`, `not_before` and `attempt` carry the claim. A claimed row is `preparing` or `running` with a future `lease_until`; a row whose lease has passed is reclaimed to `queued` with `attempt + 1` and `request.resume_session_id` set from `host_session_id`, or failed as `host_crashed` on its final attempt.
