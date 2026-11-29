# 02. Headless rendering

Every screen state is rendered without a window: a PNG and an element-tree JSON, from one command, in seconds. This is the proof for the tour, the gallery and the phone screens, and the way a lane or a person develops a screen.

## 1. What Rune offers at the pin

Read at commit `7b4354bbbab514357c23e9eee29f9aa67cadac09` (`crates/rune/src/tooling/{args,flags,script,headless}.rs`, `crates/rune/src/runtime/elements.rs`).

| Capability | Flag or API | Status |
|---|---|---|
| Snapshot PNG, rendered offscreen with no window | `--snap out.png` | Confirmed |
| Element tree as JSON, with animated values | `--tree out.json` | Confirmed |
| Settle layout callbacks and `App::settle_ready` before capture | `--settle` (requires `--snap` or `--tree`) | Confirmed |
| Virtual time of the capture | `--at SECONDS`, or `mark:NAME` from a script | Confirmed |
| Viewport size and device scale | `--size WxH` (points), `--scale N` (default 2) | Confirmed. Size classes are ours: a named size per class |
| Scheme | `--theme dark\|light` (system appearance; anything but `light` is dark) | Confirmed |
| Scripted input | `--script FILE.json`: timestamped move, down, up, tap, drag, `type` with text, `key`, paste, focus, menu and file-dialog answers, open URL, open files, marks | Confirmed |
| Gallery stories | `--playground [NAME]` and `--variant N\|NAME`; `--crop KEY` crops to one element | Confirmed |
| Frame sequences and traces | `--frames`, `--fps`, `--strip`, `--trace`, `--video` | Confirmed |
| Flags in a release build | Only with Rune's `tooling` feature (`crates/rune/Cargo.toml`) | Confirmed; hosts enable it in test builds |
| Tree fields | `role`, `label`, `text` (none for a secure field), `key`, `path`, `focusable`, `focused`, `focus_visible`, `inert`, `exiting`, `rect`, `target`, `opacity`, `scale` | Confirmed on `ElementInfo` |
| Reduced motion from the command line | None among the flags; the runtime has `set_system_reduced_motion` | **F0 spike**: a host flag that calls it, or upstream |
| No display | Offscreen capture opens no window | Confirmed |
| No GPU | `--snap` and `--tree` stop with "no GPU adapter" when none is found. On Linux only the Vulkan backend is compiled in, so a machine without a GPU needs Mesa lavapipe (software Vulkan); llvmpipe's GL is not enough. Measured in F0 wave A on a host with no Vulkan driver | **F0 spike**: run in the pinned container with lavapipe |
| Tree with no GPU at all | The in-process `rune::Runtime` and its `elements()` need no adapter, so a tree assertion written as a Rust test runs on any machine. The template's first such test is in `extensions/ui` | Confirmed |
| Tree on Linux without accessibility adapters | `--tree` still reports the tree when the platform adapters are not compiled | Confirmed (`crates/rune/Cargo.toml`) |
| Same output across systems | A font switch for `--tree` goldens matching across operating systems (`rune-text`) | Confirmed for the tree; pixels are measured in F0 |

Anything not in this table is not assumed.

## 2. The contract

A state is named `<group>/<state>` and has: a seed (data root or story), an optional script, a capture time or mark, and assertions.

```
<binary> --snap <out>.png --tree <out>.json --settle --theme <light|dark> --size <WxH> --scale 2 \
         [--playground <story> --variant <v>] [--script <state>.json] [--at mark:ready]
```

Brand is chosen by the host's own `--brand <id>` argument (ours, not Rune's). Outputs go under the caller's target directory: `target/ui/<state>/<brand>-<scheme>-<class>.{png,json}`.

Determinism rules:

- A pinned container image with Mesa lavapipe (software Vulkan) for every hosted run; the image digest is recorded.
- Embedded fonts only; no system font is read.
- `--settle` always; capture at a script mark, never at a wall-clock delay.
- The scripted instance (`../../harness/testing/02-scripted-instance.md`) is the only network peer; no inference.
- Pixel comparison is advisory until F0's variance report (F-D7).

## 3. Tree assertions

An assertion file beside each state (`<state>.expect.json`) uses four words:

