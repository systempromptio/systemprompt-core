# The phone experience: design, bar and plan to completion

> **Not current functionality.** Everything under `documentation/future/` describes
> work that is designed but not built. Section 7 says what exists today.

Written by the mobile session on 2026-11-29 at the owner's request. It says, for
the Android app drawn by Rune (front-end F5, [`../frontend/stages/f5-android.md`](../frontend/stages/f5-android.md)):
what each screen does with its states, transitions, gestures and layout; why that
is past what current phone software does; how each claim is judged; and the plan
that finishes it. The shared bar is [`../experience-standard.md`](../experience-standard.md)
(rules E1 to E10, criteria X1 to X19). This file applies it to the phone and does
not restate it.

## 1. What the phone has that other phone apps do not

| Property | What it lets the interface do | Ordinary practice |
|---|---|---|
| One view function per screen draws desktop and phone from a size class (E7) | The phone cannot drift from the desktop in behaviour or look; a fix lands on both | Two hand-built apps that agree by convention |
| The client state machines in the shared Rust library own order, paging, stale, retry and admission | Every state the phone shows is a state the server contract defines; `shared/screens.yaml` enumerates them and the parity gate fails on a missing or an extra one | A happy path is screenshotted; error states are found by users |
| Rune draws on the GPU with springs that carry velocity | A gesture and its animation are one object: the finger scrubs the transition, release retargets it, an interruption never restarts it | Fixed-duration transitions that finish before input is read again |
| The instance is the record of every session | A session streaming on the desktop is at its live edge on the phone within a second; an approval answered on one device resolves on the other as the event arrives | Reload to see what another device did |
| Governance is data | A held action shows its rule, scope and cost before the person commits; a denial names its rule | A generic "permission denied" |
| The whole matrix renders headlessly (state, scheme, brand, size class, motion) with a fixed clock | Every cell is a compared element tree, not a picture someone looked at once | Manual review of a few screenshots |

## 2. The shell

| Part | Design | Rune capability | Rule |
|---|---|---|---|
| Navigation | **No bottom bar (owner ruling F-D18, 2026-11-29 22:35).** The desktop at Compact and the phone share one layout (on Regular and Wide the desktop has tabs, F-D26): a session sidebar, a conversation-first main column, a composer docked at the bottom. On the phone the sidebar is an off-canvas drawer of about 85 percent of the width, the only navigation surface: New session, search, sessions grouped by day, and at its foot Approvals or Inbox with a rolling unread count, Drive, Brain, Settings and the account line with the live sync state. It opens from the toggle or a finger-tracked drag from the left edge; a scrim fades in with progress and the page beneath shifts and dims; release retargets with the finger's velocity; Back or a tap on the scrim closes it; focus is trapped while open and returns to the toggle. Choosing a session closes the drawer while the row's title flies to the header | The kit's `Drawer` driven by one spring value (front-end lane UX-K2), `on_edge_drag`, `.matched` | E2 to E5, E7, E8 |
| Back | **As built at the Rune pin (proven by lane F5-A0, 2026-11-30):** on a pushed page (a request, a document, the inspector) a drag from the edge moves the page under the finger; a release past the distance threshold, or a fling, closes it and the page's matched element flies home to the row it came from; a shorter release settles back with no jump. The system back key plays the same flight. At the root the same left-edge drag opens the drawer, so one gesture always means "toward where I came from". **Not possible at the pin, requested upstream:** scrubbing the matched flight itself from the drag, giving the release the finger's measured velocity, and the system's predictive back preview (the host receives only "back happened") | `on_edge_drag`, the kit's `Drawer` offset spring, `.matched` on release | E3, E5; E4 in part |
| Insets | Content draws under the status bar and gesture area and pads from the safe area; the composer is a floating notched surface that rides the on-screen keyboard with the `reflow` spring so the focused field and the primary action are never covered | `safe_area`, `keyboard_inset`, `.animate_layout` | X18 |
| Connection strip | One strip under the title for every screen: Reconnecting, Offline with the count of queued actions, Stale with when and why. It opens and closes by disclosure and is a live region. Offline is a state with a visible queue, not an error | The `Offline` component (front-end X-E), `live_region`, the `disclosure` spring | E1, E8 |
| Counts | The unread and waiting counts at the drawer's foot roll to their new value and are announced once; the toggle carries a dot when the drawer is closed and something waits | `announce`, the `control` spring | E8 |
| Haptics | Commit, deny, snap at a swipe threshold, and arrival at a refresh threshold | `Tx::haptic` | E10 |
| Reduced motion | Every flight becomes a cross-fade and every layout change is instant; loops stop. It is a designed variant with its own tour cells | `system_reduced_motion` | E9 |
| Size | Compact is the phone. The same functions draw regular on a tablet or an unfolded device with no phone-specific code | Size classes in `ui-views` (front-end F3-A1) | E7 |

