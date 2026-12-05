# S5. Device composition

**Goal.** The harness is a composition of members. Its `main` is one line; its features are slices; a member outside the kernel can add a tool, a view and a theme.

**Entry.** S3 closed. The S2 suites are the safety net: this stage changes how the harness is assembled and must not change what it does.

**Specification.** `../architecture/03-composition-contract.md`, `../architecture/02-target-architecture.md` sections 4 to 6.

## Wave A — contract, one lane then one review

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S5-A1 Shared machinery** | core | `crates/shared/provider-contracts/**`; `crates/shared/extension/**`; `systemprompt-harness/src/contract/**` | Move the composition machinery (slots, standing, typed state, provide and factory types, dependency ordering, withholding) down into `systemprompt-provider-contracts`, untangling its one reference to a database handle. `systemprompt-extension` re-exports it, so no server crate changes. In `systemprompt-harness`: `HarnessExtension`, `HarnessContributions`, the device reserved shapes, `BrandDecl` and `ThemeDecl` as data, mount-point ids, and the `harness.members` block with its admission rule The contract also fixes two things S0 left to it: the header and the stored column that carry a fork's brand, introduced with `BrandDecl` (D43; `x-systemprompt-client` stays the closed client kind), and whether `harness.members` absorbs `host_extensions` or the field stays as its additive half (`../architecture/04-host-integrations.md` section 3.3). Two live sources of member enablement are not kept |
| **S5-A2 Contract review** **(review)** | core | None | Reserved shapes cannot be claimed by an extension-standing member; admission withholds, never partially admits; `harness.members` can narrow and never widen; no server crate's public interface changed |

Serial: every other lane in this stage compiles against S5-A1.

**Wave gate (L1).** Offline check of core; `systemprompt-harness` links no database, HTTP-server or SQL-parser crate (the closure gate proves it).

**Early L2.** One core push run here, because 44 crates depend on the contract crate and a break must be found before three lanes build on it.

## Wave B — three lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S5-B1 Composition runtime** | core | `systemprompt-harness/src/composition/**` | `HarnessComposition`: `with`, `without`, `declare`, `admit`, `run`; roles `desktop`, `run`, `serve`; state built in dependency order; slots built; admission re-run on a new manifest |
| **S5-B2 Engine members** | core | `systemprompt-engine/**` | `src/extension.rs`. Every built-in tool, agent, command, prompt section, instruction source and skill source becomes a contribution, written against the execution environment so it runs unchanged in every mode. The built-in tool list function is deleted. The model transport moves onto core's wire codecs |
| **S5-B3 Device members** | core | `systemprompt-device/**`, `systemprompt-drive/**`, `systemprompt-harness/src/{governor,projection}/**` | Governor, accounts, sync, projection and Drive as members with core standing. Settings blocks typed. Background work declared as tasks |

**Wave gate (L1).** Offline check of core.

## Wave C — three lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S5-C1 Shell members** | template | `extensions/harness/shell/**`, `extensions/harness/shared/**` | The shell owns a view slot and the closed mount-point list. Existing views become contributions. Strings become a bundle. `Services::start` and the untyped map are deleted; the shell resolves handles from built state. `main` becomes one line |
| **S5-C2a ThemeDecl data and validation** | core | `crates/shared/theme/**` (crate `systemprompt-theme`; moved out of `crates/app/harness/src/theme` on 2026-11-29) | Split out on 2026-11-29 and landed early, ahead of the rest of this stage, as front-end F1a wave A ([`../../frontend/stages/f1a-theme-source.md`](../../frontend/stages/f1a-theme-source.md)): `ThemeDecl`, `resolve`, `validate`, the motion sampler and `digest` (`../architecture/03-composition-contract.md` section 8). Toolkit-free Superseded 2026-12-05: the crate is the template's `systemprompt-theme-decl`; core holds no theme crate. |
| **S5-C2b Brand** | template | `extensions/harness/brand/**` | `BrandDecl` replaces the enum. Packaging reads `package --describe`. Themes are not this lane's: they are `ThemeDecl` data from S5-C2a, applied by the front-end set's `ui-theme` |
| **S5-C3 Slices and an outside member** | core, template | Facade feature tables (through the integrator); `extensions/harness/examples/outside-member/**` | Slices as facade features; `harness::reference()`. A sample member crate, outside every kernel crate, contributing one tool, one view at a mount point and one theme: the proof that the sink is sufficient and that a type-erased contributed view works with the pinned toolkit |

