# 04. The UX bar

Status: specification. Fixed by the owner on 2026-11-29; numbers marked (m) are set by measurement in wave 7 and then frozen.

The native bar N1 to N13 ([`05-native-feel.md`](05-native-feel.md)) is checked first: a screen that fails one of them is not looked at against U1 to U12.

## 1. Where this sits

The experience standard ([`../../experience-standard.md`](../../experience-standard.md)) is the shared statement of the bar for every surface that draws a screen: rules E1 to E10 and criteria X1 to X19. U1 to U12 below are the front end's measurable gates for it on desktop, Android and the web admin console. The public site is out of scope for this bar (risks-and-decisions, F-D15).

| U | Enforces rules | Enforces criteria |
|---|---|---|
| U1 Still by default | E2 | X4, X5 |
| U2 Interruptible | E4 | X4 |
| U3 Stable layout | E3 | X5 |
| U4 Instant response | E6 (first-frame answer), E5 (virtual rows) | X2, X3, X9, X19 |
| U5 Every state designed | E1 | X1, X15 |
| U6 Keyboard first | E8 | X7 (Tab reach), X12 |
| U7 Dense and calm | E7 | X8 |
| U8 One quiet surface language | none directly | none |
| U9 Accessible by construction | E8, E9 | X6, X7 |
| U10 One product on two sizes | E7, E10 | X8, X17, X18 |
| U11 Honest and legible words | E1 (cause on error and denial) | X16 |
| U12 Signed by a person | all | X13, X14 |

Where a U number and an X number differ, both are listed in section 6 and the owner decides; neither file overrides the other silently.

## 2. The criteria

| # | Criterion | What the user feels | Rune capability used | Pass condition | Checked by |
|---|---|---|---|---|---|
| U1 | **Still by default** | The interface changes when you act, and nothing moves for its own sake | `transition_motion` on the tokens of `03-motion.md` section 6, presence (exits stay mounted) | State changes are instant except the motion in `03-motion.md` section 6 (N1); overlays fade out to completion; nothing animates on the first frame; no flight, stagger, rolling figure, page slide, scale on press or overshoot | `rune::motion_gate` in `cargo test` per component; the motion audit fails on any motion outside the table |
| U2 | **Interruptible** | Change your mind mid-animation and the UI follows your hand | Velocity-preserving retargeting in the animation store, revivable exits | Reverse every transition at 25, 50 and 75 percent: position continuous within 1 pt between frames, velocity continuous, settles | Scripted reversal traces in the motion audit |
| U3 | **Stable layout** | You always know where a thing is, because it stays there | Stable layout, `panel` and `disclosure` tokens, anchored popups | No spatial flights; continuity is carried by stable positions and the allowed motion: a row keeps its place when selected, a panel opens beside the content rather than over it, a popup is anchored to its opener; counters change in place with tabular figures | Tree rules: no matched id, no stagger, no roll in any state; row boxes do not move between a state and its successor except where a panel or disclosure opened |
| U4 | **Instant response** | The UI answers within a frame | Instant hover and press colour, `Tx::input_time`, `on_frame_presented`, `RUNE_COMMIT_BUDGET_MS`, `PaintKeep`, virtual rows | Hover and press feedback show on the frame after input; view commit p95 under 4 ms (m) and never over 8 ms (m) on the hosted Linux runner for every scripted flow; a 10,000-row transcript and a 5,000-row sidebar scroll with exact anchoring and bounded mounts; cold start to first content under 400 ms desktop (m), 800 ms phone (measured 575 to 789) | Frame statistics captured per flow by the audit tool; budgets in a tracked file that only tightens |
| U5 | **Every state designed** | No blank screens, no spinners where a shape is known, no dead ends | Skeleton component, presence crossfade, `dissolve` | Every screen has loading (skeleton with the final layout: zero layout shift on reveal), empty (with its primary action), error (cause and a retry), offline, and where they apply streaming, partial and refused-by-policy | State-completeness ledger gate: a screen without the required rows fails; reveal trace shows no layout delta |
| U6 | **Keyboard first** | Everything is reachable without a pointer, fast | `Chord` and `Keybind`, `focus_group` roving, `modal_trap`, `Combobox` and `PopupList` (fuzzy ranking, virtual rows) | A command palette lists every intent; every intent has a binding or a palette entry; each core flow completes by keyboard alone within a step budget (approve a tool: 1 key; new session: 1; switch model: 3; find a session: palette plus typing); focus is always visible, trapped in modals, restored to the opener on close; focus order is visual order; bindings are shown in tooltips, menus and the palette, never drawn inside a control (N3) | Intent-coverage gate over the intent enums; scripted keyboard-only flows; focus assertions in the tour |
| U7 | **Dense and calm** | A lot is visible, nothing shouts | Parley text (`truncate_middle` for paths, `max_lines`, tabular figures), sticky headers with `stuck_shadow`, `scroll_edge_fade`, type and space scales from the theme | Rows 28 to 32 pt on a desktop (N9), a two-line row taller; at 1280 by 800 a session list shows at least 14 rows, a settings list 12; no truncated primary text, no clipped header, no sideways scroll; one accent-filled element per view; type steps only from the scale; works from 720 by 480 to 2560 wide and resizes without a jump | New layout rule kinds (`min_size`, `row_height`, `rows_visible`, `not_truncated`, `no_overflow`, `one_primary`) in the shared tour crate, ported from the web density check |
| U8 | **One quiet surface language** | Nothing decorates; layers read by tone, not effect | Theme surface tokens, hairline dividers, `corners.surface` | One neutral ground, one raised surface, hairline dividers, one small radius (N5); the accent only on the one primary action and on focus; the notched corner on the brand mark only, pending the owner's F-D25, with `corners.surface` as the one token that flips it; no frosted backdrops | Kit coverage test (G8) over surfaces and radii; pictures reviewed |
| U9 | **Accessible by construction** | Works with a screen reader, large text, reduced motion and reduced transparency | AccessKit bridges, `live_region`, `Tx::announce`, `set_system_reduced_motion` | Role, label and state on every interactive element; AA contrast with no waiver on our surfaces; streaming, approvals and errors announced; under reduced motion nothing translates and fades last at most 150 ms, and every state still passes the tree tour; hit targets at least 44 pt on touch size classes, 48 dp on phone | Tree tour (G7) over a reduced-motion column; contrast gate (G3); `min_size` rule; a person's screen-reader pass per platform |
| U10 | **One product on two sizes** | The phone is the same app, not a cousin | A size-class value read once from layout size; `safe_area`, `keyboard_inset`, `on_edge_drag`, `Tx::haptic` | Every view renders at regular and compact from the same function; on phone: the platform's own navigation motion and back gesture, nothing custom over them, system Back honoured, haptics on decisions (selection, success, refusal), content clears bars, cutout and keyboard | Compact column in the tour (headless on Linux); instrumented checks on the emulator for inset, back and TalkBack |
| U11 | **Honest and legible words** | Every message says what happened and what to do | n/a | No raw error text; every refusal names its cause and the next step; titles are noun phrases; times are relative in lists, absolute in detail; one strings module per group | Strings lint (no sentence used as a title, no bare "Error"); review |
| U12 | **Signed by a person** | It looks and feels right to the owner | `--video`, `--strip`, the contact sheet | Per wave: contact sheet (light and dark, both brands, both sizes) and a short clip of each flow on the status page; owner scores each screen on a ten-line rubric (hierarchy, density, motion, states, words, craft and four more); nothing under 8 ships as final | Dated sign-off line per wave in the stage file |