## 3. The screens

States are those of `extensions/mobile/shared/screens.yaml` in the template. Every
list has loading (a skeleton with the row geometry of the content, X15), empty
(with the next action), content, error (cause and retry), stale (when and why)
and offline. Lists show relative time; detail shows absolute time, and the
accessibility label carries the absolute time in both (X16).

### 3.1 Approvals (first to be ported)

| Moment | Design | Capability |
|---|---|---|
| Queue | Reached from the drawer's foot, where its count is always visible, and from a held call in any session, where it takes the composer's place (F-D29). Rows of held calls, most urgent first; a new approval enters with the `reflow` spring and is announced | `.animate_layout`, `live_region` |
| Open | The tapped row becomes the request card: its title, agent and tool travel to their places in the card while the rest fades in beneath | `.matched`, `morph` |
| Before the decision | The card shows the exact call, its arguments (secrets redacted), the rule that held it, the scope a grant would give and the cost so far. One filled primary (Allow); Deny uses the danger tone | E1 "denied (the rule named)", X7 |
| Decide | The press answers in one frame with the press spring and a haptic. The button shows in flight and the other action is disabled. The card is drawn resolved only when the server confirms; then it flies back into its row, the row leaves, and the list closes the gap | `press`, `Tx::haptic`, `exiting`, `.animate_layout` |
| Refused | A refusal by policy, a decision made elsewhere, a timeout or a dropped connection returns the card to pending with the reason in a sentence and an error haptic. Nothing was shown as done that was not | E6 as amended |
| Widening | Allow on a call that widens a sandbox opens a sheet that names the exact root it grants; a second press confirms (two actions, X12) | `overlay` spring |
| Swipe | A row swiped past the threshold snaps, clicks and shows Allow or Deny under the finger; releasing commits an ordinary approval and opens the sheet for a widening one | `on_drag`, `snap`, `fling` |
| From a push | The app opens on the request with a skeleton of the card's final geometry; content arrival moves nothing | X15, X19 |
| Decided elsewhere | The card resolves as the event arrives, with who decided and when | Session stream |

### 3.2 Runs

Placement in the shared frame, **decided by the mobile and front-end sessions on
2026-11-29 and open to the owner's reversal**: a run is a session. Runs appear in
the drawer's session list with a mode chip and a filter; `runs.events` is the main
column; `runs.outputs` is the inspector (a pushed page on the phone); `runs.start`
is New session with a choice of mode; Schedules is a destination at the drawer's
foot. The foot is data: one row per admitted destination in a fixed order
(Approvals, Inbox, Schedules, Drive, Brain, Settings), each with an optional
rolling count. `approvals.request` is one view in three placements: a pushed page
on the phone, the inspector at larger sizes, and in the composer's place in a session (F-D29, 2026-12-01; pending the mobile session's change). The state
ids in `shared/screens.yaml` do not change.

| Moment | Design | Capability |
|---|---|---|
| List | Virtualised rows; filter pills reorder and resize the list by layout animation, never by a reload | `virtual_rows`, `.animate_layout` |
| Open | The row becomes the run header; the event log grows from under it | `.matched` |
| Streaming | New events arrive with the `reflow` spring. The log stays pinned only when the person is at the live edge; otherwise a "New below" pill counts what arrived and returns them there | `.animate_layout`, `live_region` |
| Held | An event that waits for approval takes the steer composer's place; the log shows a quiet waiting marker on the event and then the record; deciding follows 3.1 without leaving the run (F-D29, pending the mobile session's change) | Shared approvals view |
| Steer and cancel | The steer composer rides the keyboard; cancel asks once in a sheet and shows in flight until the server confirms | `keyboard_inset`, `overlay` |
| Reconnecting | The connection strip; the log keeps its place and fills the gap in order when the stream returns | Stream state machine |
| Start | A sheet with the agent, the mode and why Remote is unavailable when it is; the new run's row is the sheet's primary button travelling into the list | `.matched` |
| Schedules, outputs | Cadence in words; a refused change stays on its card with the reason | E1 |