**Wave gate (L1).** Offline check of what compiles on Linux; the rest at L2.

## Wave D — workbench, four lanes, parallel

Specification: `../architecture/12-workbench-and-automation.md`. Each is a member contributed through the sink, which is the test that the sink is sufficient for real features.

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S5-D1 Terminal** | core, template | `systemprompt-engine/src/terminal/**`; `extensions/harness/views/terminal/**` | A pseudo-terminal through the session's execution environment, in every mode, and a native terminal view at a dock mount point. Untrusted output filtered. Not in the session record unless attached |
| **S5-D2 Preview** | core, template | `systemprompt-engine/src/preview/**`; `extensions/harness/views/preview/**`; the instance's per-session preview proxy | Detection of a listening port. A pane using the platform's web view, confined to the session's preview origin with no bridge into the app; system browser as fallback. For `Remote`, an authenticated per-session proxy address |
| **S5-D3 Parallel sessions, schedules and memory views** | template | `extensions/harness/views/{sessions,schedules,memory}/**` | Starting a session in its own working copy; finishing one (merge, pull request, discard). Creating, pausing and running schedules. Seeing what a turn recalled and removing a remembered item |
| **S5-D4 Workbench review** **(review)** | — | None | The terminal as a user-driven execution path; the preview pane's confinement and the proxy's authentication; that the web view exists only in the `preview` slice |

**Catalogue rows deferred to this stage.** 10 rows of the reference-test catalogue wait here (`../testing/04-test-migration.md` section 1.1): members activating independently; members contributing views, themes, tools and commands. S5-C3 ports them against the outside member.

## Stage gate (L2)

- Every S1 and S2 check, unchanged, on all three systems. No expected trace edited.
- New: a terminal session in each mode; a preview of a served page locally and through the remote proxy; the screenshot tour gains the terminal, the preview pane, parallel sessions, schedules and memory.
- New: a composition-boot test per windowless form the lifted code can express (`run`, `serve` without a window); the outside member's tool runs in a golden scenario; its view and theme appear on the screenshot tour.
- The harness composes itself only through the sink: a gate fails on a kernel crate naming a member crate.

## Exit criteria

1. Stage gate green at one commit.
2. The built-in tool list function, the fixed service wiring, the brand enum and the untyped extensions map no longer exist. (S5-C2a may already be closed under front-end F1a.)
3. The outside member builds without editing any kernel crate.
4. `architecture/03-composition-contract.md` matches the signatures that landed.
5. No catalogue row deferred to this stage is `open`.

## Gaps handed over by the S2 triage

The triage of the engine ledger at the S2 close gave this stage 2 causes (19 ledger rows). Each is reference behaviour the harness lacks, not a defect; the rows stay in the ledger until the stage lands them.

| Gap | Where | Ledger rows | Owner |
|---|---|---|---|
| Tools come from a fixed built-in set plus MCP servers; there is no namespaced registration layer to validate. | run/tools/registry.rs | 6 | S5 |
| The headless entry: no stdin prompt, no attachments, no waiting on background work, no log level flag or channel log files. | harness command/run.rs, command/args.rs | 13 | S5 |

## Decisions reserved to people

- The timing of S5-A1 on `future`, agreed with whoever owns that branch: it touches two crates every server crate depends on.
- Merging the programme branch into `future`.
