# Harness: future architecture and implementation stages

> **Not current functionality.** Everything under `documentation/future/` describes
> work that is designed but not built. Nothing here is shipped, and nothing here
> has been built or run. For what the platform does today, see
> [`documentation/`](../../README.md).

This directory is the technical specification and the staged implementation
sequence for making the desktop harness a first-class part of the platform and
retiring the bridge into it. It is written so that several people or coding
agents can work on it at the same time without colliding.

## The intended state

1. **Two tiers only: core and the extension.**
2. **Core** holds the wire contract, the device composition machinery and every governed device capability, in eight crates, each capability an opt-in feature. Core links no window toolkit.
3. **The extension** is the single build site for any device product: a one-line `main`, a composition, the window and views, brand, theme, packaging and the product's own members. It lives in the template (MIT) and is forked by installs, with the layout installs already use.
4. **The bridge is retired.** Its non-GUI code becomes core device crates; its window is rewritten as native views in the extension; the no-window composition keeps its product name. Core's release stops building, testing and signing a desktop binary.
5. **The standalone harness repository is dissolved**: engine and governance into core, shell into the template.
6. **One runtime, three typed execution modes.** The loop and its tools are implemented once in core and run `Unrestricted` or `Sandboxed` on a desktop, or `Remote` in the instance's sandbox. The instance is the record of every session in every mode, so every client sees them all.

## Layout

| Path | Purpose |
|---|---|
| [`stages/overview.md`](stages/overview.md) | **Start here to do work.** Stages, waves, the crate list, the dependency graph, what runs in parallel |
| [`stages/operating-model.md`](stages/operating-model.md) | How a lane works, what it owns, and the three validation levels |
| `stages/s0-…` to `stages/s9-…` | One file per stage: waves, lanes, owned paths, gates, exit criteria |
| [`testing/`](testing/) | The deterministic test strategy: scripted instance, golden scenarios, comparison against a reference agent, migrated test catalogue, evidence |
| [`architecture/`](architecture/) | The specification the stages implement |
| [`risks-and-decisions.md`](risks-and-decisions.md) | Risks with mitigations; every decision taken; the few still open |

### Architecture reference

| File | Answers |
|---|---|
| `01-current-state.md` | What exists today in the harness repository, the bridge, core `future` and the template |
| `02-target-architecture.md` | The two tiers, the eight crates and their layers, slices, every deployment form |
| `03-composition-contract.md` | The member trait, the sink, phases, standing, reserved shapes |
| `04-host-integrations.md` | Managing third-party coding agents; host identity and what a host-owned host is; `host_extensions`; orchestration |
| `05-bridge-split.md` | The bridge module by module: core, extension, or retired |
| `06-harness-repo-disposition.md` | The harness repository crate by crate |
| `07-template-extension.md` | `extensions/harness/*`; flavour; licence; what a fork owns |
| `08-platforms-and-packaging.md` | Windows, macOS, Linux; packaging and signing |
| `09-quality-and-gates.md` | Standards, gates, which core gates device crates meet and which are scoped, security review |
| `10-release-and-fleet-handover.md` | Release after the change; moving installed bridges |
| `11-execution-modes.md` | One loop in core; the `Unrestricted`, `Sandboxed` and `Remote` modes; the sandbox policy; the instance as the record of every session |
| `12-workbench-and-automation.md` | Parallel sessions with isolated working copies, the integrated terminal, the preview pane, scheduled sessions, memory |

Phone apps built from the same extension are specified in the sibling set, [`../mobile/`](../mobile/README.md). The theme source, the window toolkit (Rune, replacing `gpui-kit`) and how every screen is written and proven headlessly are in [`../frontend/`](../frontend/README.md); where it amends this set, the amended text says so.

## Founding decisions

| # | Decision |
|---|---|
| D1 | A harness is a type of extension. One extension point builds every device product |
| D2 | Two tiers only: core and the extension. No separate kernel repository |
| D3 | The bridge is deprecated and moved into the harness. Core stops building it |
| D4 | The bridge's code is split between real core crates on `future` and the extension |
| D5 | Bridge functions extend to other coding agents; the product grows into orchestration above the agents |
| D6 | One composition serves every form: governing individual agents, a custom harness, no harness, headless, locked-down machines. Slices are thin and opt-in |
| D7 | Standard views live in the template, forked, MIT, with the same architecture as existing installations |
| D8 | The harness repository is retired first, then the result is proven, then it is restructured |
| D9 | Testing is deterministic. No stage spends money on model inference. Parity is measured against an unmodified reference agent and against a catalogue of migrated tests |

D10 to D49 (crate list, publishing, contract placement, layout, naming, Linux, deprecation, evidence, signing, execution modes, and what S0 decided about the host, the lift and the reference pin) are in [`risks-and-decisions.md`](risks-and-decisions.md) section 3.

## Status