### 3.3 Chat

| Moment | Design | Capability |
|---|---|---|
| Transcript | One ordered, virtualised transcript that holds its frame time at 10,000 rows | `virtual_rows`, X9 |
| Send | The message leaves the composer and lands in the transcript as the same element; a failed send returns it to the composer with the draft intact | `.matched`, E6 |
| Streaming | Tokens append without moving any row above; pinned at the live edge, "New below" otherwise; Stop replaces Send in place | `.animate_layout`, `control` |
| Held call | The held call takes the composer's place with its rule; the transcript shows a quiet waiting marker on the tool row and then the record; Allow resumes the reply (ask, held, approve, resume: one flow, no navigation). Decided by F-D29, 2026-12-01; pending the mobile session's change | Shared approvals view |
| Attachments, dictation | Upload progress on the chip; a refused upload says why; dictated text arrives as composition | IME bridge |
| History | The sessions in the drawer, grouped by day and searchable, are the history; a row's title flies to the header as the drawer closes | `.matched`, `Drawer` |
| Handoff | A session streaming on the desktop opens on the phone at its live edge within one second with no gap and no duplicate | X11 |

### 3.4 Sign-in and home

Sign-in is one continuous surface: the instance address, the options, pairing by
camera or typed code, key trust and first sync are steps of one card whose
content changes by choreography, not five pushed screens; every refusal is drawn
on the step that caused it. Home is the empty conversation: a greeting, the
composer centred in the page and a few suggestion chips built from the admitted
features; on the first send the composer travels to its docked position as one
matched flight (`Choreography`, `Stagger`, `.matched`). There is no dashboard of
cards to go through first.

### 3.5 Inbox, documents, preferences

Inbox: swipe to mark read is optimistic with an undo (it has an undo path, so E6
allows it); opening a notification flies to the run, approval or document it
names. Documents: the row becomes the document; a comment that is refused keeps
its draft; folders open in place. Preferences: changing scheme or brand
re-themes the running app in one animated pass (runtime themes, front-end F6),
and the reduced-motion preference previews itself.

## 4. The flows judged end to end

| Flow | Actions at most | What is recorded |
|---|---|---|
| First run to signed in (pairing code) | The steps the ceremony needs, no dead end | Frame strip, tree per step |
| A push to the approval to a decision and back | 1 after the push opens the app; 2 for a widening | Frame strip, haptic assertion, live announcement |
| Start a run, watch it stream, steer it, cancel it | 2 to the first event | Row positions frame to frame while streaming |
| Ask in chat, a call is held, approve inline, the reply resumes | 1 to approve | Same, plus no navigation event |
| Open a document and comment | 2 to the composer | Draft kept on refusal |
| Lose the network mid-stream and recover | 0 | Strip shown, queue count, order kept, no tap needed |
| Hand off from the desktop | 2 on the phone | Time to live edge, no gap, no duplicate (X11) |

## 5. How it is judged on the phone

A screen is done when its rows pass with evidence linked on the review page. No
row is marked passed without it.

