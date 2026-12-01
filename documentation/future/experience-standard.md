# Experience standard: what "elite" means on every surface, and how it is judged

> **Not current functionality.** Everything under `documentation/future/` describes
> work that is designed but not built. This file is a standard screens are held
> to as they are built. The score in section 8 says what is measured today.

This is one standard for the three programmes that draw a screen: the harness
([`harness/`](harness/README.md)), the front end ([`frontend/`](frontend/README.md))
and the phone apps ([`mobile/`](mobile/README.md)). It was written by the harness
integrator on 2026-11-29 at the owner's request (harness decision D54). The
front-end session owns `extensions/ui` and the F stages, and the mobile session
owns the phone apps; each implements the standard on its own paths. Where this
file amends a front-end gate, the front end's own document says so. A criterion
a programme declines goes to the owner as an open decision. It is not dropped.
Both sessions adopted it on 2026-11-29 with no criterion declined; the mobile
session's changes (approvals, the widening count, emulator figures, X15 to X19)
are in the text, and the front end's own gates U1 to U12 enforce it
(`frontend/architecture/04-ux-bar.md`, in preparation, maps one to the other).


> **Amended 2026-11-30.** The native bar in [`frontend/architecture/05-native-feel.md`](frontend/architecture/05-native-feel.md) is checked first on every surface, desktop and phone. Where a rule or criterion here asks for motion or decoration that file does not allow (E2, E3, X4, X5 in particular), that file holds.

## 1. Surfaces

| Surface | Screens | Toolkit today | Toolkit intended |
|---|---|---|---|
| Desktop shell | 14 screen groups | Rune (the GPUI shell was deleted on 2026-11-30, template `798bec04`) | Rune (front-end F3-N and F3) |
| Android | 16 screens | Compose | Rune (front-end F5) |
| iOS | 1 screen | SwiftUI | Gated (front-end F7) |
| Web admin | 12 pages | Server-rendered HTML, generated CSS tokens | The same |
| Public site | The published pages | Prerendered HTML | The same |

Rune at the pin (`7b4354bb`) already has springs, layout animation, drag and fling with
velocity, virtualised rows, haptics, live regions, an accessibility tree on four
platforms, a performance crate, and headless snapshot, trace and video. The
interface uses only the quiet subset the native bar allows
(`frontend/architecture/05-native-feel.md` section 4). On 2026-11-29 there is
no offline component, no size-class code, no reduced-motion run and no frame
budget. That is the distance this standard closes.

## 2. What the product has that makes more possible

Three properties, each of which the interface must make felt.

1. **One native renderer on every device, no web view.** The few transitions there are
   carry their velocity through an interruption, so nothing snaps or restarts,
   and everything else holds still. A 10,000-row transcript
   scrolls at the display's rate.
2. **The instance is the record of every session.** A session started on the
   desktop continues on the phone mid-stream with no reload. An approval
   answered on one device resolves on the other within one frame of the event
   arriving. Offline is a state with a queue the user can see. It is not an error.
3. **Governance is data.** Every denial names its rule. A sandbox widening shows
   the exact root it grants. Mode, isolation and cost are always visible.

## 3. Ten rules every screen meets

These are the definition of done for a screen.

