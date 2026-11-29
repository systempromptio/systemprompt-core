# 03. Motion

Status: specification draft. Token names and values are fixed by F1a in `themes/<brand>/theme.json`; this file names every transition once.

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
