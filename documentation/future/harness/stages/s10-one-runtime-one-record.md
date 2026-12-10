# S10. One runtime, one record

**Goal.** The lifted engine stops being a second stack beside core's server crates. One session store (the instance's record), one agent loop (the engine), one model codec, one MCP client, one permission decision; a fork holds product only.

**Entry.** S4's session record and Remote runtime on `future`. This stage brings forward items S5, S6 and S9 had deferred and adds the ones no stage named. Decisions D56 to D61 (`../risks-and-decisions.md`).

**Why now.** The lift was mostly as-is and the convergence stages have not started, so the duplication is in production paths: a server role opens a SQLite file (the golden run's GE-001 failed there), and the same transcript is kept in two schemas.

## What the review measured (2026-12-10)

Lines are `.rs` lines, tests included.

| Responsibility | Engine | Server side | Ruling |
|---|---|---|---|
| Session store | `engine/src/store`, SQLite, 2,367, no trait, opened in `harness/src/command/compose.rs` | `agent-runs` `session_events`, `session_transcript`, `session_records` | D56, D57 |
| Agent loop | `engine/src/run`, 12,124 | `domain/agent` 18,316 and `entry/agent` 9,290, own tables | D58 |
| Model client | `engine/src/llm`, 2,951, own SSE and HTTP client | `shared/wire`, `domain/ai` providers 4,643 | D59 |
| MCP client | `engine/src/mcp`, 3,595, own JSON-RPC and transports | `domain/mcp` 20,065 on `rmcp`, `app/mcp-host` | D59 |
| Configuration loading | `engine/src/config`, about 2,300 beyond the shared ruleset | `infra/config`, `infra/loader` | Audit in wave 2 |
| Permissions | `engine/src/run/tools/gate.rs`, the harness ruleset | The instance's verdict, the role proxy | D60 |
| No server counterpart | tools 8,037, workspace 5,182, environment 3,896, lsp 3,609, prompt 1,301 | none | Stay |

What the record lacked when read: `session_transcript` holds text, tool calls and tool results; every read route is redacted; a resumed `Remote` role re-opens its own `sessions.db`; a desktop draws its session list and transcript from the local store; the journal is fed from the store's change feed (`harness/src/device_sessions/record.rs`), not by the loop.

## Waves

Each wave is a batch of commits on `future` and one pin move in the fork.

| Wave | Work | Proof |
|---|---|---|
| **1a Complete log** | The engine's committed changes travel in the session log as one custom event (text deltas left out; the finished part carries the text). A device writes it through the journal, a `Remote` role through its output. Its body is withheld from clients | Unit: every change kind round-trips; a client projection of the event has no body |
| **1b Raw replay** | An instance-internal read of a session's engine changes in order. Bridge route for a device's own sessions; the launcher's statement for a `Remote` relaunch | Integration: a replay rebuilds the rows that were written |
| **1c In-memory store** | `Store` keeps its methods and its commit-then-emit change order; one lock serialises the three decide-in-transaction calls; built from a replay plus the journal's unacknowledged tail | The existing store tests, unchanged; a resumed session in each mode shows its whole history |
| **1d Delete** | `rusqlite`, the schema and migrations, the advisory ignore, the gate path scopes written for the store | `cargo deny` with no ignore for the advisory; no `sqlite` in a lockfile's device closure |
| **2 Clients** | D59; then the configuration audit | The parity ledger unchanged; device calls recorded by the gateway as before |
| **3 Permissions** | D60 | A held call with the verdict unreachable is denied in `Remote` |
| **4 One loop** | D58, one agent first, then the rest | An A2A contract suite; a Slack command to an agent, end to end, audited |
| **5 Fork surface** | D61 | The fork's UI proof at its head |

## Open in this stage

- Whether the instance should derive the client events from the engine's changes itself, so a device and a role publish one representation and not two. Wave 1a doubles what a part costs in the log; this would halve it again. Decide after 1c, with measured log sizes.
- When a runtime restates its baseline. The raw read refuses a session holding more than 10,000 changes since its latest baseline (`ENGINE_CHANGES_CAP`), and a `Remote` role writes a baseline only for a session it opened, so a long session would outgrow the read. Before 1c makes the read load-bearing: a baseline when the changes since the last one pass a threshold, and a size bound as well as a count.
- The retirement path for `systemprompt-agent`'s task and message tables (D58).