| # | Rule | Rune capability it uses |
|---|---|---|
| E1 | Every state is designed: loading (a skeleton shaped like the content), empty (with the next action), partial, error (cause and retry), offline (queued work visible), streaming, denied (the rule named), stale | `Skeleton`, `EmptyState`, banners; new `Offline` and `Denied` components |
| E2 | Fluent motion (F-D26, which replaced "still by default" on 2026-11-30): a state change is instant unless `frontend/architecture/05-native-feel.md` section 4 lists it, on the WinUI tokens (83, 167, 250, 333 ms; decelerate in, accelerate out); one connected flight (a session's title from its Home row to its tab and header); one stagger (Home's lists on first show, 20 ms apart, at most 8 rows); the four signature moments; counters change in place; nothing overshoots | `.transition_motion`, `.animate_layout`, `exiting` |
| E3 | Continuity by stable layout: a thing stays where it was, a selected row keeps its place, a popup is anchored to its opener | Layout tokens, anchored popups |
| E4 | Every animation is interruptible and retargets with its velocity; none blocks input | `Spring`, `RetargetAudit`, `VelocityTracker` |
| E5 | Direct manipulation where a hand expects it: drag to reorder and resize, swipe to act on phones, fling with decay and snap | `on_drag`, `fling`, `Decay`, `snap`, the kit's `reorder` and `split` |
| E6 | Optimistic by default: the interface answers within one frame and reconciles with the server, rolling back visibly on a refusal. A decision the server can refuse and that has no undo (approve, deny) answers in one frame as in flight and is drawn resolved only on confirmation; a refusal returns it to pending with the reason. Nothing optimistic is shown that the server can refuse without an undo path | Client state machines in `systemprompt-harness` `client::screen` |
| E7 | Adaptive layout from one view function across compact, regular and wide; nothing is a stretched phone or a squeezed desktop | Size classes (to be built in `ui-views`) |
| E8 | Complete without a pointer and without sight: every action by keyboard, a stated focus order, live announcements for streaming and approvals, hit targets of 44 | The accessibility tree, `announce`, `live_region`, the focus ring token |
| E9 | Reduced motion is a designed variant (cross-fades and instant layout), not motion switched off | `system_reduced_motion` |
| E10 | Feedback in more than one sense where the platform allows: haptics on commit, deny and snap on phones | `haptic` |

## 4. Evaluation criteria

Each is a gate with a number. All are automated except X13 and X14. X15 to X19 were added on 2026-11-29 from the phone bar the owner approved for the mobile programme.

| # | Criterion | Threshold | How it is measured |
|---|---|---|---|
| X1 | State coverage | 100% of screens have a tour cell for every E1 state that applies, under every brand (the second brand, graphite, included); a missing state fails | The tree tour extended from components to screens, driven by a `screens.yaml` per surface |
| X2 | Frame time | p95 at or under the display interval (8.3 ms at 120 Hz, 16.6 ms at 60 Hz) and no frame over two intervals on the scripted flows, on the reference machines | `rune-perf` and `--trace` in a hosted job, and the evidence run on real hardware |
| X3 | Input to first visual response | At or under 50 ms p95 for press, type and drag start; under 100 ms to a streamed token appearing | `--script` with `MotionTrace` timestamps |
| X4 | Motion audit | No untokened duration or easing; no retarget discontinuity; every spring settles in under 500 ms; no overshoot unless the token declares bounce | `check-motion-tokens.sh` (exists) and `RetargetAudit` in the tour (front-end F3-Z1, to build) |
| X5 | Continuity | No motion outside the allowed table; no row moves between a state and its successor except where a panel or disclosure opened | A frame difference over `--frames`: no pair of frames differs by more than a threshold outside a declared transition |
| X6 | Reduced-motion matrix | Every tour cell renders with reduced motion and passes the same tree | The tour run with `set_system_reduced_motion` (the flag needs wiring, front-end F3-Z2) |
| X7 | Accessibility | Contrast 4.5 and 3.0 with **no waiver** (18 today, stale); 100% of actions reachable by Tab in the recorded order; every streaming and approval region is a live region; on the web, axe AA with no serious finding | Core `validate`, the tour's Tab stops and axe (all exist); the waivers removed |
| X8 | Adaptive | Every screen has compact, regular and wide cells; no horizontal scroll; no truncated primary action | Tour cells per size class |
| X9 | Long content | A 10,000-row transcript and 5,000-row lists hold X2; memory flat while scrolling | A `virtual_rows` scenario in the performance job |
| X10 | Optimism and recovery | Each mutating action has a test for the instant local effect (for approve and deny, the in-flight state, never the resolved one), the server's confirmation, and a visible rollback on refusal; the offline queue drains in order | Client state-machine tests in core |
| X11 | Cross-device handoff | A stream opened on a second client mid-turn shows the same content within 1 s with no gap and no duplicate | The S4-C2 scenario |
| X12 | Flow economy | Each of the six core flows (section 5) completes within its stated number of actions, and by keyboard alone | Scripted flows; the counts are fixed in section 5 |
| X13 | Human review (manual) | A named person signs off motion feel, screen-reader use and visual quality per surface on real hardware, with video | `--video` captures on a review page |
| X14 | Design review (independent) | Each screen group is reviewed by an independent read-only reviewer against E1 to E10 before it merges, as security lanes are | A review lane; the verdict is saved in the evidence folder |
| X15 | Stable geometry | A skeleton has the geometry of the content it stands for; content arriving moves nothing else by more than one spacing step | Tree comparison of the loading and loaded cells of each screen in the tour |
| X16 | Time and words | Relative time in lists, absolute time on detail and in the accessibility label; every error is a sentence saying what happened and what to do; captures use a fixed clock | Tour assertions on labels; a fixed clock in the headless run |
| X17 | Resilience | Process death restores the screen and the scroll position; rotation, split screen and window resize reflow without loss | Scripted kill and restore, and resize, in the tour or the device suite |
| X18 | Text input | The on-screen keyboard never covers the focused field or the primary action; IME composition works | Device suite with the keyboard shown; composition cases in the headless run |
| X19 | Start-up and size | First frame in under 800 ms from a cold start on the reference machine; the native size per ABI is reported with each build | A timed cold start in the performance job; the build's size report |