| Criterion | Phone threshold | Proven on this machine by |
|---|---|---|
| X1 state coverage | Every state in `screens.yaml`, light and dark, both brands, compact; none extra | Parity gate source and manifest modes; the compact column of the headless tree tour |
| X4 motion audit | Every transition names one of the seven tokens; no linear tween; settles under 500 ms; no retarget discontinuity | Gate G5; `RetargetAudit` in the tour |
| X5 continuity | Every list-to-detail and overlay is matched or tokened; no hard cut in the flows of section 4; a back drag released mid-flight returns without a jump | Frame difference over `--frames`; an interruption script per transition |
| X6 reduced motion | Every cell passes the same tree with reduced motion | The tour with `set_system_reduced_motion` |
| X7, E8 accessibility | Contrast with no phone waiver; every element has role, state and action in a sensible order from the first frame; streaming and approvals are live regions; targets 44 | Tree dump per state on the host and from the device; contrast gate |
| X10, E6 honesty | Each action has the in-flight, confirmed and refused cells; approve and deny are never drawn resolved early | State-machine tests in core; flow tests |
| X11 handoff | Within 1 s, no gap, no duplicate | The second-client scenario on the scripted instance (harness S4-C2) |
| X12 economy | The counts of section 4 | Scripted flows |
| X15 geometry | Skeleton bounds equal content bounds; arrival moves nothing more than one spacing step | Tree comparison of the loading and loaded cells |
| X16 time and words | Relative in lists, absolute on detail and in the label | Label assertions under the fixed clock |
| X17 resilience | Process death restores screen and scroll; rotation and split screen reflow | Device suite |
| X18 text input | Field and primary never covered; composition works | Device suite with the keyboard shown, captured |
| E10 haptics | The call fires on commit, deny and snap | Assertion on the host |
| X2, X3, X9, X19 performance | Reported as emulator figures: frame p95, input to response, 10,000 rows, cold start under 800 ms, size per ABI | Host timing. **They cannot pass the hardware threshold here** |
| X13 | The owner's look at each batch; TalkBack by ear and feel on a real phone | A person |
| X14 | An independent read-only review of each screen group against E1 to E10 before it merges | A review lane; verdict in the evidence folder |

What counts as past the state of the art, each claimed only with its number
(experience standard section 6): (a) a shared-element morph that survives an
interruption mid-flight (by tap or key; a finger-scrubbed flight is not possible
at the Rune pin and is not claimed); (b) live continuation of a session on
the phone mid-stream; (c) a governed action whose rule, scope and cost are
visible before the commit, honest about being in flight; (d) a 10,000-row
streaming transcript at the display rate (an emulator figure here); (e) a
streaming session operated in full by screen reader. To these the phone adds
(f): every state of every screen exists as a compared tree in every scheme,
brand and motion setting, so "complete" is a number and not an impression.

Not claimed: anything on iOS; feel, frame times and haptics on real hardware;
real push delivery.

## 6. Plan to completion

At most three lanes of the mobile session at once. Each phase ends at a gate and,
from P3 on, at the owner's look at a review batch.

