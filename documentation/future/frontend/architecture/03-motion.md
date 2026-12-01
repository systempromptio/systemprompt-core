# 03. Motion

Status: specification, rewritten 2026-11-30 around Fluent. Token names and values are fixed in `themes/<brand>/theme.json`; this file names every transition once. The native bar ([`05-native-feel.md`](05-native-feel.md), N1 and section 4) is the rule this file implements: Fluent motion where section 4 lists it, a closed list of signature moments, and nothing else.

## 1. Rule

Every transition in the product names a motion token. A view never constructs a spring, a duration or a curve; it uses `.motion`, `.transition_motion` or `.animate_layout` with a token from `ui_theme::Motion`. CSS transitions name a `--sp-motion-*` variable. G5 enforces both.

The native token set is the WinUI one: `fast` (83 ms), `normal` (167 ms), `slow` (250 ms), `emphasis` (333 ms); the curves `decelerate` (entering) and `accelerate` (leaving); a critically damped `layout` spring; and `stagger_step` (20 ms, at most 8 items). `hover` and `press` are `fast` colour changes with no movement, scale or shadow.

## 2. The transitions

| Transition | Token | Notes |
|---|---|---|
| Hover, press, control state | `fast` | Colour only; press is a deeper tone |
| Flyout, menu, tooltip, popover enter | `normal`, `decelerate` | 8 pt rise plus fade |
| Flyout, menu, tooltip, popover exit | `fast`, `accelerate` | Fade; plays to completion; tree shows `exiting` |
| Dialog (model picker, permission request) | `slow` in, `fast` out | Fade plus scale from 0.98 |
| Tab open and close | `layout` | Width; following tabs slide in |
| Connected animation | `slow` | `El::matched` on the session id: Home row or first message to tab and header |
| Home list entrance | `normal` each, `stagger_step` | First show only, at most 8 |
| New message | `normal` | 4 pt rise plus fade, once |
| Disclosure | `layout` | Height |
| Signature moments | per `05-native-feel.md` 4.2 | Shimmer, aurora, arrival glow (`emphasis`), drop target |

Everything else is instant: reorders, transcript growth (streaming), counters and the first frame of a screen.

## 3. Springs on the web

Rune's `rune_motion::Spring::css_linear(self) -> (String, u32)` bakes the unit step response into a CSS `linear(...)` easing and its duration in milliseconds: it samples to a settling threshold of 0.002, at 60 samples a second, between 2 and 240 points, rounded to three decimals. Core's `spring_css_linear(duration, bounce)` reproduces this without a toolkit so `themegen` can write `--sp-motion-<name>-easing` and `--sp-motion-<name>-duration`. A `ui-theme` test compares the two to 1e-3.

## 4. Reduced motion, reduced transparency, CPU renderer

`Cx::system_reduced_motion()` (read at the pin) is the one source for motion: with it set, every transition lands at once and no loop runs. `Cx::system_reduced_transparency()` and the CPU renderer turn the signature moments and the materials off (an opaque ground instead). CSS wraps motion variables in `prefers-reduced-motion`.

A headless run sets reduced motion through the runtime's `set_system_reduced_motion`, called by the host from its own flag (`../testing/02-headless.md` section 6).

## 5. Motion audit

The audit runs each transition headlessly with `--frames`/`--trace` and fails on any motion outside section 6, on overshoot, and on a duration over its token. Feel is a person's: the owner's side-by-side sign-off in the stage file.

## 6. Transition table

The whole of the allowed motion is `05-native-feel.md` section 4 (4.1 Fluent motion, 4.2 signature moments); section 2 above maps each row to its token. Interruptibility (U2) applies to every row that moves: reversed at 25, 50 and 75 percent, the value stays continuous and settles. An overlay reopened mid-exit returns from where it is.