How these sit beside the front end's gates (`frontend/testing/01-gates.md`): X4
adds the audit half of G5; X1, X6 and X8 widen the matrix of G7 from components
to screens, reduced motion and size classes; X7 holds G3 to no waiver. X2, X3,
X5, X9, X10, X11 and X12 are new. The four things that file leaves to a person
are X13.

Where a surface can be run only on an emulator (the phones, on the development machine), X2, X3, X9 and X19 are reported as emulator figures: they are published but cannot pass or fail the hardware threshold, and the real-device figures fall under X13. E10 is proven by an assertion that the haptic call fires; whether it is felt is X13.

## 5. The six core flows

An action is one key chord, one click or one tap. Typing the prompt itself is
not counted. Each flow is also completed by keyboard alone in the same count.

| Flow | From | To | Actions at most |
|---|---|---|---|
| Start a session | The app focused, any screen | The first token streaming in the new session | 2 (open the composer, submit) |
| Approve | An approval pending, any screen, either device | The tool call running and the approval shown resolved | 1; 2 for an approval that widens a policy, which has a confirm step; 2 to deny with a reason. The answer is given where the composer was (F-D29) |
| Widen a sandbox | A denial inside a `Sandboxed` session | The session relaunched with the wider policy and the denied call retried | 2 (open the ask, which names the root, then grant) |
| Switch mode | A session open | The session running in the chosen mode, with the mode shown | 3 (open the mode badge, choose, confirm the relaunch) |
| Review a diff | A session that changed files | The first changed hunk focused; each hunk kept or reverted | 2 to reach it, then 1 for each hunk |
| Hand off to a phone | A session streaming on the desktop | The same session at its live edge on the phone | 0 on the desktop, 2 on the phone (open the app, open the session) |

## 6. Beyond the current state of the art

A screen group counts as going past what current software does only if it
ships at least one of these and its criterion passes. These five are the claims
the status page makes, each with its measured number.

