# 03. Motion

Status: specification draft. Token names and values are fixed by F1a in `themes/<brand>/theme.json`; this file names every transition once.

> **Amended 2026-11-30 (F-D23).** [`05-native-feel.md`](05-native-feel.md) comes first and overrides this file where they disagree: only the motion in its section 4 is allowed. The flights, staggers, rolls and slides in section 6 below are withdrawn; `morph`, `scenes` and `stagger` are unused.

## 1. Rule

Every transition in the product names a motion token. A view never constructs a spring, a duration or a curve; it uses `.motion`, `.transition_motion`, `.animate_layout`, `.matched`, `.hover_motion` or `.press_motion` with a token from `ui_theme::Motion`. CSS transitions name a `--sp-motion-*` variable. G5 enforces both.

## 2. The transitions

| Transition | Token | Notes |
|---|---|---|
| Control state change (toggle, checkbox, select open) | `control` | |
| Hover | `hover` | |
| Press | `press` | |
| Overlay enter and exit (dialog, menu, picker, tooltip) | `overlay` | Exit plays to completion; tree shows `exiting` |
| Disclosure (expand and collapse) | `disclosure` | |
| Transcript row growth | `reflow` | Layout animation; no row jumps |
| Streamed text reveal | `reflow` | |
| Dock appear and resolve (permission ask, question dock) | `overlay` | |
| Sidebar-to-session matched geometry | `morph` | `.matched` |
| List reorder | `reflow` | |
| Toast | `overlay` | |
| Activity pulse (running indicator) | `pulse` (loop) | Replaces `PULSE` 1600 ms in `shared/src/motion.rs`; the plan's 900 ms figure for a second pulse was not found in the template and is to be located in F2 |

Today's constants in `extensions/harness/shared/src/motion.rs` (`FAST` 120 ms, `NORMAL` 180 ms, `PULSE` 1600 ms, `SLIDE_DISTANCE` 6 px) are deleted in F2.

## 3. Springs on the web

Rune's `rune_motion::Spring::css_linear(self) -> (String, u32)` bakes the unit step response into a CSS `linear(...)` easing and its duration in milliseconds: it samples to a settling threshold of 0.002, at 60 samples a second, between 2 and 240 points, rounded to three decimals. Core's `spring_css_linear(duration, bounce)` reproduces this without a toolkit so `themegen` can write `--sp-motion-<name>-easing` and `--sp-motion-<name>-duration`. A `ui-theme` test compares the two to 1e-3.

## 4. Reduced motion

`Cx::system_reduced_motion()` (read at the pin) replaces `shared/src/motion.rs::reduced`. With it set, transitions become instant or a fade as Rune defines, and loops stop. CSS wraps motion variables in `prefers-reduced-motion`.

Whether a headless run can set reduced motion from the command line is an F0 question: the pin's tooling flags include none, and the runtime exposes `set_system_reduced_motion`, which a host can call from its own flag (`../testing/02-headless.md` section 6).

## 5. Motion audit

The audit runs each transition headlessly with `--frames`/`--trace` and checks overshoot and stall against thresholds set in F3-Z. Feel is a person's: a dated line per wave in the stage's exit criteria.

## 6. Transition table for the UX bar

Every transition named in U1 to U3 and in the "what makes it elite" column of waves 7 to 11 (`04-ux-bar.md`, `../stages/f3-desktop-screens.md`). Tokens are the springs and loops in `themes/systemprompt/theme.json` (`press`, `hover`, `control`, `overlay`, `disclosure`, `reflow`, `morph`, `pulse`). Where none fits, the token is owed by lane F3-C0, which also reconciles the web's overshooting easings with the native springs.

Interruptibility (U2) applies to every row: reversed at 25, 50 and 75 percent, position stays continuous within 1 pt between frames, velocity stays continuous, and the motion settles. The column says what reversal means for that row. Reduced motion (U9): nothing translates, fades last at most 150 ms, and every state still passes the tree tour.

