# 03. Motion

Status: specification. Token names and values are fixed in `themes/<brand>/theme.json`; this file names every transition once. The native bar ([`05-native-feel.md`](05-native-feel.md), N1 and section 4) is the rule this file implements: the interface is still by default, and only the motion in section 6 exists.

## 1. Rule

Every transition in the product names a motion token. A view never constructs a spring, a duration or a curve; it uses `.motion`, `.transition_motion` or `.animate_layout` with a token from `ui_theme::Motion`. CSS transitions name a `--sp-motion-*` variable. G5 enforces both.

The native token set is: `control`, `hover`, `press`, `overlay`, `overlay_in` (0.10 s), `overlay_out` (0.08 s), `panel` (0.15 s), `disclosure` (0.12 s), `reflow` (0.12 s), `pulse_period` and `toast_timeout`. `control`, `hover` and `press` are instant: the colour changes on the next frame, with no movement, scale or shadow.

The theme JSON also declares a `morph` spring. The web console's slower duration alias reads it; no native view reads it.

## 2. The transitions

| Transition | Token | Notes |
|---|---|---|
| Control state change (toggle, checkbox, select open) | `control` | Instant: the control's own part lands on the next frame |
| Hover | `hover` | Instant colour change |
| Press | `press` | Instant darker tone |
| Overlay enter and exit (dialog, menu, picker, popover, tooltip, toast) | `overlay_in`, `overlay_out` | Opacity only; exit plays to completion; tree shows `exiting` |
| Sidebar and details panel open and close | `panel` | Width change |
| Disclosure (expand and collapse) | `disclosure` | Height change |
| Activity pulse (running indicator) | `pulse_period` (loop) | One per view |
| Toast timeout | `toast_timeout` | Hover or focus pauses it |

Everything else is instant: list changes, reorders, transcript growth, page changes, counters and the first frame of a screen.

## 3. Springs on the web

Rune's `rune_motion::Spring::css_linear(self) -> (String, u32)` bakes the unit step response into a CSS `linear(...)` easing and its duration in milliseconds: it samples to a settling threshold of 0.002, at 60 samples a second, between 2 and 240 points, rounded to three decimals. Core's `spring_css_linear(duration, bounce)` reproduces this without a toolkit so `themegen` can write `--sp-motion-<name>-easing` and `--sp-motion-<name>-duration`. A `ui-theme` test compares the two to 1e-3.

## 4. Reduced motion

`Cx::system_reduced_motion()` (read at the pin) is the one source. With it set, panel and disclosure changes are instant, overlays appear and leave without a fade or keep a fade of at most 100 ms, and loops stop. CSS wraps motion variables in `prefers-reduced-motion`.

A headless run sets reduced motion through the runtime's `set_system_reduced_motion`, called by the host from its own flag (`../testing/02-headless.md` section 6).

## 5. Motion audit

The audit runs each transition headlessly with `--frames`/`--trace` and fails on any motion outside section 6, on overshoot, and on a duration over its token. Feel is a person's: the owner's side-by-side sign-off in the stage file.

## 6. Transition table for the UX bar

The whole of the allowed motion. Anything not in this table is instant.

| Where | Motion | Token | Limit | Reduced motion (U9) |
|---|---|---|---|---|
| Menu, popover, picker, tooltip, dialog, toast | Opacity fade in and out | `overlay_in`, `overlay_out` | 100 ms in, 80 ms out; no scale; translate at most 4 pt | Fade only, at most 100 ms, no translate |
| Sidebar and details panel open and close | Width change | `panel` | 150 ms, no bounce | Instant |
| Disclosure: a tool row, a folder, a diff fold | Height change | `disclosure` | 120 ms, no bounce | Instant |
| Streaming text | Appended as it arrives, the view pinned to the bottom | none | No per-token animation | Same |
| A running indicator | One small spinner or a slow pulse | `pulse_period` | One at a time per view | Static indicator |
| Phone: a pushed page, a sheet, the drawer | The platform's own navigation motion, driven by the finger | none | The system's durations; nothing custom on top | The system's |

Interruptibility (U2) applies to every row that moves: reversed at 25, 50 and 75 percent, the value stays continuous and settles. An overlay reopened mid-exit fades back in from where it is.

Nothing animates on the first frame of a screen.