| Word | Checks |
|---|---|
| `role` | An element with this role exists at a key or path |
| `label` | Its accessible label equals a string-bundle key's text |
| `focus` | The focus order of focusable elements, and which one is focused or focus-visible |
| `state` | A named state: `inert`, `exiting`, opacity zero or one, disabled, selected |

Contrast is not asserted here: G3 checks the theme, and the tree carries no colours.

## 4. The matrix

state x scheme (light, dark) x brand (`systemprompt`, `graphite`, the fork fixture from F6) x size class (regular; compact from F5). Not every state needs every cell: a state lists its cells, and the default is both schemes, the reference brand, and the class its surface uses. L2 runs every listed cell; L1 runs the cells of the states a wave changed.

## 5. The development flow

Headless is how screens are written, not only how they are checked. A lane or a person renders one story or one state, reads the PNG and the tree JSON, edits, and renders again, with no window, no real machine and no emulator.

| Recipe | Does | Cost |
|---|---|---|
| `just ui-snap <story> [variant] [scheme] [class]` | One gallery story, one cell | Seconds after an incremental build of `ui-gallery` |
| `just ui-snap-state <group/state> [scheme] [class]` | One product state on `hosts/desktop` against the scripted instance | Seconds, plus the scripted instance's start |
| `just ui-tour [group]` | Every state of a group, or all, over the listed cells, with assertions | Minutes; this is L1's run for changed groups and L2's for all |

Rules:

- From F2, a lane may run `just ui-snap` and `just ui-snap-state` for its own crate's states at L0, on its own target directory. It runs nothing else above L0 (`../../harness/stages/operating-model.md` section 5).
- An agent reading its own output reads the tree JSON first (exact) and the PNG second (judgement).
- Golden scenarios may end with a tree assertion on the screen they end on (`../../harness/testing/03-golden-scenarios.md`).

## 6. What headless does not prove

What remains for a real machine or a person: visual quality; motion feel; screen readers; input methods; the real window and its chrome, tray and menu bar; packaging, signing and install; real keyrings, push, camera and biometrics. These stay on the evidence run and the manual walk (`../../harness/testing/05-evidence.md`, `../../mobile/testing/03-evidence.md`).

## 7. F0 spike questions

1. Does headless capture run in the pinned container on lavapipe with no GPU, and what is the pixel variance over 20 runs?
2. Reduced motion: host flag calling `set_system_reduced_motion`, or an upstream flag?
3. Is the tree identical across Linux, Windows and macOS for the hello window?
4. Can `hosts/android` render its screens headlessly on the host (Linux) through the same `ui-views` crate, so compact states need no emulator?

Answers as of 2026-11-29, from the template's `docs/ui/headless-variance.md`, `docs/ui/phone-hosts.md` and the hello host's tree test (`extensions/ui/crates/ui-views/tests/hello_tree.rs`):

1. **Yes, with zero variance.** `--snap` and `--tree` run in the pinned image on lavapipe with no GPU and no display. Over 20 runs in each of four cells (both schemes, 480x240 and 1024x640 points) no pixel differed and the tree JSON was byte-identical. The hello view is always dark, so the scheme axis is not measured for pixels yet. Proposed G7 tolerance: exact match inside the image (F-O3, open).
2. **An upstream flag; not measured.** Rune resamples the platform's reduced-motion preference itself on window construction, reveal and (on Linux) focus, so a value a host sets before `rune::run` is overwritten, and `AppSpec` gives the host no hook. A `--reduced-motion on|off` override beside `--theme` belongs in the upstream patch set. No flag exists at the pin, so nothing was rendered with reduced motion.
3. **Not answered.** The in-process tree test passed on Linux, Windows and macOS in run 46259522800, so roles, labels and structure agree, but no job writes `--tree` JSON on Windows or macOS and compares hashes. What would answer it: the hello job writing `--tree` with the embedded fonts on each system and printing its sha256 for comparison with the Linux hashes.
4. **Not answered.** Rune at the pin has an Android host (`platform/android`, a Kotlin `RuneView`, an input connection and a TalkBack bridge), and the F5 entry spike's `hosts/android` cdylib passes one headless test on Linux (unmerged lane branch), but no compact `ui-views` state has been rendered through it. What would answer it: the F5 spike rendering a `ui-views` state at compact size with `--snap` and `--tree` on Linux and matching the same state on an emulator.