| Transition | From | Token | Interruption (U2) | Reduced motion (U9) |
|---|---|---|---|---|
| Control state change (toggle, checkbox, select open) | U1 | `control` | Retargets from current position and velocity | Instant state, colour fade |
| Hover in and out | U1 | `hover` | Retargets from current position and velocity | Colour change kept, no movement |
| Press feedback (`press_scale`, `press_offset`) | U1, U4 | `press` | Retargets from current position and velocity; release reverses mid-press | No scale; colour only |
| Overlay enter and exit: dialog, menu, popover, tooltip, select | U1, wave 7 | `overlay` | Exit is revivable: reopening mid-exit reverses it | Fade at most 150 ms; exit still plays to completion |
| Frosted overlay backdrop | U8, wave 7 | `overlay` | Retargets from current position and velocity | Fade; reduced transparency swaps blur for a solid surface |
| Disclosure: diff fold, code wrap, list row, folder tree | U1, waves 7 and 11 | `disclosure` | Retargets from current position and velocity | Instant layout, content fades |
| Transcript row growth, tool row expands in place | U1, wave 8 | `reflow` | Retargets from current position and velocity | Instant layout |
| Streamed text reveal with bottom anchoring | U1, wave 8 | `reflow` | New tokens retarget the running spring; anchor never jumps | Instant append, no slide |
| List reorder | U1 | `reflow` | Retargets from current position and velocity | Instant layout |
| List entrance stagger (at most 30 ms per item, 200 ms total) | U3 | `reflow` per item; stagger step token owed, lane F3-C0 | A new list cancels pending enters | No stagger; one fade |
| Sidebar row to session header | U3, wave 7 | `morph` (`.matched`) | Reversible mid-flight back to the row | Crossfade at most 150 ms |
| Picker row to chip | U3, wave 9 | `morph` (`.matched`) | Reversible mid-flight | Crossfade at most 150 ms |
| Approval dock to transcript row | U3, waves 8 and 9 | `morph` (`.matched`) | A refusal reverses the flight to the dock | Crossfade at most 150 ms |
| Dock rise and resolve (permission ask, question dock) | U1, wave 9 | `overlay` | Revivable exit | Fade at most 150 ms, no translate |
| Phone list to detail, edge-swipe back with return flight | U3, U10 | `morph` (`.matched`); drag follows the finger | Gesture scrubs the flight; release springs either way with finger velocity | Crossfade at most 150 ms; back still works |
| Counters roll: tokens, cost, unread, sync progress | U3, waves 8 and 11 | `control` | New value retargets the roll | Value replaced, no roll |
| Composer attachment enters | U1, wave 8 | `reflow` | Retargets from current position and velocity | Fade at most 150 ms, no translate |
| Toast enter, exit and undo queue | U1, wave 7 | `overlay` | Hover or focus pauses the timeout; undo revives | Fade at most 150 ms |
| Skeleton to content reveal (`dissolve`) | U5 | `reflow` for the crossfade; no layout delta allowed | Content arriving mid-fade completes from where it is | Crossfade at most 150 ms |
| Settings page push and slide with shared headers | U3, wave 10 | `morph` for the shared header; page slide token owed, lane F3-C0 | Back mid-slide reverses | Fade at most 150 ms, no translate |
| Sign-in flow with matched brand mark | U3, wave 10 | `morph` (`.matched`) | Reversible mid-flight | Crossfade at most 150 ms |
| Sync state live line | wave 10 | `control` | Retargets from current position and velocity | Text replaced |
| Document preview as a matched zoom | U3, wave 11 | `morph` (`.matched`) | Reversible mid-flight | Crossfade at most 150 ms |
| Memory proposal accept and reject | wave 11 | `reflow` for removal; `press` for the action | Retargets from current position and velocity | Fade at most 150 ms, no translate |
| Split pane resize | wave 7 | Follows the pointer; release settles on `reflow` | Drag retargets | Instant settle |
| Live colour switch on theme change | wave 16 | `control` (OKLab colour spring) | Retargets from current position and velocity | Instant swap |
| Activity pulse (running indicator) | U1 | `pulse` (loop) | Stops when the run ends, finishing its cycle on `control` | Loop stops; static indicator |

Nothing animates on the first frame of a screen (U1).