| Phase | Work | Needs from others | Exit |
|---|---|---|---|
| P0 Close the Compose baseline | Merge template `future`, gate the combined tree once, capture the tour, push. Inbox, documents and preferences finished to compiling and passing their flow tests, merged, gated, pushed. One core lane closes the client surface gaps (`risks-and-decisions.md` D10 to D13), handed to the harness session, re-pinned with the app | Harness pushes core | Hosted Gates, Mobile, Harness, Flavours, UI green; the baseline is the proof harness for every later phase |
| P1 F5-A0, the spike caveats | Accessibility tree populated at launch; the keyboard shown and avoiding the field in a capture; a debug build that runs on the emulator (GLES if Vulkan cannot); whether the system's predictive back preview exists at the pin | Front end lends `extensions/ui/hosts/android` | All three closed with evidence, **or F5 stops and the owner is asked, with Compose as the fallback** |
| P2 Phone shell and the measuring machinery | The route stack, system Back, insets and bindings of section 2 in `ui-views/src/phone` (since 2026-11-30 evening the iOS phone draws `crates/ui-phone`, and F-D27 makes it the one shell; section 8) (navigation itself is the shared frame's drawer); bindings from `systemprompt-mobile` state to the view models; the compact column of the tour feeding tree dumps into the parity gate; fixed clock, reduced motion, frame strips, traces and a device tree dump wired; the Kotlin host cut to activity, Keystore, camera, push, pickers, dictation | Front end: size class (F3-A1), the drawer (UX-K2) and the shared frame at compact (F3-A1B), tour crate (F3-A2), `Offline` and `Denied` (X-E), the host (F5-A2) | An empty shell passes X1, X4, X6, X7, X17, X18 and reports X19 |
| P3 Approvals and runs (wave 14) | Section 3.1 and 3.2. The Compose phone scripts and flow assertions are reused unchanged. Compact review is a blocking send-back. The Compose module is deleted in the commit its replacement passes; G6 goes on for that module | Front end: the views at both sizes. Harness: optimistic machines and the offline queue (X-C) | Every row of section 5 that applies, X14 says merge, review batch looked at |
| P4 Chat, then sign-in and home (wave 15) | Section 3.3 and 3.4; the handoff flow | Harness: the second-client scenario (S4-C2) | The same, plus X9 and X11 reported |
| P5 Inbox, documents, preferences; removal | Section 3.5; the Compose design module and the last feature modules deleted; G6 on for all Kotlin | Front end: runtime themes (F6) for the live re-theme | No Compose import remains; the phone tour is retaken from Rune |
| P6 Distribution (M4) | Signing from an untracked throwaway keystore; a release build job as a dry run; the update prompt from the instance's minimum version; the managed configuration schema | | The release APK installed on a wiped emulator from the instance's download address, then signed in |
| P7 Proof (M5) | The 28 scenarios as data through `systemprompt-mobile` with no unscripted request; one device suite per feature; the 23-state tour including the second brand; the evidence runbook; the final review page with every state, both schemes, both brands, the flows as strips, the score and both commit ids | | Section 5 green or reported as an emulator figure; the owner's sign-off |

Limits found at the Rune pin (lane F5-A0, with file and line in the template's
`docs/ui/android-spike.md`): a drag cannot drive a matched flight's progress and a
release cannot carry the finger's velocity; predictive back progress does not
reach Rust; Rune does not read the reduced-motion setting on Android (the host
applies it); GLES cannot be used because Rune asks for compute limits. Each is a
request to upstream Rune, and section 2 is written to what the pin can do.
Risks carried: the on-screen keyboard has not been seen in a capture over the
Rune surface (the owner's condition (b), open); a matched transition was seen
stalled until the next input on the emulator (cause not yet known); the shared
views do not build for Android until the screen models move to a crate without
the engine (front-end lane F3-C2); the two-layer warm shadow is drawn only by
Rune; every performance figure is an emulator's.

## 7. State on 2026-11-30 08:00, when the owner stopped the work

Work stopped on the owner's instruction with everything validated put on `future`. No lane is open.

| Item | State |
|---|---|
| Compose baseline, all seven features | **On template `future`** since `fe72a146`, at core pin `ddb65cb0bf`. Gated on one tree: 114 JVM tests; default device suite 49; flow suites approvals 12, runs 5, chat 11, inbox 10, documents 6, preferences 4; galleries 13; the tour's 335 captures (169 light, 166 dark) pass the parity gate in manifest mode with two exemptions left, both unreachable states (the second brand, the restore at launch); `preflight-static` with all 50 source gates |
| The app on core `e6f8b2f83b` (re-pin of root, tests and mobile; the app follows lane M-GAP1's surface) | Three commits on the template's `integrator/mobile`, head `2027ae4d`. Every device suite passed on the emulator at `eaa6be77` (default, six flow suites, galleries), with bindings drift and parity source mode. Not yet run when work stopped: the lint rerun after a one-line fix, a build of the root workspace at the new pin, `preflight-static`, and the documents tour part with its manifest check (one drawing changed: "Show more documents" is now a button). It goes to `future` only if the three non-device checks pass; the line below this table says which happened |
| What the app took from M-GAP1 | `releaseOpened()`; a resolve that returns its outcome and is cleared; the action fault that names its marks; a refused push token as a state; the next page of documents; people's names. Not taken, left for Rune: folders, the document body, resolving comments, a history filter, in-flight marks |
| Client surface gaps D10 to D13 | **Closed on core `future`** at `e6f8b2f83b` (lane M-GAP1). Left with the harness session: an agent filter on the session list |
| P1, the owner's condition (lane F5-A0, on template `future`) | (a) accessibility tree at launch: **closed**. (c) a debug build on the emulator: **closed**. (b) keyboard: the layout and the window order are proven; the pixels cannot be captured, because this emulator's keyboard draws nothing in any app under five graphics modes. **Open for the owner: accept that proof, or wait for a real phone.** Asked on 2026-11-30 06:30; not yet answered |
| Rune at phone size | Drawn headless by the front-end session in both brands: the frame, the drawer, the conversation, the approval card in eight states, offline, policy. Two rounds of compact review by the mobile session: twelve blocking findings, seven answered in pictures, five taken with a test each and not yet looked at again. **No screen is drawn on the phone** |
| P2, the phone shell | **Not started. Blocked:** the shared views do not build for Android until the screen models are in a crate without the engine (front-end core lane F3-C2, being pushed by the harness session) and the views switch to it |
| P3 to P7 | Not started |
| Hosted runs | Template `future` `f1f18084`: Mobile green; Gates and Harness red (the shell's pin and the front end's console work, neither in mobile paths); UI and Flavours running. Core: the harness session's to report |
| Score against section 5 | The Compose baseline passes X1 in source and manifest modes for one brand, and none of X4, X5, X6, X15, X16; by the owner's ruling it gets no polish. Nothing is scored for Rune on the phone, because nothing is drawn there |

**Outcome for the re-pin:** not on `future`. `just mobile-android-check` failed again on the rerun; the root build and `preflight-static` were stopped. The three commits are pushed as the template branch `lane/mobile-repin-e6f8` (`2027ae4d`). Template `future` stays at core pin `ddb65cb0bf` for root, tests and mobile.

**Native feel first, 2026-11-30 10:30 UTC.** The owner's finding on the desktop applies to the phone: section 7 of [`../frontend/architecture/05-native-feel.md`](../frontend/architecture/05-native-feel.md) binds every phone screen. The matched flights, drag-driven transitions and custom motion in sections 2 to 4 above are withdrawn in favour of the system's navigation motion; there is one mobile app and it is the Rune one (N13): Compose gets no work and each module is deleted in the commit its replacement lands; P2 to P5 run now, in parallel with the desktop stage, as lanes M-1 and M-5 to M-8 of the template's `mobile.md`.

**Update, 2026-11-30 09:00 UTC (integration).** The re-pin is on template `future` (`6e9c8e6a`): the Android check failed on two over-long lines and three ktlint layout findings, now fixed, and `just mobile-android-check`, `preflight-static` and the root build pass at core `e6f8b2f83b`. The device suites and the documents tour part were not rerun on the merged head. The owner closed condition (b) on the layout proof. Core `future` carries F3-C2. What follows is superseded by the [master plan](../README.md).

What the next session did not do first: make `just mobile-android-check` pass on `lane/mobile-repin-e6f8`, run the root build, `preflight-static` and the documents tour part, then merge it; read the owner's answer on (b); when the views build for Android, open P2 from section 6; before that, take a third look at the compact pictures in the front-end session's evidence folder.

**Update, 2026-11-30 10:40 UTC (mobile session).** Two rows of the table above are out of date. The rest of lane M-GAP1's client surface (folders, the document body, resolving comments, a history filter, in-flight marks) was already in core when lane M-4 went to add it, so nothing is "left for Rune" on the client side; what is missing is the views that draw it (master plan, section 11). And P2 is no longer blocked or unstarted: the shell and host are written and on `future`, uncompiled. State lives in the [master plan](../README.md).

## 8. State on 2026-11-30 21:50 UTC: the Rune phone on iOS

The iOS app is the Rune phone (template `0a5c04a8`): a UIKit shell mounts `extensions/ui/hosts/ios` (crate `systemprompt-ui-ios`), which draws `crates/ui-phone` on live `systemprompt-mobile` state. By decision F-D27 this is the one phone shell, and Android moves onto it.

| Item | State |
|---|---|
| Screens in `ui-phone` | Sign-in, home (greeting, what needs you, recent sessions over the docked composer), drawer (new chat, home, sessions by day, destinations with counts, account line), chat (trailing bubbles, markdown with code bands, tool runs folded, held calls as cards, one pulse while streaming), approvals and an approval, runs and a run, inbox, documents and a document, preferences, agents. **No Schedules.** Headless pictures of all 13 in light and dark: `PHONE_PICTURES=<dir> cargo test --locked -p systemprompt-ui-phone --test phone pictures -- --ignored` (passed, 26 PNGs, 23 s) |
| Live on the simulator | All of the above through `ui-phone/src/live`. Seen at launch: the app restored a saved session against the Linux node VM (`http://127.0.0.1:18090`) and opened on home, "Hello, Platform Admin", with five recent sessions |
| Motion and colour | Motion profile F-D28 (`867b9892`); `phone-*` colour roles per brand (`ac0b0a6c`); keyboard duration and curve reach the state, haptics played (`344afa6f`). Not yet judged by eye on the simulator |
| `just mobile-ios-test` (port 8766, `PAIR-SHELL-02`, chat on) | Unit: **13 of 13 pass** (BindingSmokeTests 8, MarkedTextTests 1, ThemeColoursTests 4). UI: **1 of 3 pass**: `testFieldAndButtonThroughAccessibility` passes; `testLaunchShowsThePhoneSignIn` and `testPhoneSignInStartsAgainstAnInstance` fail with "no sign-in heading" and "no instance address field", because the app restores the saved session (Keychain survives a reinstall on the simulator) and opens on home. Fix: the UI tests launch with a reset argument that clears `device.json` and the Keychain item, or call `xcrun simctl keychain <sim> reset` before the run |
| `just mobile-ios-check` | Pass: SwiftLint and swift-format, 0 violations in 13 files |
| Defects seen | (1) No status bar is drawn over the app at launch (Dynamic Island only, no clock or battery). (2) Recent sessions all read "developer_agent": the row shows the agent, not the session's title. (3) Inbox's "Mark all as read" floats centred in the content instead of a trailing header action. (4) A folder row in documents has no chevron while a document row does. (5) Dividers use the 1.5 pt stroke as a hairline. (6) Port 8765 was held by an older scripted instance, so the test run needed `MOBILE_INSTANCE_PORT=8766` |
| Missing on iOS | Schedules; camera scan, dictation and the push token (empty hooks in `hosts/ios/src/phone.rs`); browser sign-in through `ASWebAuthenticationSession` (today `UIApplication.open`, untested); a per-destination XCUITest; the iOS CI job runs no tests |
| Not provable here | A real iPhone, VoiceOver with the screen reader on, APNs delivery, signing and distribution (decision 10) |

Next, in order: fix the test isolation and the five defects above; Schedules into `ui-phone`; the host bridge trait (scan, dictation, push, notification routes) for both hosts; one XCUITest per destination; Android onto `ui-phone` and `ui-views/src/phone` deleted; a real-iPhone pass.

## 9. State on 2026-12-01: Android moves onto the one shell (run 2)

The owner ruled on 2026-12-01 that F-D27 is executed now, that Android is written and validated on the WSL host while iOS is proven in the Mac environment, and that files other sessions own are requested, not edited. The lanes and milestones are in the template's `mobile.md` ("Run 2").

| Item | State |
|---|---|
| The shell | `crates/ui-phone` is the mobile session's. Destinations: home, chat with past conversations and an agent filter, approvals, inbox with the push prompt, runs with one filter, **start run** and **new schedule** as pushed pages that keep their draft, **schedules** with the cadence in words, documents with folders, body and comments, preferences. The registry is `ui-phone/src/destinations.tsv`; a test holds it to `route.rs` both ways, and `scripts/mobile/parity.py` and the tour read it |
| The Android host | `hosts/android` mounts `systemprompt_ui_phone::spec()`. Device services go through the binding crate's `PhoneServices` (scan, dictation, push token and permission, notification settings, opening an address in a Custom Tab); secrets sit in a Keystore-sealed slice of core's platform module; system Back is Escape; the surface size comes from layout; reduce motion comes from the system's animator scale, live. One sign-in machine and one client per process |
| Compose | Gone: no module, no catalog entry, no import |
| The old shell | `ui-views/src/phone` is still in the tree and unreferenced: since R1 no crate turns its feature on. It cannot be deleted ahead of R5, because `rustfmt` resolves the `mod phone;` line whatever its `cfg` and the format gate would go red; it goes in the push that carries R5 |
| Fixes since the pictures (template `d4f1fc3e`, lanes B-10 and B-11) | A schedule's cadence in words; state in a row's text as well as its mark; starting a run and a new schedule as pushed pages; a run row never cut; Cancel run and Sign out quiet, asking once, and Back dismisses the question; a comment's Resolve an aligned action in the text ink; the accent on its ground at the contrast floor |
| Compiled and tested | `ui-phone` on the Linux host: first compile clean, tests 101 of 102 at `5143d81b` and **108 of 109 at `d4f1fc3e`**; the one red is the kit's 28 pt notice button (R9, theming's). Harness reports `just ui-check` green with the Android host at `852f0bc1` (R1 applied). Parity's self-test passes 17 of 17 and its source mode reports the app matches `screens.yaml` |
| Evidence | 30 headless pictures of the shell from before `d4f1fc3e`, ten of them on the review page, and the test logs beside them (`/var/www/html/lanes/evidence-m/milestone-A/pictures`): deleted on 2026-12-10 |
| Not proven | The Android host built for a phone target by mobile; Kotlin against the regenerated bindings; an install; the emulator walk; the scenario run (stopped first on a live-database credential, then on the owner's word); the release install; the tour; pictures of the pushed pages and the reworded rows |
| Edit-only lanes, 08:40 UTC | On `future`, uncompiled: C-1 (template `161a7c13`: the holding rule, the decider's name, build and core version, a managed key mismatch as a failed sync, the key review in the desktop's words), C-2 (the host, the binding crate and Kotlin read against real signatures: nothing to fix), C-3 (`f2841cbc`: four tour and script defects that would have failed a first run) |
| What is left | The old shell's deletion with R5; then one validation pass on the owner's word: `cargo test -p systemprompt-ui-phone`, `cargo ndk check` of the host, `just mobile-scenarios` with `SQLX_OFFLINE=true`, `just mobile-android-check`, install and the walk, the release install and the tour |
| Not drawn, by rule | Dictation (the kit's composer has no microphone control, R6). An unadmitted feature has no page: it is absent from the drawer and a route to it is refused, so `shell.feature_disabled` is out of `screens.yaml` |

**What the Mac environment owes for iOS, in order.** None of it can be proven on WSL. **2026-12-01: the Mac session delivered items 2 to 5** (template `706bab98` the host bridge, `8472ef31` the Swift side, `ASWebAuthenticationSession` and `-reset-state`, `aff4e416` one UI test per drawer destination and the CI job running them). Open: item 1 again after `d4f1fc3e` and lane C-1 (the shell's key-trust step and approval rows changed), item 6, and a Mac run that mobile has read.

1. Build `hosts/ios` and the app against the present `ui-phone`: the device trait gained only default-bodied methods (`start_dictation`, `stop_dictation`, `request_push_permission`, `open_notification_settings`), `SignInStage::Trust` became `{ offered, pinned }`, `Update` carries the download address, `Destination::ALL` has six entries and `Screen::Schedules` exists. A host that matches on these needs its arms.
2. Implement the bridge in `IosDevice`: the pairing scan (AVFoundation) answering `pairing_scanned` or `pairing_refused`; dictation (`SFSpeechRecognizer`) answering `dictation`; APNs registration answering `push_token`, and the notification permission answering `push_permission` (the inbox prompt appears only once a host reports a permission); notification taps through `open_route`; `UIAccessibility.isReduceMotionEnabled` through `set_reduced_motion`.
3. Browser sign-in through `ASWebAuthenticationSession`, answered by `browser_returned`.
4. Test isolation: the UI tests start from a cleared Keychain and `device.json`.
5. One XCUITest per destination, Schedules included, against the scripted instance; the `mobile.yml` iOS job runs the tests.
6. Confirm on the simulator the defects fixed in the shared shell: session rows show title and agent, Mark all as read is a header action, far dates read as dates. Still open there: no status bar at launch, and the hairline (R8).

**2026-12-01 08:45 UTC, the Mac run, read by the Mac session:** item 1 is done. The iOS host and app build against the present `ui-phone`, through two merges of `origin/future` (template `c5641ea0`, `b389b668`), where the shell's own Schedules, device methods and state inputs won and the iOS bridge follows their names. `just mobile-ios-test` at `b389b668` passed: unit 13 of 13, and UI 8 of 9 with 1 skipped (`testDocuments`, because `phone-script.json` does not admit documents). `just mobile-ios-check` reported 0 violations. Item 6, on the simulator: the status bar is drawn and follows the phone's theme (`8472ef31`, `sp_ui_phone_theme`); the hairline is one device pixel (`view/tokens.rs`); session rows show title and agent; Mark all as read is a header action. R6 is drawn: the composer has a microphone in send's place while the draft is empty, with a listening state (`bf371119`). Still open on iOS: a real iPhone (passkeys in `ASWebAuthenticationSession`, a camera scan, APNs delivery, VoiceOver with the reader on, a signed build; `DEVELOPMENT_TEAM` is set, and signing waits on the owner's Xcode account), and a scripted instance that admits documents for `testDocuments`.