## 3. The web console

The same bar, by browser means: stable layout between list and detail (U3); the skeleton that already exists actually shown, with no layout shift (U5); optimistic updates with undo in a toast (U4, U5); a command palette on Ctrl or Cmd K that covers navigation and actions, plus a shortcut sheet (U6); the density check on every template, at 1440, 1024, 768 and 390 (U7); axe in light and dark failing on moderate findings (U9); container queries and anchor positioning in place of scattered breakpoints; a lint that rejects any duration not from a motion token (U1).

## 4. The owner rubric (U12)

Per wave the owner scores every screen on ten lines, each 0 to 10, from the contact sheet (light and dark, both brands, both sizes) and the flow clips on the status page. Nothing under 8 on any line ships as final. The score and date go on the wave's sign-off line in the stage file.

| # | Line | The question |
|---|---|---|
| 1 | Hierarchy | Is the one thing that matters on this screen the first thing seen? |
| 2 | Density | Is a lot visible without anything shouting? |
| 3 | Motion | Is it still unless the allowed motion applies, and is that motion quiet? |
| 4 | States | Do loading, empty, error, offline and the rest look designed, not missing? |
| 5 | Words | Does every title, label and message say what happened and what to do? |
| 6 | Craft | Are alignment, spacing, shape and type exact to the tokens? |
| 7 | Continuity | Does everything stay where you left it, and is it clear where Back goes? |
| 8 | Responsiveness | Does every press answer at once, with nothing that stalls? |
| 9 | Accessibility | Does it hold up under a screen reader, large text and reduced motion? |
| 10 | Consistency | Does it look and behave like the rest of the product on both sizes and both brands? |

## 5. The budgets file

`extensions/ui/tools/motion-audit/budgets.json` in the template, tracked, written by lane UX-G in wave 7. One entry per scripted flow:

```json
{
  "schema": 1,
  "runner": "hosted-linux",
  "flows": {
    "frame.sidebar_to_header": {
      "commit_p95_ms": 4.0,
      "commit_max_ms": 8.0,
      "cold_start_ms": 400,
      "mounts": 120
    }
  }
}
```

| Field | Meaning |
|---|---|
| `commit_p95_ms` | View commit time, 95th percentile over the flow (U4) |
| `commit_max_ms` | Worst commit in the flow (U4) |
| `cold_start_ms` | Start to first content; desktop and phone flows carry their own figure (U4) |
| `mounts` | Mounted elements at the flow's peak; bounds virtual rows (U4) |

The values above are placeholders shaped like the targets. The (m) numbers are measured on the hosted runner in wave 7 and frozen there. After that a value only tightens: the gate fails a change that raises any number, and an entry is never removed while its flow exists.

## 6. Where this file and the experience standard disagree

Recorded for the owner, not resolved here.

| Topic | U bar | Experience standard |
|---|---|---|
| Frame budget | View commit p95 under 4 ms (m), never over 8 ms (m) | Frame p95 at or under the display interval (8.3 ms at 120 Hz, 16.6 ms at 60 Hz), no frame over two intervals (X2) |
| Cold start | 400 ms desktop (m), 800 ms phone | 800 ms on the reference machine for every surface (X19) |
| Flow counts | New session 1 key; switch model 3; approve 1 | Start a session 2 actions; switch mode 3; approve 1, 2 when it widens a policy (section 5) |
| Web accessibility | axe fails on moderate findings | axe AA with no serious finding (X7, section 7) |
| Touch targets | 44 pt touch size classes, 48 dp phone | 44 (E8) |
| Settling | Not set; thresholds from the audit | Every spring settles in under 500 ms (X4) |
| Web paint | Not set | INP at or under 200 ms, LCP at or under 2.5 s (section 7) |
