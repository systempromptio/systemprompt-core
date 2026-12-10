# F5. Android on Rune

**Goal.** The Android app is a thin Gradle host over the same `ui-views` crate; Compose is the baseline, replaced feature by feature.

**State.** **GO**, given by the owner on 2026-11-29 20:00 (F-D14), on the conditions below.

**Specification.** `../architecture/02-rune-integration.md` section 5; `../architecture/04-ux-bar.md`; `../../mobile/architecture/05-native-apps.md`.

Programme waves 13 to 15, run with the mobile session. F5-A0 comes first.

**Order changed 2026-11-30 (F-D23).** The phone is ported now, in parallel with the desktop stage F3-N, on the same kit and views, and is held to section 7 of [`../architecture/05-native-feel.md`](../architecture/05-native-feel.md). There is one mobile app (N13): Compose gets no work and each module is deleted in the commit its Rune replacement lands. The matched return flight, haptic flourishes and custom page motion named in waves 14 and 15 below are withdrawn in favour of the system's own navigation motion.

## Spike verdict

PASS on the emulator (template `docs/ui/android-spike.md`): a Rune surface in a Gradle app, themed view drawn from release native code, tap focuses the field, soft keyboard requested (`mInputShown=true`), typed text reaches the state, button presses counted, accessibility tree correct after first input, rotation keeps the process and focus. Cold launch 575 to 789 ms over three runs. The evidence, outside the repository in `/var/www/html/lanes/evidence-f/f5-spike/`, was deleted on 2026-12-10.

Three caveats:

1. Debug native builds crash in the emulator's Vulkan driver.
2. The accessibility tree is empty until the first input frame.
3. The keyboard was shown, but its inset was not proven in a capture.

## The owner's condition

Recorded from the mobile session's message of 2026-11-29 20:00 UTC to the front-end session.

Before any screen is ported, the three caveats close, or F5 stops and Compose stays:

- (a) the accessibility tree is populated at launch, not only after first input;
- (b) the on-screen keyboard is shown and avoids the focused field, seen in a capture;
- (c) a debug build runs on the emulator (a GLES fallback if Vulkan cannot).

**Closed.** (a) and (c) closed by evidence in lane F5-A0. (b) was closed by the owner on 2026-11-30: the layout and window-order proof is accepted, because this emulator's keyboard draws nothing in any app; seeing the keyboard over the Rune surface on a real phone stays in exit criterion 3 (F-D22). Porting is now blocked only by `ui-views` not building for Android (core lane F3-C3).

These are lane **F5-A0**, run by the mobile session in `extensions/ui/hosts/android`, a path the front-end session lends for that lane only.

## Ownership

| Session | Owns |
|---|---|
| Front end | Rune components, `ui-theme`, `ui-views` (ONE view function per screen rendering regular and compact from a size class, U10; no separate compact view tree), the Android host, generated tokens, gates G1 to G10 and U1 to U11 |
| Mobile | `extensions/mobile`; the phone shell module (bottom navigation, route stack, bindings from `systemprompt-mobile` state to the view models); the Compose removal; the phone's proof (parity gate, phone tour, review page). Reviews the compact rendering of every view; supplies scripts and flow assertions |

## Order

Approved by the owner: approvals, runs, chat, sign-in and home, then inbox, documents, preferences. This replaces sign-in first.

## The phone bar

The shared bar is the experience standard ([`../../experience-standard.md`](../../experience-standard.md)), rules E1 to E10 and criteria X1 to X19; the front end gates it through U1 to U12. Rows that apply only to the phone, held in addition:

| Row | Pass condition | Criterion | U |
|---|---|---|---|
| Skeleton geometry | A skeleton has the final geometry; content arriving moves nothing more than one spacing step | X15 | U5 |
| Time and words | Relative time in lists; absolute on detail and in the accessibility label; captures use a fixed clock | X16 | U11 |
| Resilience | Process death restores screen and scroll; rotation reflows without loss | X17 | U10 |
| Text input | The on-screen keyboard never covers the focused field or the primary action; IME composition works | X18 | U10 |
| Cold start | Under 800 ms on the emulator (reported as an emulator figure) | X19 | U4 |
| Second brand | The same screens under graphite | X1 | U5, U12 |

## Wave 13: host in the real app

| Lane | Owned paths | Work |
|---|---|---|
| **F5-A0 Caveats** (mobile session) | `extensions/ui/hosts/android/**`, lent | Close (a), (b), (c) above |
| **F5-A2 Gradle host** | `extensions/ui/hosts/android/**` after F5-A0 | Activity, the Rust `cdylib`, Keystore, push and camera through UniFFI (only those three); release native code on the emulator; G9 for Android resources; library size and cold-start budgets recorded in `budgets.json` |
| **F5-A3 Phone shell** (mobile session) | `extensions/mobile/**` | Bottom navigation, route stack, bindings to the view models |

**Gate.** Caveats closed with evidence; release build on the emulator; size and cold start recorded.

## Wave 14: approvals and runs

| Lane | Owned paths | Work |
|---|---|---|
| **F5-B1 Views** | `ui-views/src/{approvals,runs}/**` (compact from the same function) | The approval queue and the runs list with schedules; edge-swipe back with a matched return flight; haptics on decisions |
| **F5-B2 Proof** (mobile session) | `extensions/mobile/**` tests | Parity gate rows, phone tour, the Compose screens removed as replaced |

## Wave 15: chat, sign-in and home, then inbox, documents, preferences

| Lane | Owned paths | Work |
|---|---|---|
| **F5-C1 Chat** | `ui-views/src/chat/**` | Composer, dictation, attachments, from the shared session-stream state machine |
| **F5-C2 Sign-in and home** | `ui-views/src/{signin,home}/**` | Sign-in with the 53 existing tests (29 instrumented, 24 JVM unit) ported to headless Rust at compact size plus one emulator smoke run; home from the admitted features |
| **F5-C3 Inbox, documents, preferences; removal** | `ui-views/src/{inbox,documents,preferences}/**`; `extensions/mobile/android/design/**` and the Compose feature modules (deleted, mobile session) | Then delete the Compose design module, `ColourTokens.kt`, `colors.xml`, `ColourTokensTest.kt`; G1 and G6 for `.kt` |

## Stage gate (L2)

- G6 (no `androidx.compose` import).
- Compact column of the tour green headless: every phone screen state, light and dark, both brands.
- Instrumented suite green on the emulator; TalkBack reads the first screen at launch.
- The Android review page retaken from Rune (mobile session).

## Exit criteria

1. Stage gate green at one commit.
2. No Compose import remains.
3. A person has signed TalkBack and keyboard checks on a real Android device; dated line here.
4. Library size and cold start within budget.

## Debt removed

`extensions/mobile/android/design` (2,284 lines of Kotlin), `ColourTokens.kt`, the hand-copied `colors.xml`, `ColourTokensTest.kt`; the Kotlin contrast check.

## Decisions reserved to people

- Stopping the stage if F5-A0 cannot close a caveat.
- TalkBack and keyboard sign-off; U12 per wave.
