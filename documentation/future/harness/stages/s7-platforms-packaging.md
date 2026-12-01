# S7. Platforms, packaging, signing

**Goal.** One platform contract with three real implementations; Linux headless; packaged and signed artefacts for Windows, macOS and Linux from one template push.

**Entry.** S1 closed for waves A and B (they work on core's device crates). S6 closed for wave C (it packages the bridge composition).

**Specification.** `../architecture/08-platforms-and-packaging.md`.

Windows and macOS already build, test and (on Windows) package from S1. This stage replaces stubs with real implementations and adds what a release needs.

**Catalogue rows deferred to this stage.** 15 rows of the reference-test catalogue wait here (`../testing/04-test-migration.md` section 1.1): the update flow, including replacing a running binary and release notes after an upgrade; installers and install-method handling for macOS and Linux; shell selection and environment on macOS and Linux; child-process-tree kill on real platform modules. The lane that delivers the feature ports its rows: S7-A2 the shell and process-tree rows, S7-C1 the installer rows, S7-C3 the update rows. For the update rows the instance side now exists in source (the harness feed with release notes, and a scripted instance that serves a harness release for a check, download and verify); the rows stay open until the harness drives that flow and its tests pass on each system.

## Status (2026-11-29)

| Lane | State |
|---|---|
| S7-A1 to S7-A4, S7-A5 | In (core): `5b36a20873`, `fc7fb98d31`, `11f0d3bba8`, `cbed8d0b75`, `3b8c0e3e1c`; the confinement gate is on the gate list |
| S7-B1 Linux headless | In (core `5acf03bb3a`): `serve` keeps the headless composition and its live sync running with no window; the golden scenarios run in the device-native job on Linux. The loopback proxy is not in `serve`: `systemprompt-proxy` declares no items until S6 |
| S7-B2 macOS shell | In (template `dd5c8bb9`, `a2387580`): application menu, stays open without a window, reopen, bundle plist rendered by the binary, hardened-runtime signing in the hosted job. **No menu-bar status item**: the pinned toolkit has no API for one (open decision O11 in `../risks-and-decisions.md`). Run on hosted runners only |
| S7-B3 Linux shell | In (template `1dee1fe6`): desktop entry and link-scheme registration that trusts only its own image and leaves other handlers and system entries alone; reviewed, findings fixed (`9ea7b386`) |
| Wave C | Not started (after S6), except S7-C3 below |
| S7-C3 Update slice | Written on core `s/chrome`, **not yet compiled or tested**: the `systemprompt-update` slice, the bridge moved onto it, and the gateway's harness feed (`gateway.harness_releases`, `GET /v1/harness/latest` and `/v1/harness/download/{platform}` with optional `channel`, release notes in the manifest) served by the bridge feed's code, plus the scripted instance's harness release for client tests. The harness's own use of the slice is the template's half |
| Stage gate | Not met |

Also in since wave A: a start the single instance refuses prints why, logs it and exits 1 (template `4e65e115`); the brand version is the shell workspace version, and the Windows installer script and the workflow read it from the manifest (template `a2387580`, `d10483bc`, `706d67f3`).

## Wave A — platform modules, four lanes, parallel

One lane per concern group; each owns its `platform` module in one crate.

| Lane | Concerns | Owner crate |
|---|---|---|
| **S7-A1** | Secret sealing and keyrings; owner-only files; base directories and the single data-root layout | `systemprompt-device` |
| **S7-A2** | Shell selection; output decoding; child-tree kill | `systemprompt-engine` |
| **S7-A3** | Single instance; scheduler entries; elevation; machine policy locations | `systemprompt-device`, `systemprompt-machine` |
| **S7-A4** | The confinement gate: target-system conditions only inside `platform` modules | Gate scripts |

After S6, the bridge's implementations are the base for A1 and A3; before S6, A1 and A3 implement macOS and Linux fresh and S6-E1 reconciles them.

**Wave gate (L1).** Offline check on Linux; the confinement gate.

## Wave B — headless Linux and shells, three lanes, parallel

| Lane | Repository | Work |
|---|---|---|
| **S7-B1 Linux headless** | core | `run` and `serve` on Linux; the golden scenarios join the Linux job |
| **S7-B2 macOS shell** | template | Menu-bar item, deep-link registration, application bundle |
| **S7-B3 Linux shell** | template | Required. Verify the pinned window toolkit on Wayland and X11 first. If it does not hold, the lane's work becomes raising or patching the toolkit pin, with every view re-checked on the screenshot tour on all three systems. Amended 2026-11-29: the toolkit is Rune; front-end F0 launches it on Linux, and every view is re-checked by the headless tour (front-end G7) rather than by hand, leaving input methods and the screen reader to a person |

**Wave gate (L1).** Offline check.

## Wave C — packaging and signing, three lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **S7-C1 Packaging** | template | `packaging/harness/{macos,linux}/**` | Disk image and installer package for macOS; static headless binary, portable image and distribution packages for Linux; all reading `package --describe` |
| **S7-C2 Release workflow** | template | The release workflow | Moved from core: bills of materials, provenance attestation, keyless signing, release publication, generated manifests for the package channels. The harness feed reads what this publishes: a GitHub release tagged `harness-vX.Y.Z` (or a channel's own prefix), one asset per platform named as `gateway.harness_releases.assets` names it, a `SHA256SUMS` asset covering them, and the release body, which the feed serves as the notes |
| **S7-C3 Update slice** | core, then template | `crates/infra/update` (`systemprompt-update`), `bin/bridge/src/update` | The bridge's updater as a slice: an `UpdateTarget` names the product (bridge or harness), version, platform, feed (`/v1/{bridge,harness}/latest` and `/download/{platform}`, optional channel) and staging directory; the caller supplies the client and a `FeedAuth`. Verified streaming download (size and SHA-256, cancel flag, progress callback), the staged record, and install strategies: swap the binary, replace the macOS bundle, unpack the Linux tarball, or run the Windows NSIS setup with `/S /UPDATE=1 /RELAUNCH=1` and quit. `UpdatePhase` carries every phase a UI shows; `ReleaseManifest.notes` feeds a What's New view. The fail-closed staging policy stays with each product, since its input (the bridge's last-sync sentinel) is product state. Feed and identity from the brand declaration. The gateway serves the harness feed from `gateway.harness_releases` (the bridge section's shape, `harness-v` tags, optional named channels), with the same credential as the manifest; see `../architecture/10-release-and-fleet-handover.md` section 1.5 |

## Stage gate (L2)

- Golden scenarios on Windows, macOS and Linux.
- Packaged artefacts for three systems from one push; each installs and reports its version.
- The screenshot tour from the packaged build on Windows, macOS and Linux.
- A sealed sign-in survives an application restart on each system (asserted by the tour: sign in, quit, relaunch, capture the signed-in state).
- Signing verified by the release workflow's own verification step.

## Exit criteria

1. Stage gate green.
2. No stub implementation remains; a missing platform implementation is a compile error.
3. No catalogue row deferred to this stage is `open`.
4. The manual walk has been done on real machines and its result recorded.

## Gaps handed over by the S2 triage

The triage of the engine ledger at the S2 close gave this stage 4 causes (35 ledger rows). Each is reference behaviour the harness lacks, not a defect; the rows stay in the ledger until the stage lands them.

| Gap | Where | Ledger rows | Owner |
|---|---|---|---|
| Dialect gaps: no Z shell reading, `repeat` loops, call operator dropped from saved prefixes, `& $x` yields no command (asked verbatim), escaped `$` still opens a substitution, variables in directory arguments not expanded, `cd` asked separately. | tools/shell/tokenize/dialects.rs, lexer.rs | 9 | S7-A2 |
| Shell selection never reads the login shell or the environment shell variable, has no disallowed-shell list, resolves bare names with `which`; Windows quoting and drive spellings differ. | tools/shell/select.rs `ShellSpec::detect`, `resolve`; platform/windows.rs | 11 | S7-A2 |
| Store: an existing database with looser modes is not tightened, storage-full is not its own failure, drafts database rows. | store/platform.rs `owner_only` (create only); store/schema.rs | 8 | S7-A1 |
| No retrying replace-on-busy file write for Windows. | none (no helper in engine) | 7 | S7-A2 |

## Decisions reserved to people

- Moving the bridge's existing signing identities and their secrets to the template's release workflow. Installs sign their own brand with their own identity.
- App icon artwork.
- Any release.
