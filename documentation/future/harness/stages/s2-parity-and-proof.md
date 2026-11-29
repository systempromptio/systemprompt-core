# S2. Parity and proof

**Goal.** Deterministic evidence that the lifted engine and shell work and how it compares with an unmodified reference agent, on Windows and macOS, without spending anything on model inference.

**Entry.** S0 closed. Waves A and B add only new paths and run alongside S1 wave B. The stage closes after S1.

Before wave A opens the integrator lands, in core's shared crates, the route constants the scripted instance needs and core does not yet export: `hooks/govern` and the three model routes (`../testing/02-scripted-instance.md` section 2.3). Open decision O6 (the principal and attestation tier of a harness session) is needed by S2-A1, which issues the test tokens.

**Specification.** `../testing/` holds the design; this file is the work breakdown.

## Paths this stage creates

In core's test workspace (they test core crates):

```
scripted-instance/        the mock instance and scripted inference (the crate and its interface exist from S0-B2)
scripted-instance-tests/  sign-in, sync, heartbeat, hooks, feeds and one governed step against the scripted instance (S2-B1)
golden/scenarios/         scenario data
golden/runner/            runs scenarios against the engine through `run`
parity/reference/         runs scenarios against the reference agent
parity/compare/           normaliser, comparator, ledger
migrated/<area>/          tests re-expressed from the catalogue
```

In the template:

```
extensions/harness/tests/migrated/desktop/    shell and view behaviours
extensions/harness/tests/tour/                the screenshot tour
scripts/harness/evidence/                     the evidence script
```

Plus one production addition in core's `systemprompt-harness`: the headless `run` command and a non-interactive `login`, both real features that later stages keep.

## Wave A — four lanes, parallel (alongside S1-B)

| Lane | Repository | Owned paths | Work | Specification |
|---|---|---|---|---|
| **S2-A1 Scripted instance** | core | The scripted-instance test crate | Implement the interface fixed in S0-B2 without changing it: discovery, health, the sign-in exchange, a manifest signed with a test key, both model protocols as scripted streams, the hook and verdict endpoints, heartbeat; request recording; fault injection; `wait_for` with its timeout. Its own tests against core's verifier and decoder. The crate stays free of the dependency-unification crate so it runs on the native matrix | `testing/02-scripted-instance.md` |
| **S2-A2 Headless entry** | core | `systemprompt-harness/src/command/**` | `run`: one session from the command line, with a prompt, a workspace directory, a permission mode and a machine-readable event stream on stdout. `login --stdin` against a named instance. Both go through the same engine and governor as the window | `testing/03-golden-scenarios.md` section 4 |
| **S2-A3 Scenario corpus** | core | `golden/scenarios/**` | The scenario files: fixture workspace, scripted model turns, expected normalised trace, expected end state. Data only | `testing/03-golden-scenarios.md` section 2 |
| **S2-A4 Reference runner** | core | `parity/reference/**`; a parity job in core's workflow, Linux only (the integrator merges it) | Install the reference agent at the pinned version on the runner. Configure it to use the scripted instance as its provider. Run each scenario headless. Export its transcript in its native format | `testing/03-golden-scenarios.md` section 5 |

S2-A2 owns a new directory in `systemprompt-harness`, which S1-B4 does not touch. If it needs a change elsewhere in the crate, it requests it through its hand-off and the integrator schedules it after S1-B4 merges.

**Wave gate (L1).** Offline `cargo check` of the new test crates and of `systemprompt-harness`. Scenario files validate against their schema.

## Wave B — four lanes, parallel

