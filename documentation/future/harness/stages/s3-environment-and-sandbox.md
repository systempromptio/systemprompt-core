# S3. Execution environment and sandbox

**Goal.** Every effect a tool has goes through one execution environment. The runtime runs `Unrestricted` or `Sandboxed` on a desktop, from one loop, with typed mode availability.

**Entry.** S1 and S2 closed. The golden scenarios are the proof: the same scripts must produce the same normalised traces in both local modes.

**Specification.** `../architecture/11-execution-modes.md` sections 1 to 4, 9 and 10.

This stage is local only. `Remote` and the session record are S4.

## Status (2026-11-29)

Part of this stage landed on `future` under mobile lane names, because the mobile programme needed the contract and the Linux backend for `Remote`.

| Lane | State |
|---|---|
| S3-P1 Sandbox prototype | The Linux mechanism was chosen by building it (M-B2). The macOS choice is written up (2026-11-29, evidence folder `reviews/s3-p1-macos-backend-2026-11-29.md`, mostly from reading, few primary sources checked): Seatbelt, a generated profile applied by a launcher before the runtime starts, with all network denied except one loopback port behind which a filtering proxy enforces the allowlist. It can be proven only on hosted macOS runners and a real Mac. The owner has not yet confirmed it |
| S3-A1 Contract | In: mobile lane M-C1, `dcf2c81716` |
| S3-A2 Contract review | Not run as its own lane; the S4 security reviews read the mode and availability types |
| S3-B1 Tools onto the environment | In: mobile lane M-B2, `bdb4a1906e`; the environment-effects gate is on the gate list (`08ea5b25d3`) |
| S3-B2 Sandbox backends | Partly in: Linux (M-B2, `bdb4a1906e`). macOS not started |
| S3-B3 Availability and policy | Core half in (`5ea3c5c3a6`): availability per surface and platform with a typed reason, never substituting a mode; a widening request built from a denial, checked against the instance ceiling and applied to one session; presets in one module. Not wired into session start in `run/`. The shell's mode selector is not started (it follows the front-end's screen-model move) |
| S3-W1 Wire-in (session start) | Five commits on `lane/s3-w1`, **not merged**. Two independent reviews (2026-11-29) said do not merge. The first: the draft checked the policy inside an unconfined process, so a Sandboxed session's commands ran on the host. The second, after a redesign in which a confined session runs only in a process its launcher confined: the record the launcher relaunches from sits where the confined program can write it; a repository's own filter drivers still run on the host when a working copy is made; "this process is confined" rests on one environment variable and no-new-privileges. Sound in it and to be kept: refusal of an unavailable mode, no substitution, Remote refused locally, children inherit, hardened git, writers kept in the store. Redone as S3-W2, below. Both reviews are in the evidence folder |
| S3-W2 Wire-in, launcher-owned | **In** (merge `0c8fe367fa`), after seven independent reviews of the wire-in (two of S3-W1, five of S3-W2); the seventh (2026-11-30 01:59 UTC, `fcc61b0a70`, `reviews/s3-w2-review5-2026-11-30.md`) said **merge**. What changed across the fix rounds: host-side git runs under Landlock and seccomp and can execute only git's own binaries, so a filter swapped into a repository's configuration cannot run on the host; one per-user writer registry, keyed by the settled root's device, inode and birth time, is consulted by both the unconfined engine and the launcher, and a session's slot follows it when a prompt changes its directory or it forks; the runtime's state lives outside the workspace, is owner-only and removed at the end, and the runtime cannot be inspected; the launcher rebuilds the starting policy at every launch and opens every root without following a symlink. A review of the merge itself then found that rule would have stopped every Remote start on a host where `/lib` and `/bin` are symlinks; fixed in `b1c4516175` before the push. **Owed before the shell's mode selector ships** (from the seventh review): a confined session with a widening onto another repository root, prompted there, is recorded as its writer with no slot (medium); a cancelled prompt or fork can leave a slot held until the process exits; a session prompted in a repository nested in its own root is refused with the wrong reason; a steered prompt that changes directory releases the old root's slot while a tool step may still write there; git outside the fixed system directories is refused. History: on `lane/s3-w2`, not merged at first. A third independent review (2026-11-29 20:14 UTC, `b49973839a`, evidence folder `reviews/s3-w2-review-2026-11-29.md`) said **do not merge**. It found the structure now right (the record outside the sandbox, a tamper test that proves it; confinement checked against the kernel; forks with no grants) and every finding of the first review closed or reduced, but: high, a filter planted through a conditional include (`includeIf`) still runs on the host when a working copy is made; medium, the second-writer rule does nothing for `run --mode sandboxed` because each launch has a private store; medium, the runtime's state, sealed token included, is written inside the user's repository and the confined shell can read the sealing key through `keyctl`; medium, the launcher reuses the recorded policy without rebuilding it and checks paths a concurrent session can swap for a symlink. The fix round (five commits, head `7a815e4cc0`) closed N4 and the lows and the static forms of the rest. A fourth independent review (22:12 UTC, `reviews/s3-w2-review2-2026-11-29.md`) again said **do not merge**: high, the configuration check and the git call it guards are two processes, so a confined writer can swap a conditional include in between and its filter runs on the host; medium, the writer slot is keyed by files the confined session can rewrite, and an unconfined engine does not see a sandboxed writer at all; medium, the runtime's memory is readable through `/proc` on hosts that allow it. A second fix round is open, structural this time: host-side git itself runs confined to executing git alone, and one writer registry keyed by the settled root's identity serves both paths. What the lane does: The launcher, outside the sandbox, owns a confined session's record and a resumed session takes its record from the launcher's statement (D53); "this process is confined" is verified against the kernel, not read from a variable; a repository's filter drivers are neutralised when a working copy is made; second writers, forks and reconciliation are in the store; `run --mode sandboxed` runs end to end in a golden test. All eleven findings of the two reviews are worked; its gates and 542, 333, 25 and 1 tests pass |
| Trust of a workspace a confined session wrote (O17) | Open, found by S3-W2 (its finding M-d). A confined session can write project-defined MCP servers, language servers and formatters into the workspace; they run on the host when the directory is later opened unconfined. Proposed rule: remember such a workspace and require the user to trust it again, bound to a hash of the configuration files, before any of them runs unconfined |
| S3-B4 Isolated working copies | In (`fb254a1de3`): a linked working copy on its own branch per session, the second-writer rule, cleanup refused while work is held. Not wired into `run/`; the session record has no field for it yet |
| S3-C1 Conformance suite | Partly in on the Linux backend. **Open finding (2026-11-29):** the case that reads another process's `/proc/<pid>/cmdline` is not flaky. The Linux backend leaves the host's process table visible; the test passed only when a race dropped the argument it looks for, and fails every time once the outside process keeps it. Lane S3-B2L gives the backend process isolation and makes the test strict. No macOS backend to run against |
| S3-B2L Process isolation on Linux | In, three commits (`dda147981e`, `e847cf0907`, `3a17cb2758`), merged after the second review; the full pre-push list and 30 of 30 conformance runs passed. History: an independent review (2026-11-29 15:43 UTC) said do not merge. High: the new `/proc` is mounted whole and readable under the policy, so host-wide entries (`/proc/cmdline`, `/proc/sys`, `meminfo`, `kallsyms`) are exposed; the fix is `subset=pid,hidepid=invisible`, with a refused mount treated as a failed probe. Medium: a supervisor killed between the fork and the parent-death signal leaves the confined process unsupervised; no conformance case tells the new backend from the old, and one case fails on a node that falls back. The fix round (`e847cf0907`, `3a17cb2758`) mounts procfs with those options, probes with the launch's own routine, closes the orphan window with a pipe, and adds two cases that fail on the old backend. A second independent review (2026-11-29 16:31 UTC, `3a17cb2758`) said **merge**: nothing high or medium. Left open, all low: `/proc/self/mountinfo` still shows the node's mount table (not new exposure; the fix is a minimal root with `pivot_root`, a follow-up before Remote is on by default); a signal death is reported as exit 128 plus the signal; stop and continue signals are not forwarded; the guarantee covers `/proc` only. Both reviews are in the evidence folder under `reviews/` |
| S3-C2 Scenarios in both local modes | Not started |
| S3-D1 Review | Not started |
| Stage gate | Not met |

