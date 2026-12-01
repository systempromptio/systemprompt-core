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

## U1 to U11: the UX bar

The bar itself is [`../architecture/04-ux-bar.md`](../architecture/04-ux-bar.md). Each gate is built in wave 7 (lanes UX-K, UX-G, F3-A2) and carries a self-test: a deliberately broken fixture that must fail it. U12 is a person's (below).

| Gate | Checks | By | Self-test fixture lives in | Built by |
|---|---|---|---|---|
| **U1** continuous motion | Every transition in `../architecture/03-motion.md` section 2 animates on its token; overlays exit to completion; nothing animates on the first frame; no pop, jump, flicker or unsettled motion | `rune::motion_gate` in `cargo test` per component and per screen transition; `MotionTrace` scored by `extensions/ui/tools/motion-audit` | `ui-components` tests (a popped overlay); `motion-audit` fixtures | UX-K, UX-G |
| **U2** interruptible | Reversal at 25, 50, 75 percent: position within 1 pt between frames, velocity continuous, settles | Scripted reversal traces in `motion-audit` | `motion-audit` fixtures | UX-G |
| **U3** spatial continuity | The one connected flight (a session's title from its Home row to its tab and header, F-D26) carries a matched id on both ends, one flight in the trace; the one stagger is Home's lists on first show, 20 ms apart, at most 8 items; counters change in place | Tree in `crates/ui-tour`; trace in `motion-audit` | `ui-tour` and `motion-audit` fixtures | F3-A2, UX-G |
| **U4** instant response | Press feedback on the frame after input; commit p95 and max, cold start and mounts within `budgets.json`; 10,000-row transcript and 5,000-row sidebar keep anchoring and bounded mounts | Frame statistics per flow in `motion-audit`; `budgets.json` only tightens | `motion-audit` fixtures (a raised budget) | UX-G |
| **U5** every state designed | Each screen has its required rows (loading, empty, error, offline; streaming, partial, refused where they apply); reveal shows no layout delta | State-completeness ledger gate over `PORTED.tsv` and the tour | `ui-tour` fixtures (a screen with no loading state) | F3-A2, UX-G |
| **U6** keyboard first | Every intent has a binding or a palette entry; keyboard-only flows within their step budgets; focus visible, trapped in modals, restored; focus order is visual order | Intent-coverage gate over the intent enums; scripted flows and focus assertions in `ui-tour` | Gate fixtures (an unbound intent) | UX-G, F3-A2 |
| **U7** dense and calm | Rule kinds `min_size`, `row_height`, `rows_visible`, `not_truncated`, `no_overflow`, `one_primary`; 720 by 480 to 2560 wide | `crates/ui-tour` layout rules, ported from the web density check | `ui-tour` fixtures (a 60 pt row) | UX-G |
| **U8** depth and material | Elevation scale and notched-corner shape used by cards, dialogs, brand mark | G8 kit coverage test extended to elevation and shape; pictures reviewed | `ui-theme` tests | UX-K, F3-C0 |
| **U9** accessible | Role, label, state everywhere; AA contrast with no waiver; announcements; reduced-motion column passes the tour; hit targets | G7 over the reduced-motion column; G3; `min_size` rule | `ui-tour` fixtures | F3-A2, UX-G |
| **U10** two sizes | Every view renders regular and compact from one function; on phone, inset, back and TalkBack | Compact column in `ui-tour` (headless on Linux); instrumented checks on the emulator | `ui-tour` fixtures; Android host tests | F3-A2, F5 |
| **U11** words | No sentence as a title, no bare "Error", one strings module per group | Strings lint script in `scripts/` | The lint's own fixture | UX-G |

All join the `gates=(` array and `.github/workflows/ui.yml`. They run at L1 over the wave's groups and at L2 over everything.

## Where each runs

| Level | Runs |
|---|---|
| L0 (lane) | Nothing, except once F2 lands a headless render of the lane's own crate's states (`02-headless.md` section 5) |
| L1 (wave) | G1, G2, G4, G5 static, G6, G10; G7 over the states the wave changed |
| L2 (stage) | All ten G gates and U1 to U11; G7 over the full matrix; G3 and G8 in the test workspace |

## Pixels

Pixel comparison stays advisory until F0 measures variance (F-D7): a reference PNG is stored per state, and a difference is reported, not failed. The tolerance is a person's decision (`../risks-and-decisions.md`). The element tree is the hard gate throughout.

## What needs a person

U12 (the owner rubric, `../architecture/04-ux-bar.md` section 4) and four things no gate proves, each recorded as a dated line in the stage's exit criteria:

1. Visual quality, per wave (a person signs the wave's screenshots).
2. Motion feel.
3. Screen-reader passes (Narrator, VoiceOver, Orca, TalkBack).
4. Input methods per operating system, including CJK on Linux.
