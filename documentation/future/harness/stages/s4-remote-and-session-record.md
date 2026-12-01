# S4. Remote runtime and the session record

**Goal.** The same runtime runs `Remote` in the instance's sandbox. The instance is the record of every session in every mode, and every client renders a session from one resumable stream.

**Entry.** S3 closed (the execution environment and the Linux sandbox backend exist).

**Specification.** `../architecture/11-execution-modes.md` sections 5 to 8 and 10.

## Status (2026-11-29)

| Lane | State |
|---|---|
| S4-A1, S4-B1 (contract, session record) | On `future` at `c6b8ab4f72`; database shards pass on a disposable Postgres |
| S4-B2 Remote runtime | On `future`, **switched off by default**; an operator can switch it on with the profile's `remote:` block (`enabled`, `cgroup_parent`), and the server then warns at start-up with what is owed. Route tests and sandbox conformance (19 of 19) pass. Not proven: a real Remote session end to end, because the development machine has no delegated cgroup. Departs from this file: model calls are made by the role with a narrow token, not in the server's process; no disk quota (the pump polls what the role wrote instead, see the limits below). A session has its own process namespace on a node whose kernel grants it (S3-B2L; the node reports the guarantee), and none on a node that falls back; whether Remote must refuse such a node is open decision O12. A repository checkout runs in a cgroup leaf of its own, so a helper that calls `setsid` dies with it; a node with no cgroup parent refuses a checkout before it is fetched. The `setsid` case is tested only where `SYSTEMPROMPT_TEST_CGROUP_PARENT` names a delegated parent, which the development machine lacks, so it has not run here. A node with no delegated cgroup parent configured refuses every Remote start (`Sandbox` unavailable, `IsolationUnavailable`), since without one no process limit holds and the start-up sweep could not kill a role that outlived its launcher; Remote never runs without one. Provisional limits: 2 sessions per user, 8 per node, 30 minute wall clock, 15 minute approval timeout, 256 processes, 2 GiB of memory, a checkout of 5 minutes per step and 1 GiB, 1 GiB written by the role into its workspace and data root together (polled every second; past it, or when it cannot be measured, the role's cgroup leaf is killed and the session recorded `Failed` with a `RUN_ERROR` naming the bound), and 5 minutes and 64 MiB for each git step of the patch |
| S4-D1, S4-D2 (reviews) | Failed on first pass with 5 blockers. All ten findings (with mobile M1-C2's) are fixed in `lane/s4-d1f`, merged and on `future` (`7c1d60bf63`). Re-reviewed independently on 2026-11-29: nothing rated high, six medium, listed in `../../mobile/risks-and-decisions.md` section 5 (D5) and owed to a follow-up lane, S4-D1F2 |
| S4-D1F2 (the six medium findings) | Twenty-eight commits, merged after five independent reviews. History: ten commits first; A second independent review (2026-11-29) said do not merge. High, H1: the role's credential is not denied by default, because the whole gateway surface sits outside the authorization gate; a role can change provider credentials, enrol a device and receive a credential nothing revokes, and change the profile. Medium, M1: the start-up sweep is keyed on modification time, so a role that outlives a crash is never swept and a clock stepped back sweeps a live session. Medium, M2: a checkout timeout kills only the top git process. Low: the allow is not bound to the input (L1); `PermissionAsk.input` has no serde default (L2); the copy deadline is checked only between entries (L3); the log is once per attempt (L4). State: those were fixed on the lane (seven more commits; the shards pass). A third independent review (2026-11-29) again said do not merge. High: the role gate and the identity bridge handlers read different credential headers, so a request with two headers passes the gate and reaches `POST /v1/auth/bridge/oauth-client`, which issues a client secret nothing revokes. Medium: a token exchanged from the role's key with a caller-chosen session id outlives revocation; a failed revocation at the normal end of a session is never retried. The fourth fix round is on the lane (24 commits, head `132fbf19d4`, 2026-11-29 16:09 UTC; the eight shards pass): the role gate reads every value of the three credential headers and refuses the request when any is a role's, and the bridge handlers take their credential through the same reading (a request may carry two, O14); a token exchanged from a purpose-bound key is bound to the key's own session, so it ends with it; a failed revocation at a session's end keeps the data root with an ended marker, and the start-up sweep revokes it; the role's allowlist names each route by method and template (11 routes, among them read of the owner's entitled plugin bundle files); a start with no cgroup parent is refused as `IsolationUnavailable`. The lane was merged over the head of `future` (`eb5a5a225b`) and reviewed a fourth time (2026-11-29 16:21 UTC): **do not merge**. High: the role exchanges its key for a bridge token on an allowlisted route, then presents that token in the form body of the OAuth token endpoint (`grant_type` token exchange, any public client id); the endpoint is outside both gates and checks only signature, issuer and audience, so it issues a token with no purpose and a fresh session, which no revocation or sweep ends, and for the client's owner. Medium: nothing bounds what a role writes to disk. Low: host-side git over the work tree has no timeout; two tests pass with or without their fix; a helper that calls `setsid` survives the group kill. Every finding of the three earlier reviews rated high or medium is closed. Fifth fix round (2026-11-29): a token bound to any purpose is refused as a token-exchange subject and provisions no bridge OAuth client (three tests that obtained a token or a secret before the fix); what the role writes is polled against a bound and the session killed past it; the git steps of the patch have a deadline and kill their process group; a checkout runs in its own cgroup leaf; the role gate is tested on the real mount. The fifth independent review (2026-11-29 19:47 UTC, `d41b8c7b83`) said **merge**: nothing high in the range, every earlier high and medium closed. **Merged.** Owed before Remote may be on by default, from that review: the written-bytes bound misses inode exhaustion and a burst between polls (a quota on the session root is the real fix); the per-user cap is checked after the checkout while a node slot is held; the role can read `/api/v1/health/detail` (prefix match); finished sessions leave their workspace on disk; the `setsid` test runs only on a node with a delegated cgroup. Outside this lane and older than it, reported to the owner: the OAuth token endpoint accepts a client whose authentication method is `none` for the client-credentials and token-exchange grants and issues a token for that client's owner without checking the client's allowed grants. Left open on purpose, both low: the allow carries no hash of the input; the checkout size is polled every 250 ms. Also found by the mobile session: a Remote start refuses any uploaded bundle (`WorkspaceUnsupported`), so chat attachments cannot start a session yet |
| S4-B3 Local publish and control | **Written end to end, 2026-12-01; compiles in the template's root build at core `e1f6bb82f0`; no test run.** The engine's journal and uploader (in order, resuming with no gap or duplicate, trimming what is acknowledged, offline and refused said; `31ea1f7ddd`); the instance's ingest (the first upload opens a device-reported record, duplicates skipped, a gap or another device refused, off unless the profile admits it; `217aeb283e`); the device its verified credential names carried on the gateway principal and three bridge routes (events, controls, acknowledge) refused without one (`8bdbc6ee4e`); the device consuming its control queue once across reconnects, the bridge profile saying whether device sessions are admitted, `DeviceSessions` (`61de3127dc`); the sqlx cache (`b62b780fc8`). Not done: the device's old session store is still a source of truth beside the journal. Never exercised: `device_sessions.admit` is off in the local profile. Unreviewed: the device principal and the three routes (lane S1) |
| S4-C1 Clients onto the stream | **Device half written, 2026-12-01** (template `4f820d7c`): the desktop publishes a local session while it is in a tab, open or running, takes its controls, and shows the record's state as one fact in the details panel. Compiles (`ui-check`); its tests have not run. Left: sessions in every mode drawn from the instance's stream, the device-reported label on a second client, the `Remote` start offer with its workspace choices. Open for the owner: who records an approval for a device-published session |
| S4-C2, S4-C4 | Not started |
| S4-C3 Scheduled sessions | Not started |
| Stage gate | Not met |

Remote may be on by default only after: model calls in the server's process; one real Remote session on a node with a delegated cgroup (which also confirms the role's route allowlist and runs the `setsid` test); and these nine items. (1) A quota on the session root in place of the polled write bound, which misses inode exhaustion and a burst between polls. (2) The per-user cap checked before the checkout. (3) `/api/v1/health/detail` closed to a role. (4) A finished session's workspace removed. (5) The `setsid` test run on a delegated cgroup. (6) The allow bound to a hash of its input. (7) A minimal root, so `/proc/self/mountinfo` shows nothing of the node. (8) An allow-for-session on the widening tool must not auto-allow later widenings in a Remote session (`approvals/service/granted.rs` allows by tool name; found by the review of the S3-W2 merge, older than it). (9) The session's workspace and data root settled to their real paths before the launch: the sandbox opens every root without following a symlink, so a storage path with a symlinked component refuses every Remote start (the system directories are settled since `92f29d8c11`). Whether Remote must also refuse a node without process isolation is O12. No test starts the real role launcher's policy; the real Remote session on a delegated cgroup is the first proof of it. **State, 2026-12-01 (core `f4f6cf72ef`, `55c266425f`, `ab61912ed0`; written, pushed, not yet compiled: harness milestone 3).** Closed in code, each out of `OWED_BEFORE_DEFAULT`: (2) the place under the per-user cap is taken before the checkout and a failed checkout releases it, leaving a `Failed` record; (3) the role's routes behind the authorization gate are matched by method and template, so the health detail is refused; (4) the workspace is removed once the changes are left, kept on a failed patch, and the start-up sweep clears leftovers; (6) the approval view carries the input's hash, a decision may name it and the server refuses another, the recorded decision and the role's reply carry it, the engine refuses a bound allow for other input, and a Remote role reads its controls with `read_bound_controls`, which drops an allow without a hash; (7) a process confined to named roots builds its own root on a small tmpfs and pivots into it, so `mountinfo` shows only its own mounts and a path outside its roots is absent, not refused; (8) a widening is never answered from a session grant and an allow for the session given to one in a Remote session is recorded as a single allow; (9) the session root is settled to its real path after the owner lock creates it. Open: (1) the quota, which is the owner's choice between an operator-provided filesystem with quotas and a tmpfs or overlay workspace copied out through a mount descriptor (no unprivileged mechanism gives a size and inode bound on a workspace that outlives the role, which the patch step needs), so the poll stays as the only bound; (5) the `setsid` test no longer uses `pgrep` and its header names the `systemd-run --user --scope -p Delegate=yes` command, and it has not run on a delegated cgroup. Still owed beside the nine: model calls in the server's process, and one real Remote session on such a node. The node slot is still held during the checkout. **2026-12-01 08:35:** the seven compile in the template's root build at core `e1f6bb82f0` (13 minutes, green) and a Remote session that fails now records why (`fe771c2660`). No unit, conformance or integration test of them has run; the minimal root (7), the role allowlist (3) and the hash binding (6) are with an independent reviewer who was given the diffs alone. What is left before Remote may be on by default: the quota (1, the owner's choice), the `setsid` test on a delegated cgroup (5), model calls in the server's process, one real Remote session, and that review's findings.

## Screens of this stage and the experience bar

Every screen this stage adds is held to [`../../experience-standard.md`](../../experience-standard.md). S4-C1 is where two of its five claims are proven: live continuation on a second device (claim b, criterion X11), with the transcript opened at the live edge, tokens arriving in a live region, device-reported records labelled and approvals resolving across devices; and a 10,000-row transcript on virtual rows at the display's rate (claim d, X2 and X9). Schedules (C3) and memory (C4) each show their states as data, and removal of a recalled fact is an optimistic action with a visible rollback (X10). The optimistic state machines themselves (approve, deny, steer, cancel, widen, mode switch, the offline queue) are built in core's client for this stage.

## Wave P — prototypes, two lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S4-P1 Remote isolation prototype** | a throwaway branch | None that is kept | Start the headless runtime on a runner node at each isolation level (`../architecture/11-execution-modes.md` section 7): the Linux sandbox alone; a container per session; where the hosting offers it, a small virtual machine per session. In the container hosting the instance actually uses. Report: which levels start; cold-start time and memory per session; whether one session can observe another; egress control |
| **S4-P2 Record and checkout prototype** | a throwaway branch | None that is kept | Publish a local session's events to a stub ingest with a forced disconnect and resume. Clone a repository into a session workspace with a credential scoped to that session, using what the instance's existing connectors provide. Report: what the connectors offer and lack; upload volume for a typical session |

Both are deleted. Their reports fix the default isolation level and the checkout design before wave A.

## Wave A — contract, one lane then one review

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S4-A1 Contract** | core | The shared models crate (wire types, route constants); schema files (no handlers) | The session record: the event set in the existing AG-UI types with typed custom names; the provenance of a record (written by the instance, or reported by a device); the publish and control wire types; the schema for the session log, the transcript and the control queue. `RemoteIsolation`. The workspace source (none, a repository checkout, an uploaded bundle) |
| **S4-A2 Contract review** **(review)** | core | None | A device publishes only its own sessions; control reaches only the session's device; approvals are owner-only and a timeout denies; a device-reported record is marked as such everywhere it is shown |

**Wave gate (L1).** Offline check of core.

## Wave B — three lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S4-B1 Session record** | core | A sessions area in the agent-runs entry crate and its repository; emission in the engine's run module | Sessions as contexts with a mode. The durable per-turn log and the resumable stream, with messages and state snapshots on open and deltas after. Approvals through the existing governance approval table |
| **S4-B2 Remote runtime** | core | A run handler in the agent-runs crate; the headless role in `systemprompt-harness/src/command/**` | The instance starts the same binary's headless role on a runner node at the configured isolation level, over a provisioned workspace. Model calls and verdicts in process. Per-user and per-node limits. Per-session isolation of workspaces and credentials. Changes leave a checkout as a branch or a patch |
| **S4-B3 Local publish and control** | core | `systemprompt-engine/src/run/publish/**`; `systemprompt-device/src/control/**`; ingest and control routes in the gateway entry crate | In the two local modes: append events to a local journal and upload in order, resuming after a disconnect. A control queue to one device: approve, deny, steer, cancel, with replay after a reconnect. Offline shown as such. The device's old session store as a source of truth is removed; the journal is a buffer |

**Wave gate (L1).** Offline check of core's root workspace; the source gates.

## Wave C — four lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S4-C1 Clients onto the stream** | template | The shell's session state | The desktop renders sessions in every mode from the instance's stream. A record reported by a device is labelled. Starting a session offers `Remote` with its workspace choices |
| **S4-C2 Scenarios** | core | The golden runner and doubles | Every golden scenario in `Remote` against the same expected traces. New scenarios: a local session's stream opened on a second client mid-turn; upload resumes after a disconnect with no gap and no duplicate; control sent while the device is offline; a remote session with no workspace; one with a repository checkout; two remote sessions that cannot see each other; a remote session at its resource limit |
| **S4-C3 Scheduled sessions** | core | A schedules area in the agent-runs entry crate; a job in core's scheduler | A stored prompt, workspace source, agent and schedule that starts a `Remote` session when it fires (`../architecture/12-workbench-and-automation.md` section 4). Create, list, pause, run on demand. Per-user caps; a schedule that fails repeatedly pauses itself. An unanswered approval denies |
| **S4-C4 Memory** | core | `systemprompt-engine/src/memory/**` | Recall before a turn through core's memory capability, contributed as a prompt section and recorded in the turn. The closed turn emitted for learning. Routes for a user to see what was recalled, see what is held, and remove an item. An opt-in slice an instance can disable (section 5) |

## Wave D — reviews, parallel, read-only

| Lane | Reviews |
|---|---|
| **S4-D1** **(review)** | Remote: isolation between sessions; credential scope for checkouts; network egress; resource limits |
| **S4-D2** **(review)** | The record and control: ownership, addressing, replay, provenance |
| **S4-D3** **(review)** | Scheduled sessions (unattended execution: limits, approvals, who may create) and memory (what is retained, per-user scope, removal) |

## Stage gate (L2)

| Check | Must hold |
|---|---|
| Golden scenarios | The same normalised traces in all three modes |
| Session record | A session in any mode is listed and readable on a second client; its stream resumes without loss |
| Isolation | The two-session and resource-limit scenarios pass at the configured isolation level |
| Scheduled sessions | A schedule fires and its session appears in the owner's list; a failing schedule pauses itself |
| Memory | A fact learned in one session is recalled in a later one, shown as recalled, and gone after the user removes it |
| Reviews | No open high-rated finding |
| Evidence run | A `Remote` session started from one client and followed on another; a local session followed on a second client |

## Exit criteria

1. Stage gate green.
2. Every session, in every mode, is on the instance and visible on every client, with its provenance.
3. The remote runtime is the same binary as the local one.
4. `../architecture/11-execution-modes.md` matches what landed.

## Gaps handed over by the S2 triage

The triage of the engine ledger at the S2 close gave this stage 3 causes (110 ledger rows). Each is reference behaviour the harness lacks, not a defect; the rows stay in the ledger until the stage lands them.

| Gap | Where | Ledger rows | Owner |
|---|---|---|---|
| Runs live in memory, so a process restart neither resumes in-flight turns nor settles left-over tool calls, jobs or reports. | run/session/runs.rs; run/inner.rs | 36 | S4 |
| Background jobs and their output live in memory only and are not persisted until acknowledged. | tools/shell/jobs.rs `BackgroundJobs` | 38 | S4 |
| Session listing, paging, forking, agent or model switch entries, change-log replay and subscriptions are thin or absent. | run/engine.rs; store/ | 36 | S4 |

## Decisions reserved to people

- The default `RemoteIsolation` for the reference instance, informed by the prototype.
- The per-user and per-node limits.
- The retention period for session records.
- Merging the programme branch into `future`.
