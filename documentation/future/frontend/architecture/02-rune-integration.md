# 02. Rune integration

Status: specification draft. Facts about Rune are as read at commit `7b4354bbbab514357c23e9eee29f9aa67cadac09`; anything not read there is marked as an F0 question.

## 1. Where Rune may appear

Only in the template's `extensions/ui` workspace (F-D1). Core holds theme data and pure functions (`01-theme-source.md` section 3) and links no window toolkit; G6 keeps it so.

```
extensions/ui/                         workspace of its own (own Cargo.lock, toolchain 1.99.1, excluded from the root)
  Cargo.toml                           rune at one rev, plus the [patch.crates-io] list copied from Rune at that rev
  rune.lock-rev                        the single pinned commit, read by G10
  themes/theme.schema.json             generated from core types
  themes/systemprompt/{theme.json,fonts/,icons/}
  themes/graphite/theme.json           the second brand
  crates/ui-theme                      ResolvedTheme -> rune::Theme + rune_kit::Kit, plus Diff, Syntax and Motion extensions; embeds fonts
  crates/ui-components                 our components on rune-kit
  crates/ui-views                      every screen, adaptive by size class
  crates/ui-gallery                    one story per component and state
  hosts/desktop                        the harness binary
  hosts/android                        Gradle: activity, Keystore, push, camera, the Rust cdylib
  hosts/ios                            gated (F7)
  tools/themegen                       depends on core only, no rune
  generated/                           Android host colours, iOS asset catalogue
```

Dependency shape: `ui-theme` -> `ui-components` -> `ui-views` -> hosts. `ui-gallery` depends on `ui-components` and `ui-theme`. The harness already builds on stable 1.99.1, which is the channel in Rune's `rust-toolchain.toml`.

## 2. The pin

- One commit in `rune.lock-rev`; every `rune*` dependency names it as `rev`.
- Rune's root `Cargo.toml` carries a `[patch.crates-io]` table of vendored crates, each with a comment that apps building Rune patch them too. At the pin it lists eight: `wgpu-hal`, `naga`, `winit`, `sctk-adwaita`, `parley_engine`, `accesskit_windows`, `accesskit_atspi_common`, `accesskit_macos`. Our workspace copies that table, pointing at Rune's git source at the same rev. G10 fails when the copy differs from upstream at the pin.
- A temporary entry of our own (a fix we need before upstream takes it) is a dated entry in an inert patch table, in the style of the unreleased-core patch; G10 fails it past its expiry.
- Bumps follow a fixed fortnightly cadence through `scripts/rune-bump.sh` (`../risks-and-decisions.md`).

## 3. From a resolved theme to Rune

Read at the pin:

- `rune_core::Theme::from_json(src, dark)` and `Theme::from_value(&Value, dark)` load a theme. Rune's own theme files (`themes/opencode/assets/theme.json`) are a name, a `blend` block and flat maps of named hex colours with alpha under `light` and `dark`. They hold no OKLCH.
- `rune_kit::Kit` has the public fields `dark`, `c` (`Palette`), `elevation`, `glyph`, `ty`, `radius`, `motion`, `blend_over`, `ring`, `invalid_text`, `forced`, `metrics`.
- `Kit::from_palette(seed)` derives a kit from a seed; `Kit::neutral(dark)` is the built-in default.

`ui-theme` therefore:

1. Calls core `resolve` and `validate` on the declaration.
2. Builds a flat hex `Theme` in memory and loads it with `Theme::from_value`.
3. Sets every `Kit` field directly from `ResolvedTheme`. It never calls `Kit::from_palette` and leaves no field at its `Kit::neutral` value (G8).
4. Adds what `Kit` does not carry: `DiffColors`, `SyntaxColors` and `Motion` (named springs, `03-motion.md`).
5. Embeds the brand's fonts.

Runtime theme files (a user's, an instance-pinned one) load through the same path, so they need no rebuild (F6).

During the port, `extensions/harness/theme/src/toolkit_colors.rs` reads `ResolvedTheme` too (F1b), so the GPUI shell and the Rune app shared one source until the shell was deleted on 2026-11-30 (template `798bec04`).

## 4. Components and views

- `ui-components` wraps rune-kit. Today's `extensions/harness/shared/src/components` has 13 component files (`badge`, `button`, `dialog`, `empty_state`, `feedback`, `icon_button`, `indicators`, `layout`, `list_row`, `menu`, `select`, `text_field`, `toggle`) plus `mod.rs`; markdown, diff and code views port beside them. rune-kit ships a diff view; it replaces the hand-built model in `extensions/harness/shared/src/diff/` (772 lines across `mod`, `model`, `parse`, `rows`).
- `ui-views` holds every screen as a view function laid out by size class (compact for phones, regular for desktop). No layout or radius call takes a numeric literal (G4); every transition names a motion token (G5).
- Every model a screen reads is a plain struct in core's `crates/app/harness`; no screen is ported while its model lives in a view file (F2 exit).

## 5. Hosts

| Host | Holds | Stage |
|---|---|---|
| `hosts/desktop` | The harness binary on Linux, Windows and macOS | F0 (hello window), F3 |
| `hosts/android` | Gradle project: activity, Keystore, push, camera, the Rust `cdylib`. UniFFI remains only for Keystore, push and camera. Rune at the pin has an `ANDROID.md`; packaging, minimum SDK and Keystore are ours | F5 |
| `hosts/ios` | A thin Swift host over the same `ui-views` | F7, gated |

## 6. Headless tooling

Rune's tooling flags (`--snap`, `--tree`, `--script`, `--settle`, `--size`, `--theme`, `--playground`, `--variant`, `--crop`, `--at`) are how every screen is proven without a window. The contract, what was confirmed at the pin and the F0 questions are in `../testing/02-headless.md`.