## Screens of this stage and the experience bar

The mode selector and the sandbox-widening ask are the first harness screens built to [`../../experience-standard.md`](../../experience-standard.md). What that means here: the mode badge becomes the selector (E3); an unavailable mode is shown with its reason and never hidden (E1); a widening ask shows the exact root "and everything beneath it", applies optimistically at the relaunch, and the relaunch is a visible transition (E2, E6); isolation for a second writer is offered in place with the branch name; the re-trust prompt of O17 is a designed state; all of it works by keyboard (E8). They are built on Rune once the front end's wave 7 frame has landed. Until then they exist as screen models in core. They are not built a second time in GPUI. Each enters through X1 and X14.

## Wave P — prototype, one lane

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S3-P1 Sandbox prototype** | a throwaway branch | None that is kept | Run the lifted runtime's headless role, whole, inside each candidate backend on macOS and Linux with a policy of one writable root and a network allowlist of the instance only. Run three golden scenarios. Report: what broke (language servers, MCP child processes, git, package managers, file watching); the start-up cost; which Linux mechanism to adopt; whether the same Linux backend starts inside the container hosting the instance uses |

The prototype is deleted. Its report fixes the backend choice and the default policy before wave A.

## Wave A — contract, one lane then one review

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S3-A1 Contract** | core | The shared models crate (mode types); `systemprompt-engine/src/environment/**` (traits and types only) | `ExecutionMode`, `ModeAvailability`, `ModeUnavailable`. The `ExecutionEnvironment` trait. `SandboxPolicy` and its presets. The instance policy that names allowed modes. The request to widen a policy for one session |
| **S3-A2 Contract review** **(review)** | core | None | An unavailable mode cannot start; nothing substitutes one mode for another; an instance can only narrow; mode is recorded and shown |

