# systemprompt-agent-runs

[![Crates.io](https://img.shields.io/crates/v/systemprompt-agent-runs.svg?style=flat-square)](https://crates.io/crates/systemprompt-agent-runs)
[![Docs.rs](https://img.shields.io/docsrs/systemprompt-agent-runs?style=flat-square)](https://docs.rs/systemprompt-agent-runs)
[![License: BSL-1.1](https://img.shields.io/badge/license-BSL--1.1-2b6cb0?style=flat-square)](https://github.com/systempromptio/systemprompt-core/blob/main/LICENSE)

Durable, leased, governed coding-agent runs across hosts. It runs a coding-agent CLI as an owned, supervised subprocess, decodes its output into one `RunEvent` contract, issues each run ephemeral attributed credentials, and drives a leased claim queue over a single `agent_runs` table shared by every product that queues runs.

**Layer**: App. It composes the users and oauth domain crates for credential issuance. Part of the [systemprompt-core](https://github.com/systempromptio/systemprompt-core) workspace.

## Hosts

| `HostKind` | Spelling | Status | Invocation / reason |
|------------|----------|--------|---------------------|
| `ClaudeCode` | `claude-code` | supported | `claude -p --output-format stream-json`; hooks, resume, structured output, MCP |
| `CodexCli` | `codex-cli` | supported | `codex exec --json`; resume, structured output, MCP; no hook surface |
| `OpenCode` | `opencode` | unsupported | OpenCode 0.5.1 `run` prints no machine-readable event stream and `serve` is an HTTP server, so there is no line protocol to supervise |
| `Hermes` | `hermes` | unsupported | not installed on any verified host and its headless output has not been captured, so no decoder exists |

`host_for(kind)` returns `Execution::Supported(Box<dyn HeadlessHost>)` or `Execution::Unsupported { reason }`. `execute` on an unsupported host returns `AgentRunsError::UnsupportedHost` after cleaning `home/`. Each adapter reports its `HostCapabilities { hooks, resume, structured_output, mcp }`.

## Contract

### `RunRequest`

Stored as `agent_runs.request` (JSONB). The `host` column is taken from `request.host`.

| Field | Type | Meaning |
|-------|------|---------|
| `host` | `HostKind` | which adapter runs it |
| `prompt` | `String` | the task |
| `system_prompt_append` | `Option<String>` | appended to the host's system prompt |
| `persona` | `Option<String>` | persona text (Codex writes it as the workspace `AGENTS.md`) |
| `model` | `Option<String>` | model override |
| `allowed_tools` / `disallowed_tools` | `Vec<String>` | permission-rule patterns; a non-empty `allowed_tools` is the run's tool set (see Tool lists) |
| `permission_mode` | `PermissionMode` | the host's permission mode |
| `permission_prompts_none` | `bool` | never prompt for permission |
| `workspace` | `PathBuf` | the working tree the host edits |
| `add_dirs` | `Vec<PathBuf>` | extra readable directories |
| `mcp_servers` | `BTreeMap<String, McpServerSpec>` | MCP servers handed to the host; an `Http` spec with `run_bearer: true` is mounted with the run's own MCP token as `Authorization` (the origin must declare a purpose) |
| `output_schema` | `Option<Value>` | JSON schema for a structured final answer |
| `max_turns` | `Option<u32>` | turn ceiling |
| `max_budget_usd` | `Option<f64>` | spend ceiling |
| `wall_clock` | `Duration` | kill deadline |
| `resume_session_id` | `Option<HostSessionId>` | host session to resume; set by stale reclaim |
| `attempt` | `u32` | attempt number; set by stale reclaim |
| `attribution_scopes` | `Vec<String>` | attribution scopes for the run's credentials |
| `plugin_id` | `Option<PluginId>` | plugin the run is attributed to; keys the hooks URLs |
| `plugin_dirs` | `Vec<PathBuf>` | extra plugin directories for the host |

### Event kinds

`RunEventPayload` is serialised with `kind` as its tag. `RunEvent` adds `seq`, `kind`, `tool_name`, `tool_use_id` and `created_at`; rows land in `agent_run_events` keyed `(run_id, seq)` in arrival order.

| `kind` | Payload fields | Source |
|--------|----------------|--------|
| `init` | `session_id`, `model`, `tools`, `cwd` | host start |
| `assistant_text` | `text` | assistant message |
| `tool_use` | `tool_use_id`, `name`, `input` | tool call |
| `tool_result` | `tool_use_id`, `content`, `is_error` | tool result |
| `hook` | `name`, `decision`, `policy` | governance hook verdict |
| `result` | `subtype`, `is_error`, `num_turns`, `duration_ms`, `input_tokens`, `output_tokens`, `cost_microdollars`, `structured_output`, `error` | host's final record |
| `stderr` | `line` | tail of the host's stderr |
| `runner` | `message`, `level` (`info` / `warn` / `error`) | written by the executor itself |

### `HookDecision`

| Value | Meaning |
|-------|---------|
| `allow` | the governance chain let the tool call through |
| `deny` | the chain refused it |
| `pending` | no verdict recorded yet |

### `RunStatus` and `ErrorClass`

`RunStatus` is `agent_runs.status`: `queued` → `preparing` (claimed) → `running` → one terminal state. `RunStatus::is_terminal` is true for `succeeded`, `failed`, `cancelled` and `timed_out`.

| `ErrorClass` | Meaning |
|--------------|---------|
| `ok` | the run succeeded |
| `budget_exceeded` | the turn or spend ceiling stopped the host |
| `timeout` | `wall_clock` elapsed and the process was killed |
| `output_invalid` | the final answer did not satisfy `output_schema` |
| `hook_denied` | a governance hook denied a call the run needed |
| `host_crashed` | the process exited abnormally, or the lease expired on the final attempt |
| `connector_unavailable` | an MCP server or the gateway was unreachable |

`RunOutcome` carries `status`, `error_class`, `session_id`, `cost_microdollars`, `input_tokens`, `output_tokens`, `turns`, `duration_ms`, `structured_output`, `exit_code` and `error`. `execute` returns a `RunReport { outcome, diff, stderr_tail }`, where `diff` is the workspace `DiffSummary` taken before and after the run.

### Lease

| Column | Meaning |
|--------|---------|
| `claimed_by` | the claimer, conventionally `<hostname>:<pid>` (`service::claimer_id`) |
| `lease_until` | the claim expires at this time unless renewed |
| `not_before` | a queued run is not claimed before this time |
| `attempt` | starts at 1, incremented on each reclaim |
| `claimed_at` | when the current claim was taken |

- `claim_queued(origin_kind, claimed_by, lease)` takes the oldest due `queued` row of one origin with `FOR UPDATE SKIP LOCKED`, moves it to `preparing` and returns it with its `Lease` (claimer, attempt, claim time). Only a claim builds a `Lease`.
- Every write to a claimed run (`update_started`, `update_host_session`, `record_harness_digest`, `insert_events_batch`, `renew_lease`, `release`, `finish`) takes the `Lease`, applies only while that claim still owns a `preparing` / `running` row, and returns `Fenced::Applied` or `Fenced::LeaseLost`. A caller that gets `LeaseLost` stops work on the run; `Fenced::applied` turns it into `AgentRunsError::LeaseLost`.
- `insert_events_batch` numbers a batch in order after the run's last stored `seq` while holding the run row, so batches under one lease get gapless, unique numbers.
- `LeaseRenewer` renews every `DEFAULT_RENEW_EVERY` (30 s) to `DEFAULT_LEASE` (90 s). A lost lease, or renewal failing until the lease would have lapsed, cancels the run's token.
- On shutdown the claim loop stops its runs' hosts; a run stopped that way with no cancel requested is `release`d back to `queued` with `request.resume_session_id` set from `host_session_id` and its attempt unchanged, so the next claimer resumes it. A requested cancel still finishes `cancelled`.
- `reclaim_stale(origin_kind, max_attempts)` finds `preparing` / `running` rows whose `lease_until` has passed. Below `max_attempts` the row goes back to `queued` with `attempt + 1`, and `request.resume_session_id` is set from `host_session_id` when one was observed. On the final attempt it becomes `failed` / `host_crashed`.

## Consumer sketch

Core executes every run and owns every credential. A product declares its run origin through `RunOriginSlot` and reacts before and after each run through `RunHooks`; it runs no claim loop and never sees a credential. Core's `AgentRunnerService` starts one `ClaimLoop` per declared origin with that origin's `max_concurrent`, and per run it prepares the run directory, calls `before_run`, issues the run's key (named `<credential_name>-<run id>`, purpose `<purpose>:<run id>`, the tag the gateway attributes its spend to), executes the host, revokes the key, finishes the row and calls `after_run` with the finished row.

A blog farm declaring `blog_farm`, cloning a checkout into the run directory before the run and committing and pushing it after:

```rust
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_agent_runs::contract::SharedRunHooks;
use systemprompt_agent_runs::repository::NewAgentRun;
use systemprompt_agent_runs::{
    AfterRun, AgentRunRepository, BeforeRun, RunHookError, RunHooks, RunOriginDecl, RunOriginSlot,
    RunOrigins, RunStatus,
};
use systemprompt_extension::prelude::*;

const ORIGIN: &str = "blog_farm";

struct Farm {
    git: GitHub,
}

#[async_trait]
impl RunHooks for Farm {
    async fn before_run(&self, run: &BeforeRun) -> Result<Option<PathBuf>, RunHookError> {
        let checkout = run.layout.root.join("checkout");
        self.git.clone_into(&checkout).await.map_err(RunHookError::new)?;
        Ok(Some(checkout))
    }

    async fn after_run(&self, run: &AfterRun) -> Result<(), RunHookError> {
        if run.row.status == RunStatus::Succeeded {
            self.git.commit_and_push(&run.workspace, run.run_id.as_str()).await.map_err(RunHookError::new)?;
        }
        Ok(())
    }
}

fn contribute(c: &mut Contributions<'_>) {
    c.slot::<RunOriginSlot>().origin_with_hooks(
        RunOriginDecl::new(ORIGIN)
            .max_concurrent(2)
            .credential_name("blog-farm")
            .purpose("farm")
            .hook_timeout(Duration::from_secs(300)),
        |r: &Resolved<'_>| -> Result<SharedRunHooks, FactoryError> {
            Ok(Arc::new(Farm { git: GitHub::from_secrets(r)? }))
        },
    );
}

async fn queue(runs: &AgentRunRepository, origins: &RunOrigins, run: Queue<'_>) -> Result<(), FarmError> {
    let origin = origins.admit(ORIGIN).ok_or(FarmError::OriginNotAdmitted)?;
    runs.insert_run(NewAgentRun { id: run.id, origin: &origin, ..run.fields() }).await?;
    Ok(())
}
```

The hooks factory is built when the runner service is, scoped to the declaring member, so it may read anything that member's provide fns may (including values provided after governance). A queuing member reads `Arc<RunOrigins>` from the state and passes the `AdmittedOrigin` `RunOrigins::admit` returns; nothing else builds one, so a run under an origin no admitted member declared cannot be queued.

Hook rules:

- `before_run` runs once the run directory exists and before any credential is issued. Returning a path hands the host that workspace; it must resolve strictly under the run directory (`BeforeRun::layout.root`), or the run fails. An error, a panic or exceeding `hook_timeout` finishes the row `failed` / `host_crashed` with no credential issued.
- `after_run` runs once the row is finished (not for a run released back to `queued` by shutdown) and receives the finished `AgentRunRow`: status, cost, tokens, structured output. Its failure is logged and never changes the row.
- Neither hook receives the credentials, the runtime configuration, signing keys or the claim's lease; each runs on its own task, so a panic never reaches the claim loop.

## Origins

Every product owns its own rows and holds a foreign key to `agent_runs.id`. `agent_runs` never references a product table; `(origin_kind, origin_id)` points back.

| `origin_kind` | Product | Product row |
|---------------|---------|-------------|
| `agent_farm_run` | Dynapps agent farm | `agent_farm_runs.agent_run_id` |
| `workflow_step` | Astound workflows | the workflow step row |

A `ClaimLoop` claims only its own `origin_kind`, so products sharing a database never take each other's runs. Core starts one per declared origin.

## Node roles

`RunnerService`s start only on nodes whose `server.role` is `all` or `runner`. A `runner` node serves only its probes and runs no scheduler. Several replicas coordinate through `FOR UPDATE SKIP LOCKED`; each replica runs each service once.

## Run directory

`RunLayout::new(root)` names four directories:

| Path | Contents |
|------|----------|
| `root/home/` | the host's `HOME`; deleted after every attempt |
| `root/workspace/` | the working tree, when the run uses one under the root |
| `root/logs/` | process logs |
| `root/host/` | adapter files: MCP config, governance plugin, Codex config, `home-keep/` |

`home/` is always removed, whatever the outcome. Each path an adapter names in `persistent_home_paths` (Claude Code `.claude/projects`, Codex `.codex/sessions`, OpenCode `.local/share/opencode`) is moved to `host/home-keep/` after the exit and restored before the next spawn, so a resume can find its transcript.

A resumed attempt resumes only when that kept store is restored. When the claimer cannot see the original `run_dir` (another node without shared storage), the store is absent: the executor clears `resume_session_id`, logs a warning naming the dropped session, and the attempt starts a fresh session with the original prompt. Continuing the host session across nodes needs node-affine runs or `run_dir` on shared storage; the crate provides neither.

## Tool lists

- **Claude Code**: the built-in base names of a non-empty `allowed_tools` (`Bash(git:*)` gives `Bash`) go to `--tools`, so no other built-in is available; the patterns themselves go to `--allowedTools`. Outside `bypassPermissions` an MCP tool is usable only when `--allowedTools` pre-approves it. Under `bypassPermissions` that gate is gone, so each configured MCP server must be declared whole (`mcp__server`) and a per-tool MCP entry is refused. An entry naming an unconfigured MCP server, or one that is not a pattern, is refused in every mode. A refusal is `AgentRunsError::ToolPolicyUnenforceable`, raised before spawn.
- **Codex CLI** has no tool allow or deny list, so a request with a non-empty `allowed_tools` or `disallowed_tools` is refused with `ToolPolicyUnenforceable` before anything is written.
- **OpenCode** writes both lists into its permission policy.

## Governance

- **Claude Code** gets an http-hooks plugin. `governance::hooks_file` writes `host/governance-plugin/` with a `PreToolUse` hook to the govern endpoint and tracking hooks for the other events, all keyed by `?plugin_id=` and authenticated with the run's hook token. Verdicts appear as `hook` events.
- **Codex CLI** has no hook surface. `hooks_file` returns `None` and the run is governed only at the gateway, through its PAT and gateway session. `HostCapabilities::hooks` is `false` for it.

Every gateway call a host makes carries the run's credentials (`RunCredentials`: PAT, gateway session, optional hook token), so it is attributed to the run's user in the governance spine.

## Modules

| Module | Purpose |
|--------|---------|
| `request` | `RunRequest`, `HostKind`, `PermissionMode`, `McpServerSpec` |
| `event` | `RunEvent`, `RunEventPayload`, `RunEventKind`, `HookDecision`, `RunnerLevel` |
| `outcome` | `RunStatus`, `ErrorClass`, `RunOutcome` |
| `layout` | `RunLayout` |
| `host` | `HeadlessHost`, `HostCapabilities`, `Execution`, `host_for`, the adapters |
| `execute` | `execute`, `execute_with_host`, `ExecuteParams`, `RunReport`, `EventSink`, `DiffSummary` |
| `credentials` | `RunCredentialService`, `IssueRunCredentials`, `RunCredentials`, `RunCredentialLimits` |
| `governance` | `hooks_file`, `hooks_document`, `HookBases` |
| `repository` | `AgentRunRepository`, `AgentRunRow`, `NewAgentRun`, `RunStarted`, `Claimed`, `Lease`, `Fenced` |
| `lease` | `LeaseRenewer`, `LeaseSpec`, `DEFAULT_RENEW_EVERY`, `DEFAULT_LEASE` |
| `service` | `ClaimLoop`, `RunHandler`, `ClaimedRun`, `DbEventSink`, `claimer_id` |
| `contract` | `RunOriginSlot`, `RunOriginDecl`, `RunHooks`, `BeforeRun`, `AfterRun`, `RunHookError`, `RunOrigins`, `AdmittedOrigin`, `OriginRuntime` |
| `runner` | `AgentRunnerService` (one claim loop per declared origin; `a2a` is declared by `agent_runs` with `a2a_origin()`), `AgentRunHandler`, `AgentRunnerConfig`, `AgentRunnerSources`, `credential_request`, `HookFailure`, `AGENT_RUN_ORIGIN_KIND` |
| `error` | `AgentRunsError`, `AgentRunsResult` |

## License

Business Source License 1.1. See <https://systemprompt.io> for licensing details.