Hosted at core `6e2d2652f7` (2026-11-29 16:10 UTC; later heads are read on the status page): `CI`, `Quality`, `Supply Chain` and `Parity` green. Template `453752b2`: `Harness`, `Flavours` and `UI` green; `Gates` and `Mobile` red on paths outside the harness (the front-end's CSS token gate, the mobile app).

| Stage | State |
|---|---|
| S0 Foundations | Done. The eight crate skeletons, the closure gate, the scripted-instance interface, the template scaffold, both inventories and the lift's pin at `a214511` are on `future`. Host `harness` is on `future`; merging the host variant to `next` is a person's decision |
| S1 Lift | Code complete; stage gate green (core CI, Quality and Supply Chain at `78b09798e9`; the template's `Harness` workflow on Windows, macOS and Linux and its `Gates` at `9120a496`), and the Windows rows now also proven on a real Windows 11 machine: toolchain, shell tests, the installer packed and test-installed. On `future`: both imports at `a214511`; `systemprompt-engine`, `-device`, `-drive` and `-harness` compile on core's types and meet core's gates, with the module-order, no-window and foreign-name gates; 858 of the 877 lifted tests relocated (19 retired with reasons) and passing, on the native Windows and macOS job; the device reads a manifest tolerantly (unknown hosts and malformed ids skipped, everything else strict); `ExecutionSource::HookHarness` with mcp migration 022; the shell, views, theme, brand and shared crates in the template (one brand; the second exported as a patch), its tests a workspace of their own, 269 tests passing at the lift and 532 at template `c667ebad` (531 on Windows, 532 on macOS and Linux, none failing, in the template's `Harness` workflow, green on all three systems with `Gates` at that commit); 536 pass locally at `b02b71c0`, whose hosted Windows, macOS and Linux test jobs are green. The shell takes its single-instance lock and hand-off from core: on Linux three second starts carrying a link each exited 0 within 50 ms, left one window and navigated it; its two Windows test fixes pass on the hosted runner, and the first was also confirmed on the Windows 11 machine. macOS has run on hosted runners only. Open: RUSTSEC-2026-0459 (bundled SQLite in the engine's store) is ignored with a reason until rusqlite can move; archiving the harness repository and handing the second brand to its install are a person's acts |
| S2 Parity and proof | Stage gate met on every row a machine here can prove (`stages/s2-parity-and-proof.md`, "Stage gate"); two rows wait on a person: the macOS run, and a person looking at the screenshots and the evidence folder. On `future`: the scripted instance; the headless `run` and `login --stdin`; 24 golden scenarios; the comparator and parity ledger, whose side-by-side command reports 0 unclassified differences; the reference runner at the pinned tag `v2.4.2`; migration batches 1 to 3 in core and batch 4 in the template, each with a per-case `cases.md`, counted by `scripts/parity/count-cases.py` and published in `testing/04` section 1.2 (6,422 case rows: 1,232 passing, 2,393 in the ledger, 477 tour states; none `open`, `written` or `manual`, so `count-cases.py --check` exits 0, with the template's `app` and `panels` batches at no manual row). A full side-by-side run at `37968ba2ae` has all 48 harness runs the same as their expected traces and, against the reference, 8 runs the same, 34 with intended differences only, 2 with a gap (background subagents, owned by S9-C2) and 4 skipped as harness-only; no classification is marked unsure. The template's `just harness-e2e` runs the headless harness against a real template server whose model upstream is the scripted instance; its five assertions (run completes, one request row per model call, the tool call recorded as `hook_harness`, a denial shown and audited, every model call on loopback) passed in 10 runs of 10 against core `095d3bf07e`. The evidence command has run end to end on a real Windows 11 machine with all seven steps passed (core `423d5bed0b`, template `5fc985fe`): toolchain, shell tests, the Dev and release installers packed and the release one test-installed, the 24 golden scenarios, the device-native suite and the screenshot tour, with no inference spend; its captures are on a review page (https://claude.ai/artifact/RZ5Cf2Xn6fV5EbK2NtRgZk: 39 Windows captures and the same 39 on Linux, each opened, none failed or blocked; 30 of the 58 tour states on the manual walk, each with its reason). The migrated tests found 17 engine defects, fixed (8 in the shell scanner, 9 in the engine); the triage of the 645 remaining engine ledger rows found six more, three permission and three data-loss, fixed in `f613dda9c5`, and 43 gaps that now sit with their owner stages (one table in each stage file, the engine ring's in the S2 file). A refused sync stays the reported status until a later attempt ends otherwise. Hosted at the close: core `CI`, `Quality` and `Supply Chain` green at `423d5bed0b` (`Parity` last ran green at `37968ba2ae`); the template's `Gates`, `Harness`, `Mobile` and `Flavours` green at `5fc985fe`, pinned to it. Waiting on a person: every tour state captured on a real macOS machine (macOS has run on hosted runners only); a person looking at the screenshots; whether every revert asks first; full URL or host for fetch approvals. After the close (2026-11-29) the five defects the captures showed were fixed and are on `future`: the Governance heartbeat says "Waiting for the first report" on a signed-in device and an offline section says "Nothing is loaded in this session"; a refused sync names a bad signature or a stale manifest (core `572ca9372b`, template `549be7ab`); a start the single instance refuses prints why, logs it and exits 1; the brand version is the shell workspace version. The Linux captures have not been retaken on the new pair |
| S3 Execution environment and sandbox | In part, delivered under mobile lane names. On `future`: the contract for execution modes, availability and policy (mobile lane M-C1, `dcf2c81716`); every tool effect through the execution environment, with the environment-effects gate on the gate list, and the Linux sandbox backend enforcing one policy (mobile lane M-B2, `bdb4a1906e`, gate `08ea5b25d3`); mode availability on the server side (with S4-B2, `3db9521f9a`). Also in: availability, session-scoped widening and presets (S3-B3 core half, `5ea3c5c3a6`) and isolated working copies (S3-B4, `fb254a1de3`), neither wired into session start. Open finding: the Linux backend leaves the host's process table visible. Lane S3-B2L gives a confined process its own process namespace and a `/proc` of its own processes only; it is in after two independent reviews (the second said merge; `/proc/self/mountinfo` still shows the node's mount table, a low finding with a follow-up). The wire-in of availability, widening and working copies into session start (lane S3-W1) is **not merged**: two independent reviews said do not merge; it is redone with a record the launcher owns. The macOS backend choice is written up (Seatbelt with a filtering proxy) and waits on the owner. Not started: the P1 report written up, the macOS backend (rest of S3-B2), the shell's mode selector, conformance on both backends (S3-C1), scenarios in both local modes (S3-C2), the review (S3-D1), the 51 ledger rows. Lane table in `stages/s3-environment-and-sandbox.md` |
| S4 Remote runtime and the session record | In part. On `future`: the contract and the session record (S4-A1, S4-B1, `c6b8ab4f72`); the Remote runtime, **off by default** (S4-B2, `3db9521f9a`, `d32a8303c4`); the first security review's fixes (S4-D1F, `7c1d60bf63`). Not merged: `lane/s4-d1f2`, which closes the first re-review's six medium findings; two further independent reviews each said do not merge (the third, after the second's findings were fixed: one high, a two-header bypass of the role gate; two medium). The fourth fix round was reviewed (2026-11-29): do not merge, one high (the role's token can be exchanged at the OAuth token endpoint for one with no purpose), one medium (no disk bound). A fifth fix round is open. The fourth round: the gate judges every credential header, an exchanged token is bound to the key's own session, a failed revocation is left for the start-up sweep, the allowlist names method and route, and a start with no cgroup parent is refused. It merges only on an independent "merge". Not started: local publish and control (S4-B3), clients on the stream (S4-C1), Remote scenarios (S4-C2), scheduled sessions (S4-C3), memory (S4-C4), the D2 and D3 reviews, model calls in the server's process, one real Remote session on a delegated cgroup, the 110 ledger rows. Status table in `stages/s4-remote-and-session-record.md` |
| S5 Device composition | Not started. S5-C2 is split (2026-11-29): S5-C2a, `ThemeDecl` data and validation, lands early in core as front-end F1a wave A and opened as a lane on 2026-11-29; S5-C2b, `BrandDecl` replacing the enum, stays in wave C |
| S6 Bridge split and integration | Not started |
| S7 Platforms, packaging, signing | Wave A in, opened early on disjoint paths: every target-system condition of `systemprompt-device`, `-engine`, `-machine` and `-harness` sits in a `platform` module behind one contract with Windows, macOS and Linux implementations (`scripts/lint-platform-confinement.py`, on the gate list); the Linux sealer keeps a sign-in between processes in the kernel keyring (O9), the Secret Service store is the `secret-service` feature; one instance per data root hands a second launch's arguments to the first (a named pipe on Windows, a Unix socket elsewhere). The Windows installer, and a Dev-channel installer beside it, have been packed and the release one test-installed on a real Windows 11 machine in the S2 evidence run at its close; macOS packaging has run on hosted runners only. Wave B in part (2026-11-29, template): S7-B3, the Linux shell registers its desktop entry and link-scheme handler, reviewed, review findings fixed (`1dee1fe6`); S7-B2, the macOS shell has its application menu, stays open without a window, reopens, renders its bundle plist from the binary and is signed for the hardened runtime (`dd5c8bb9`, `a2387580`), with **no menu-bar status item** because the pinned toolkit has no API for one (open decision O11). macOS has run on hosted runners only. S7-B1 Linux headless is in (`5acf03bb3a`): `serve`, and the golden scenarios on the Linux device-native job. Not started: wave C (after S6) |
| S8 Fleet handover and bridge removal | Not started |
| S9 Server half and orchestration | Not started |

Update this table in the commit that closes a stage.
