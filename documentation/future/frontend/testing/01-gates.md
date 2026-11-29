# 01. Gates

Shell gates live in `scripts/` in the template and join the `gates=(` array in the justfile and `gates.yml`. Exemptions follow the existing `scripts/<name>-exemptions.txt` pattern: one entry per line with its reason, and a stale entry fails the gate, so a list only shrinks. F8 leaves each list empty or justified line by line.

| Gate | What runs | Fails when | Introduced |
|---|---|---|---|
| **G1** single source | `scripts/check-colour-literals.sh` | A hex, `rgb(`, `oklch(`, `hsl(` or colour constructor appears in `.rs`, `.kt`, `.swift` or `.css` outside `themes/` and generated files | F1a (web and iOS), widened in F1b, F2, F5 |
| **G2** generated in sync | `themegen --check` | A generated file differs from regeneration, or lacks its header | F1a |
| **G3** contrast | Core unit test over every `themes/*/theme.json`, and `validate` at declare time | Any `validate` violation, per theme and scheme, naming the pair | F1a |
| **G4** no raw metrics | `scripts/check-raw-metrics.sh` | A numeric literal in a layout or radius call under `crates/ui-*` | F2 |
| **G5** motion tokens | `scripts/check-motion-tokens.sh` plus the motion audit | `Spring::new`, a duration or a curve outside `ui-theme`; a CSS transition without a motion variable; overshoot or stall past threshold | F2 (static), F3-Z (audit thresholds) |
| **G6** toolkit closure | `scripts/check-toolkit-closure.sh` | `gpui` in any lockfile; `rune` outside `extensions/ui`; a Compose import; core's dependency tree gains a toolkit | F0 (rune placement, core), F3-Z (gpui), F5 (Compose) |
| **G7** headless tour | `ui-gallery` and `hosts/desktop` run with `--snap --tree` over state, scheme, brand and size class (contract: [`02-headless.md`](02-headless.md)) | An element-tree assertion fails (role, label, focus order, state); pixel difference above tolerance once F0 enables it | F2 (gallery), F3 (desktop states), F5 (compact) |
| **G8** token coverage | `ui-theme` test | A declared token is unused, or a `Kit` field still equals the `Kit::neutral` default | F1b |
| **G9** one digest | Test plus `--version` output | The digest in CSS, Android resources, binaries and the manifest is not one value | F1a (web), F1b (desktop), F5 (Android) |
| **G10** pin | `scripts/check-rune-pin.sh` plus cargo-deny with a git-source allowlist | Revs disagree across manifests, lockfile and `rune.lock-rev`; the patch list differs from upstream at that rev; a temporary patch entry is past its expiry | F0 |

## Where each runs

| Level | Runs |
|---|---|
| L0 (lane) | Nothing, except once F2 lands a headless render of the lane's own crate's states (`02-headless.md` section 5) |
| L1 (wave) | G1, G2, G4, G5 static, G6, G10; G7 over the states the wave changed |
| L2 (stage) | All ten; G7 over the full matrix; G3 and G8 in the test workspace |

## Pixels

Pixel comparison stays advisory until F0 measures variance (F-D7): a reference PNG is stored per state, and a difference is reported, not failed. The tolerance is a person's decision (`../risks-and-decisions.md`). The element tree is the hard gate throughout.

## What needs a person

Four things no gate proves, each recorded as a dated line in the stage's exit criteria:

1. Visual quality, per wave (a person signs the wave's screenshots).
2. Motion feel.
3. Screen-reader passes (Narrator, VoiceOver, Orca, TalkBack).
4. Input methods per operating system, including CJK on Linux.