| Lane | Owned paths (core's test workspace) | Work | Specification |
|---|---|---|---|
| **S2-B1 Golden runner and comparator** | `golden/runner/**`; `parity/compare/**`; `scripted-instance-tests/**` | Run every scenario against the harness through `run`. Normalise both products' transcripts to one trace form. Compare. Write the parity ledger with every difference classified. Re-express the eight behaviours of the harness's live test package against the scripted instance, with no real instance and no model call | `testing/03-golden-scenarios.md` sections 3, 6 |
| **S2-B2 Migration batch 1: tools and shell** | `migrated/tools/**` | The 67 catalogue rows classified *port* for file tools, search tools, patch application, shell selection, output handling, truncation | `testing/04-test-migration.md` |
| **S2-B3 Migration batch 2: session, store, permissions, configuration** | `migrated/session/**`, `migrated/config/**` | The 157 catalogue rows for the agent loop, steering and queueing, abort, retry, compaction, permission rules, settings, agents, skills, commands, instructions | Same |
| **S2-B4 Migration batch 3: protocol clients** | `migrated/llm/**`, `migrated/mcp/**`, `migrated/lsp/**` | The 51 catalogue rows for streaming decode on both protocols, tool-call assembly, MCP transports, LSP diagnostics | Same |

Each batch lane first replaces a file's catalogue row with one row per case, then writes the tests. 40 rows of batch 2 and 10 of batch 3 are marked as needing the scripted instance; that is a floor, and batch 2's agent-loop rows are the likely additions. Rows that carry a doubt are settled by the lane that opens them.

A migrated test that fails because the harness behaves differently is **not** fixed by the migration lane. It is recorded in the ledger as a difference and the lane moves on. Fixing behaviour is wave D.

**Wave gate (L1).** Offline `cargo check` of the new test crates.

## Wave C — two lanes in parallel, and batch 4 as successive lanes

| Lane | Repository | Owned paths | Work | Specification |
|---|---|---|---|---|
| **S2-C1 Screenshot tour** | template | `extensions/harness/tests/tour/**` | A script that, on a Windows or macOS machine: installs the packaged app; starts the scripted instance; signs in non-interactively; opens each state on the tour list; captures each | `testing/05-evidence.md` section 2 |
| **S2-C2 Evidence script** | template | `scripts/harness/evidence/**` | One command that runs the suites and the tour on the machine it is started on and writes a local, untracked evidence folder with one index page | `testing/05-evidence.md` section 3 |
| **S2-C3 Migration batch 4: desktop process and views** | template | `extensions/harness/tests/migrated/desktop/**`, one subdirectory per lane (below) | Catalogue rows for single instance, deep links, window state, installer configuration, and the view behaviours that can be asserted without a display | `testing/04-test-migration.md` section 5 |

Batch 4 is 645 of the 920 rows to port, too many for one lane. S2-C3 runs as five successive lanes by catalogue area, each a fresh lane on its own subdirectory, opened in this order as the cap allows. The first covers process behaviour; the rest are view-state logic.

| Lane | Catalogue areas | Subdirectory | Rows | Of which need a display |
|---|---|---|---|---|
| **S2-C3a** | Desktop application, Command line, Core engine | `process/` | 26 | 0 |
| **S2-C3b** | Session UI, Application end-to-end | `session/` | 145 | 45 |
| **S2-C3c** | Application UI | `app/` | 200 | 19 |
| **S2-C3d** | Terminal UI, Native client (Rust) | `composer/` | 197 | 11 |
| **S2-C3e** | GUI plugins, Others | `panels/` | 77 | 8 |

A row that needs a display is not asserted: it becomes a state on the screenshot tour (S2-C1 adds it to the tour list) or a line on the manual walk, and its catalogue row records which. The two batch-4 rows that need the scripted instance are in S2-C3d.

**Wave gate (L1).** Offline check of the new crates; the evidence script runs against a fixture directory. The gate is run when S2-C1, S2-C2 and S2-C3a have handed off, and again after the last batch-4 lane.

## First full run

After wave C's first gate the integrator pushes and reads the hosted runs (tests and the parity job), and an agent session attached to a real Windows machine and a real macOS machine runs the evidence command on each. This is the one early L2 this stage allows: nothing here can be proven below it.

## Wave D — triage and fix, up to three lanes

The integrator reads the first ledger and the migrated-test results and groups the differences.

| Group | Action |
|---|---|
| Intended difference (governance, permission surface, tool naming, prompt text) | Recorded in the ledger with its reason. No code change |
| Harness defect | A fix lane on the owning crate. One lane per ring: `engine`, `device`, `shell` |
| Reference behaviour the harness lacks and wants | Recorded as a gap with an owner stage. Not fixed here unless it blocks a scenario |
| Test wrong | Corrected by a fresh lane on the test paths |

## Stage gate (L2)

| Check | Must hold | At the close, 2026-11-28 |
|---|---|---|
| Golden scenarios | Every scenario passes on Windows, macOS and Linux | Met. 24 scenarios pass on the Windows 11 machine (evidence run `EDWARD-20261128T213205Z`), on Linux locally and on the hosted Windows, macOS and Linux runners (core `CI` at `423d5bed0b`) |
| Parity ledger | Every difference is classified; none is unclassified; none classified as *defect* is open | Met. The side-by-side run at `37968ba2ae` reports 0 unclassified and 0 open defect; the six defects the triage found are fixed in `f613dda9c5` |
| Migrated tests | Every catalogue row classified *port* has a test that passes, or an entry in the ledger | Met. `scripts/parity/count-cases.py --check` exits 0 over 6,422 case rows: 1,232 passing, 2,393 in the ledger, none `open`, `written` or `manual` |
| Screenshot tour | Every state on the tour list captured on a real Windows machine and a real macOS machine | Windows met: 39 captures of the 28 states the tour reaches (of the 58 rows in the template's `states.txt`), none failed or blocked, each opened; 30 states are on the manual walk with a reason. Linux has the same 39 captures, retaken on the closing pair (template `5fc985fe`, scripted instance from core `423d5bed0b`), with Drive showing a folder in sync; its real-server captures of states 06, 10b and 14 are from the previous build. macOS waits on a person: no macOS machine has run the tour |
| Evidence folder | Produced on both machines by an agent session and read by a person | Produced on the Windows machine with all seven steps passed. Waits on a person: nobody has read it yet, and there is no macOS folder |
| Inference spend | Zero. The workflow has no provider credential in its environment; a job that reaches a real provider host fails | Met. The run's `meta.txt` records none; every model call went to the scripted instance |
| S1 stage gate | Still green at this commit | Met. Core `CI`, `Quality` and `Supply Chain` green at `423d5bed0b`; the template's `Gates`, `Harness` (Windows, macOS and Linux), `Mobile` and `Flavours` green at `5fc985fe`, pinned to it. `Quality` was red one commit earlier on a test, not the engine: the queued-prompts test searched a whole request body for `p3`, and the body holds a random directory name that sometimes contains it (6 failures in 250 runs before, 0 after the test read each request's user messages). This table was written one docs commit above the rev the template pins |

The review page of the captures is https://claude.ai/artifact/RZ5Cf2Xn6fV5EbK2NtRgZk. Two rows wait on a person and nothing else does: the macOS run, and a person looking at the screenshots and the evidence folder.

## Exit criteria

1. The stage gate is green at one commit.
2. The catalogue's counts are published in `testing/04-test-migration.md`: ported, already covered, not applicable, deferred, each with reasons. They replace the first-classification counts S0 published there (920 to port, 43 covered, 1,679 not applicable, 51 deferred).
3. The ledger is in the evidence folder and its counts are published in `testing/03-golden-scenarios.md`.
4. A person has looked at the screenshots from both systems.

## Engine gaps recorded at the close

The triage of the engine ledger at the S2 close left 28 causes (364 ledger rows) with the engine ring and no later stage. Each is reference behaviour the harness lacks, not a defect; an engine lane takes them between stages, and the rows stay in the ledger until then.

| Gap | Where | Ledger rows | Owner |
|---|---|---|---|
| A compaction cannot be held for the next step boundary: `start_compaction` returns Busy while a run exists, and a staged revert is not committed before a manual compaction. | run/session/run.rs `start_compaction`; run/session/revert.rs | 9 | engine ring |
| The summary request is the compaction prompt alone (no session tools or system prompt, no output limit), is never retried shorter on overflow or 413, and the kept-tail text and frame notes differ. | run/session/compaction.rs `summary_request`, `summarise`, `tail_start` | 28 | engine ring |
| Title generation is not retried after a failed call (the first-line fallback is stored), still calls the built-in prompt when the title agent is removed, and has no call for child sessions. | run/session/title.rs `generate`, `ask_model`; run/session/admit.rs `maybe_title` | 4 | engine ring |
| Prompt attachments are typed by extension, never size-limited or scaled, never listed as directories, and the headless run has no attachment argument. | run/session/attachments.rs `parts`, `file_parts`, `mime_for`; harness command/run.rs | 25 | engine ring |
| The instructions an MCP server reports at initialisation are parsed and never reach the system prompt. | mcp/types/mod.rs (`instructions` field); run/session/system.rs `instruction_files` reads config files only | 1 | engine ring |
| `tools/repair.rs` `validate` supports a small JSON Schema subset: it drops every null not required, keeps unknown keys, ignores `$ref`/`anyOf`/draft definitions and does not wrap a lone value into an array; empty final arguments read as `{}` on purpose. | tools/repair.rs `validate`, `check_object`, `coerce` | 11 | engine ring |
| Step recovery differs: no continuation after a length finish, content-filter finishes carry no reason, unknown finishes and reasoning failures are not retried cleanly, one shared retry allowance. | run/session/run.rs `turn`; run/session/step.rs; llm/retry.rs | 34 | engine ring |
| A tool that ignores or reads its stop signal is not reported as the reference does; tool parts carry no live progress; a call is not pinned to the tool advertised in its step. | run/tools/exec.rs, outcome.rs, progress.rs | 17 | engine ring |
| The inbox is internal: queued and steered prompts cannot be listed, reordered, edited, withdrawn or promoted; the step allowance is not reset on promotion. | run/session/inbox.rs, admit.rs | 31 | engine ring |
| A steer waits for the step boundary; running foreground shell or subagent work cannot be moved to the background. | run/session/admit.rs; tools/shell/jobs.rs | 12 | engine ring |
| Child sessions: no report to an idle parent per idle, no continue-by-id, no depth setting, no per-call model, child questions not surfaced. | run/session/subtask.rs; run/tools/task.rs | 24 | engine ring (S9 for cross-agent) |
| Revert and undo are offered in child sessions and do not interlock with queued prompts. | run/session/revert.rs | 3 | engine ring |
| The VCS module reports branch, head and a dirty flag only: no per-file status, no diff against HEAD, no bare repository, snapshot store needs no repository. | workspace/vcs; workspace/snapshot/store.rs | 16 | engine ring |
| Instruction files above a path a tool reads are not injected; project instruction discovery cannot be switched off; the model id sits in the environment block. | config/snapshot.rs; prompt/system.rs | 8 | engine ring |
| Settings loading: no `{file:...}`/env substitution or watching, a malformed item refuses the whole file, no per-layer listing, global settings writes take no lock, plan mode errors do not name the Plan directory. | config/settings/load.rs; config/snapshot.rs | 13 | engine ring |
| `denies_all` looks at the last rule only, so a blanket deny followed by narrow denies still lists the tool. | config/permission/ruleset.rs `denies_all` | 1 | engine ring |
| Shell job details: timeout semantics (zero, change, move to background), signal reporting, line counts, no sweep of saved output, output limits not configurable. | tools/shell/jobs.rs, run.rs; tools/config.rs | 14 | engine ring |
| Edit matching: no typographic or unusual-space fallback, a refused edit still reveals a match, misses name no near lines, BOM and mixed line endings handling, no formatter chain. | tools/matching.rs; tools/builtin/edit.rs; tools/files.rs | 21 | engine ring |
| Patch semantics: moves onto an existing or the same path, case-only renames and add-over-existing are refused; marker whitespace is not tolerated. | tools/builtin/patch/ | 9 | engine ring |
| Read, list, grep and glob details: offsets, paging large files, NUL detection, image limits, hidden files, empty patterns, symlink following. | tools/builtin/read/, grep/, glob.rs; tools/truncate.rs | 31 | engine ring |
| HTML to markdown conversion details and the bot-challenge retry. | tools/builtin/html/ | 14 | engine ring |
| Fetch asks by host and does not refuse credentials embedded in the URL. | tools/builtin/fetch/mod.rs (ask at ~125) | 1 | engine ring |
| A redirect from the model endpoint is followed rather than refused (the credential is dropped when the origin changes). | llm/transport.rs | 1 | engine ring |
| Stream decoders are lenient: malformed known blocks or deltas, a missing stop or finish reason, late tool changes and unnamed tool calls are not refused; replayed ids are not cleaned; media that cannot be lowered is not refused. | llm/messages/, llm/chat/ decoders | 24 | engine ring |
| A content-filter finish carries no category or explanation. | llm FinishReason | 3 | engine ring |
| The SSE parser and the MCP stdio line reader have no size limit; an unfinished event grows without bound. | llm/sse.rs `SseParser`; mcp/transport/lines.rs | 3 | engine ring |
| MCP client: local servers always start in the worktree root, no session id in `_meta`, no reconnect on 404 session expiry, non-image blobs not saved, capability checks for resources. | mcp/client/methods.rs; mcp/transport/http.rs; run/directory/convert.rs | 4 | engine ring |
| Organisation verdicts on skills are asked at call time, not when building the listing; skill bodies are not lazily loaded. | run/tools/gate.rs `review`; run/session/system.rs | 2 | engine ring |

## Decisions reserved to people

- The pinned version of the reference agent. Taken for this stage: tag `v2.4.2` (D47). Raising it is a person's decision and reruns the survey as a diff.
- Which catalogue areas are deferred. The first classification defers 51 rows to S5, S7 and S9; a `no-feature` row becomes a deferred row only by a person giving a stage the feature.
- Having a Windows machine and a macOS machine online and linked when the stage closes.