| # | Claim | Criteria |
|---|---|---|
| a | A transcript that streams with the view pinned and never jumps, interrupted and resumed mid-reply | X4, X5 |
| b | Live continuation of a session on a second device, mid-stream | X11 |
| c | A governed action whose rule, scope and cost are visible before the user commits, with an optimistic effect and a visible rollback | X10 |
| d | 120 Hz held on a 10,000-row streaming transcript | X2, X9 |
| e | A streaming agent session operated in full by keyboard and screen reader | X7 |

## 7. The web surfaces

The admin console and the public site are not drawn by Rune. The same rules
hold with the web's own means: view transitions for list to detail; a skeleton
for every asynchronous region; a `prefers-reduced-motion` variant for every
transition; Interaction to Next Paint at or under 200 ms and Largest Contentful
Paint at or under 2.5 s, measured in Playwright; axe AA with no serious finding
(exists).

## 8. When a screen is done, and the score today

A screen is done only when its X1, X4, X6, X7 and X8 cells pass in the tour, its
flows pass X2, X3 and X5 in the performance job, its actions pass X10 in core's
tests, and X14 says merge. A surface is called elite on the status page only
when all nineteen rows are green with numbers and X13 is signed. Until then the
page shows the score as it is.

Score on 2026-11-29, every surface:

| # | State |
|---|---|
| X1 | Not measured. The tour covers 492 component cells and no screen |
| X2, X3, X9 | Not measured. No performance job exists |
| X4 | Static half only: `check-motion-tokens.sh` passes. No retarget audit |
| X5 | Not measured |
| X6 | Not measured. The reduced-motion flag is not wired into the tour |
| X7 | In part. The contrast gate passes with 18 waivers; axe passes on the admin pages; no live-region check |
| X8 | Not measured. No size-class cells |
| X10 | Begun. The optimistic action machines and the offline queue are in core's client (`client/optimistic`, 17 tests: every action kind for its instant effect, confirmation and rollback; approve, deny and widen never shown resolved before confirmation; the queue drains in order). No screen uses them yet |
| X11 | Not measured. The scenario is planned in S4-C2 |
| X12 | Not measured. The counts are fixed in section 5 as of this file |
| X13 | Not signed. No reviewer or hardware is named yet |
| X14 | One independent design review run by the front-end programme (2026-11-30) scored the desktop screen groups 5 to 7 of 10; none has passed |
| X15 to X19 | Not measured. On the Compose baseline the phone holds only what exists (the owner ruled no further Compose polish), so E2 to E5, E7, E9 and E10 score as failing there until the Rune port |

## 9. The measuring machinery, and who builds it

| Piece | What | Owner |
|---|---|---|
| X-A State coverage | A `screens.yaml` schema per surface listing each screen's applicable E1 states; the tour fails on a missing cell. The screen models in `crates/app/harness/src/client/screen/**` expose every state as data, so a view cannot leave one out | Core side: harness. `ui-gallery/src/tour.rs`: front end |
| X-B Performance job | Scripted flows producing p50, p95, worst frame and input latency per flow; a hosted job that fails on the X2, X3 and X9 budgets; the same script in the evidence run on real Windows and Mac hardware | Front end's path; built by them or by a lane they accept |
| X-C Optimistic state machines | Pending, confirmed and rolled back for approve, deny, steer, cancel, widen and mode switch; the offline queue. The tests are X10 | Harness (`systemprompt-harness` client) |
| X-D Motion audit and reduced-motion run | `RetargetAudit` in the tour, the reduced-motion flag wired, the frame-difference continuity check (F3-Z1 and F3-Z2, proposed before wave 7 so that every ported screen is born measured) | Front end |
| X-E Missing primitives | `Offline`, `Denied` (rule, scope, how to ask), `ModeBadge`, a size-class helper; gallery states for list-row loading, menu hover and focus, dialog exit, toast error, skeleton shapes | Front end |

The harness-owned screens (the mode selector, sandbox widening, isolation and
working copies, Remote sessions on the stream, schedules, memory) are held to
this standard from their first commit; see the S3 and S4 stage files.
