# F0. Foundations and pin

**Goal.** The plan set is written; Rune is pinned in its own template workspace; a hello window builds and launches on three desktops; headless output is measured; the three unknowns (input methods, screen readers, the preview pane) have answers.

**Entry.** None.

**Specification.** `../architecture/02-rune-integration.md` sections 1 and 2; `../testing/02-headless.md`.

## Wave A: documents and pin, two lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F0-A1 Plan set** | core | `documentation/future/frontend/**`; the amended files under `documentation/future/{harness,mobile}/**` the plan lists; `changelog.d/*.toml` (new) | This set and its amendments to the harness and mobile sets |
| **F0-A2 Workspace and pin** | template | `extensions/ui/{Cargo.toml,Cargo.lock,rune.lock-rev,rust-toolchain.toml}`; `ui.just`; `scripts/check-rune-pin.sh`; `scripts/check-toolkit-closure.sh` (rune placement only) | Create the workspace, excluded from the root; pin Rune; copy the `[patch.crates-io]` list at the pin; G10 and the rune half of G6, each with a self-test |

**Wave gate (L1).** G10 green; `extensions/ui` checks offline.

## Wave B: hello window, headless and spikes, four lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F0-B1 Hello window** | template | `extensions/ui/hosts/desktop/**`; the three-desktop job in the template's workflow (through the integrator) | A window with one text and one button, built and launched on Linux, Windows and macOS in CI |
| **F0-B2 Headless container and variance** | template | `extensions/ui/tools/headless/**`; the container definition | Pinned container with Mesa lavapipe (software Vulkan); `just ui-snap` on the hello window; 20 runs; a variance report; answers to `../testing/02-headless.md` section 7 questions 1 to 3 |
| **F0-B3 Input-method spike** | template | `extensions/ui/spikes/ime/**` | Text entry with an input method on each system, including CJK on Linux. Written result |
| **F0-B4 Screen reader and preview spike** | template | `extensions/ui/spikes/{a11y,preview}/**` | The tree read by Narrator, VoiceOver and Orca; the preview pane opened in the system browser. Written result |

**Wave gate (L1).** Offline check of `extensions/ui`; G10.

## Stage gate (L2)

- G10 green.
- The three-desktop job green.
- The variance report committed.

## Exit criteria

1. Stage gate green at one commit.
2. Each spike has a written result; a failed spike names the stage it blocks.
3. A person has recorded the pixel tolerance (F-O3), or recorded that pixels stay advisory.

## Results, 2026-11-29

- **Spikes.** The input-method, screen-reader and preview spikes (`extensions/ui/spikes/{ime,a11y,preview}`) compile and pass headlessly. None has been exercised with a real input method, a real screen reader or a real browser; those passes wait on a person with a machine linked to an agent session.
- **Phone hosts.** Rune at the pin has an Android host (Rust and Kotlin sides, keyboard, input method and TalkBack paths) and no iOS host: no text input and no VoiceOver bridge (template `docs/ui/phone-hosts.md`). F5 may open its spike; F7 stays gated.
- **Variance.** Zero over 20 runs in four cells (`docs/ui/headless-variance.md`); answers to the spike questions are in `../testing/02-headless.md` section 7.

## Debt removed

None; this stage adds the foundation.

## Decisions reserved to people

- Pixel tolerance.
- The preview pane (D40, F-D6): recommendation, open the preview in the system browser.
- Linking a machine to an agent session for a spike on a real system.
