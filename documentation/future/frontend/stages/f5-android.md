# F5. Android on Rune

**Goal.** The Android app is a thin Gradle host over the same `ui-views` crate; Compose is removed feature by feature.

**Entry.** F2 closed, and the entry spike (F5-A1) passed. If the spike fails, the stage stops and Compose stays.

Programme waves 13 to 15 (A to C), opened only on a spike PASS and the owner's go. On 2026-11-29 the spike is in progress: a Rust host with one headless test and a debug APK; nothing has run on an emulator and there is no verdict.

**Specification.** `../architecture/02-rune-integration.md` section 5; `../../mobile/architecture/05-native-apps.md`.

## Wave A: spike, then host, two lanes, serial

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F5-A1 Entry spike** | template | `extensions/ui/spikes/android/**` | A Rune surface inside our Gradle app with the keyboard working and TalkBack reading the tree. Written result |
| **F5-A2 Gradle host** | template | `extensions/ui/hosts/android/**` | Activity, the Rust `cdylib`, Keystore, push and camera; UniFFI kept only for those three; G9 for Android resources |

**Wave gate (L1).** Offline check for the Android targets.

## Wave B: sign-in, two lanes, parallel

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F5-B1 Sign-in on Rune** | template | `extensions/ui/crates/ui-views/src/signin/compact/**`; `extensions/mobile/android/feature/sign-in/**` (removed as replaced) | Replace the Compose flow feature by feature |
| **F5-B2 Tests** | template | `extensions/ui/hosts/android/tests/**`; `extensions/mobile/android/app/src/androidTest/**` | The 53 existing tests (29 instrumented, 24 JVM unit) become headless Rust tests at compact size plus one emulator smoke run |

## Wave C: remaining features, three lanes

| Lane | Repository | Owned paths | Work |
|---|---|---|---|
| **F5-C1 Home and chat** | template | `ui-views/src/{home,chat}/compact/**` | Home assembled from the admitted features; chat with the composer, dictation and attachments, drawing from the shared session-stream state machine |
| **F5-C2 Approvals and runs** | template | `ui-views/src/{approvals,runs}/compact/**` | The approval queue and the runs list with schedules, from their state machines |
| **F5-C3 Inbox, documents, preferences; removal** | template | `ui-views/src/{inbox,documents,preferences}/compact/**`; `extensions/mobile/android/design/**` and the Compose feature modules (deleted) | Placeholders today; then delete the Compose design module, `ColourTokens.kt`, `colors.xml`, `ColourTokensTest.kt`; G1 and G6 for `.kt` |

**Wave gate (L1).** G6 (no `androidx.compose` import); G7 at compact size over the changed states.

## Stage gate (L2)

- G6.
- G7 at compact size: every phone screen state (`../../mobile/testing/03-evidence.md` section 2), light and dark, both brands, rendered headlessly on the host.
- One emulator smoke run: install, start, sign in by pairing code, open a chat.

## Exit criteria

1. Stage gate green at one commit.
2. No Compose import remains.
3. A person has signed TalkBack and keyboard checks on a real phone; dated line here.

## Debt removed

`extensions/mobile/android/design` (2,284 lines of Kotlin), `ColourTokens.kt`, the hand-copied `colors.xml`, `ColourTokensTest.kt`; the Kotlin contrast check.

## Decisions reserved to people

- Stopping the stage if the entry spike fails.
- TalkBack and keyboard sign-off.