**Wave gate (L1).** Offline check of core.

## Wave B — four lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S3-B1 Tools onto the environment** | core | `systemprompt-engine/src/tools/**`, `…/workspace/**`, `…/lsp/**`, `…/mcp/**` | Every effect a tool has (process, file, path, network) goes through `ExecutionEnvironment`. The host environment implements it directly. A gate fails on a tool that reaches the world another way. No behaviour change in `Unrestricted` |
| **S3-B2 Sandbox backends** | core | `systemprompt-engine/src/environment/sandbox/**` (platform modules) | The macOS and Linux backends, enforcing one `SandboxPolicy`. In `Sandboxed` the **whole runtime** starts inside the sandbox, so file tools, language servers, MCP child processes and anything a dependency spawns are confined by the operating system, not only by the environment trait. The instance is on the network allowlist so model calls and the session record still work |
| **S3-B3 Availability and policy** | core, template | `systemprompt-engine/src/environment/availability/**`; the shell's mode selector | Availability computed per surface and platform. `Sandboxed` is refused where no backend exists, including native Windows. A sandbox denial raises a request to widen the policy for this session (a path or a destination), answered like any approval. Policy presets, including one that admits the common package registries. The mode shown on every session |
| **S3-B4 Isolated working copies** | core | `systemprompt-engine/src/workspace/isolation/**` | `WorkspaceIsolation` (`../architecture/12-workbench-and-automation.md` section 1): a session may run in its own linked working copy on its own branch. Required when a second writing session starts on a repository that already has one. Cleanup only when the branch holds nothing unmerged and unpushed, or on confirmation. Recorded with the session |

**Wave gate (L1).** Offline check of core on Linux; the source gates.

## Wave C — two lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S3-C1 Conformance suite** | core | The sandbox conformance area in the test workspace | For each backend: write outside a root; read outside scope; reach a disallowed destination; escape the process limits; read a filtered environment variable; a child of a child; a symlink out of a root |
| **S3-C2 Scenarios in both local modes** | core | The golden runner | Every golden scenario in `Unrestricted` and in `Sandboxed`, against the same expected traces. New scenarios: two sessions on one repository, each in its own working copy, neither seeing the other's changes; cleanup refused while a branch holds unpushed work; an unavailable mode is refused with its reason; a denial followed by an approved widening; a denial followed by a refused one |

## Wave D — review, one lane

| Lane | Reviews |
|---|---|
| **S3-D1** **(review)** | Each backend against the policy; no path to the host from inside; no silent start without a backend; the widening request cannot exceed what the instance allows |

## Stage gate (L2)

| Check | Must hold |
|---|---|
| Golden scenarios | The same normalised traces as at S2: `Unrestricted` on Windows, macOS and Linux; `Sandboxed` on macOS and Linux |
| Parity with the reference agent | Measured in `Unrestricted`. No ledger row moved to `defect` |
| Conformance | Every case passes on both backends |
| Refusal | `Sandboxed` on native Windows, and on a machine with no backend, is refused with its reason |
| Evidence run | On a real macOS machine and a real Windows machine: a session in each available mode, with the mode visible |

## Exit criteria

1. Stage gate green.
2. One loop exists, in `systemprompt-engine`. No tool reaches the world except through the execution environment.
3. `Sandboxed` confines the whole runtime, and a sandbox that cannot start refuses the session.
4. Two sessions can work on one repository at once without colliding.

## Gaps handed over by the S2 triage

The triage of the engine ledger at the S2 close gave this stage 5 causes (51 ledger rows). Each is reference behaviour the harness lacks, not a defect; the rows stay in the ledger until the stage lands them.

| Gap | Where | Ledger rows | Owner |
|---|---|---|---|
| External-directory asks are per file (no batching, no repository save), the read tool recovers no misspelt names, a declined sibling request stays pending, plan mode asks for external directories. | tools/path.rs `guard_external`; run/tools/asks.rs | 5 | S3 |
| Path policy: a new file below a symlink to outside is judged by its target, in-project symlinks to outside need outside approval, patch reads before asking outside approval, canonicalisation failures are swallowed. | tools/path.rs `resolve`, `is_within`, `settle`; tools/builtin/patch/ | 17 | S3 |
| The shell scanner splits malformed, unterminated or incomplete PowerShell input best-effort instead of refusing it as unanalysable, and typographic quotes do not fail closed. | tools/shell/tokenize/mod.rs `split_commands`; lexer.rs `run`; tools/shell/authorize.rs `approval_patterns` | 27 | S3 |
| Commands inherit the whole host environment; nothing is removed. | tools/shell/process.rs | 1 | S3 |
| The model client adds no loopback hosts to the proxy bypass list. | llm/transport.rs | 1 | S3 |

## Decisions reserved to people

- The default mode a desktop offers.
- The default sandbox policy and presets, informed by the prototype's report.
- Merging the programme branch into `future`.
